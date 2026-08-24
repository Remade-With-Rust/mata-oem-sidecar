//! Bearer session tickets. The DID is never an authenticator.

use std::collections::BTreeMap;

use rand_core::{OsRng, RngCore};
use sha2::{Digest, Sha256};

use crate::session::Session;
use crate::signin::AuthError;

const TTL_SECS: u64 = 8 * 3600;

#[derive(Clone, Debug)]
pub struct SessionTicket {
    pub did: String,
    pub exp: u64,
    pub roster_version: u64,
    pub audience: String,
}

#[derive(Clone, Debug, Default)]
pub struct TicketBook {
    tickets: BTreeMap<[u8; 32], SessionTicket>,
}

impl TicketBook {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn issue(&mut self, session: &Session, now_unix: u64) -> Result<String, AuthError> {
        if !session.is_verified() {
            return Err(AuthError::Unsigned);
        }
        let mut raw = [0u8; 32];
        OsRng.fill_bytes(&mut raw);
        let token = hex::encode(raw);
        let ticket = SessionTicket {
            did: session.did.as_str().to_string(),
            exp: now_unix.saturating_add(TTL_SECS),
            roster_version: session.roster_version,
            audience: session.audience.clone(),
        };
        self.tickets.insert(hash_token(&token), ticket);
        Ok(token)
    }

    pub fn resolve(&self, token: &str, now_unix: u64) -> Result<&SessionTicket, AuthError> {
        let ticket = self
            .tickets
            .get(&hash_token(token.trim()))
            .ok_or(AuthError::Unsigned)?;
        if ticket.exp <= now_unix {
            return Err(AuthError::Unsigned);
        }
        Ok(ticket)
    }
}

fn hash_token(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signin::sign_in_with_mata;

    #[test]
    fn bearer_resolves_did_string_does_not() {
        let signed = sign_in_with_mata("ticket-node", Some("ticket-seed")).unwrap();
        let mut book = TicketBook::new();
        let token = book.issue(&signed.session, 1_700_000_000).unwrap();
        let got = book.resolve(&token, 1_700_000_001).unwrap();
        assert_eq!(got.did, signed.session.did.as_str());
        assert!(book
            .resolve(signed.session.did.as_str(), 1_700_000_001)
            .is_err());
        assert!(book.resolve("deadbeef", 1_700_000_001).is_err());
        assert!(book.resolve(&token, 1_800_000_000).is_err());
    }
}
