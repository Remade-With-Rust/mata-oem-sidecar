//! `hardware-deployer-alloc` — the one place this workspace decides how memory
//! is allocated.
//!
//! Every final artifact (CLI, sidecar daemon) declares the same global
//! allocator. Rust allows exactly **one** `#[global_allocator]` per program, so
//! the declaration lives in each deliverable — this crate owns the pin, the
//! startup profile, and the `secure` feature.
//!
//! Never depend on `rusty_alloc` from feature code — depend on this.

#![forbid(unsafe_code)]

pub use rusty_alloc_api::RustyAlloc as Alloc;

/// How long the process is expected to live. Binary-type, not a device setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    /// Desktop, services, long-running apps. Enables purging.
    LongLived,
    /// CLIs and one-shots. Do not pay syscalls to return memory about to vanish.
    ShortLived,
}

const PURGE_DELAY: &str = "purge_delay";
const PURGE_IMMEDIATE: i64 = 0;

fn purge_delay_index() -> Option<usize> {
    rusty_alloc::options::OPTION_NAMES
        .iter()
        .position(|n| *n == PURGE_DELAY)
}

/// What [`configure`] actually did. Log this at startup so the posture is visible.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Applied {
    pub profile: Profile,
    pub purge_delay: i64,
    pub secure: bool,
}

pub const fn secure_enabled() -> bool {
    cfg!(feature = "secure")
}

/// Configure the process-wide allocator. Call once, early in `main`.
///
/// Idempotent. Never panics: a missing option leaves defaults and is reported
/// in [`Applied`] — an allocator misconfiguration must not kill startup.
pub fn configure(profile: Profile) -> Applied {
    if profile == Profile::LongLived {
        if let Some(idx) = purge_delay_index() {
            rusty_alloc::options::set(idx, PURGE_IMMEDIATE);
        }
    }
    Applied {
        profile,
        purge_delay: purge_delay_index()
            .map(rusty_alloc::options::get)
            .unwrap_or(-1),
        secure: secure_enabled(),
    }
}

pub fn rss_bytes() -> Option<usize> {
    let (_, _, _, rss, ..) = rusty_alloc::stats::process_info();
    if rss == 0 {
        None
    } else {
        Some(rss)
    }
}

pub fn version() -> &'static str {
    rusty_alloc_api::VERSION
}

pub fn version_major_minor() -> Option<(u32, u32)> {
    let mut it = version().split('.');
    let major = it.next()?.parse().ok()?;
    let minor = it.next()?.parse().ok()?;
    Some((major, minor))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn purge_delay_resolves_by_name() {
        let idx = purge_delay_index().expect("`purge_delay` must exist in OPTION_NAMES");
        assert_eq!(rusty_alloc::options::OPTION_NAMES[idx], "purge_delay");
    }

    #[test]
    fn long_lived_enables_purging() {
        let a = configure(Profile::LongLived);
        assert_eq!(a.purge_delay, PURGE_IMMEDIATE);
        assert_eq!(a.profile, Profile::LongLived);
    }

    #[test]
    fn configure_is_idempotent() {
        let a = configure(Profile::LongLived);
        let b = configure(Profile::LongLived);
        assert_eq!(a, b);
    }

    #[test]
    fn allocator_is_at_least_1_0() {
        let (major, minor) =
            version_major_minor().unwrap_or_else(|| panic!("unparseable version {:?}", version()));
        assert!(
            (major, minor) >= (1, 0),
            "rusty_alloc {} is older than 1.0.0",
            version()
        );
    }
}
