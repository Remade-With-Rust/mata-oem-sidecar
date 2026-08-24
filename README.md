# mata-oem-sidecar

[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
[![Remade With Rust](https://img.shields.io/badge/Remade%20With-Rust-000?logo=rust&logoColor=fff)](https://github.com/Remade-With-Rust)
[![By Mata Network](https://img.shields.io/badge/by-Mata%20Network-5b2be0)](https://www.mata.network/)
![Platforms: Linux deploy · Windows / macOS dev](https://img.shields.io/badge/platforms-Linux%20deploy%20%C2%B7%20Windows%20%2F%20macOS%20dev-informational)

> **mata-oem-sidecar** is one binary a hardware maker drops onto the OS they
> already ship. Vendor software talks JSON to `127.0.0.1:4243`. The box keeps
> its own OS, its own Wi-Fi, and its own UI — this sidecar is the
> [MATA](https://www.mata.network/) control plane on the device: **mID**
> identity, an encrypted vault, an honest capability catalog, and optional
> engines the maker compiles in.

Part of **[Remade With Rust](https://github.com/Remade-With-Rust)** by
**[Mata Network](https://www.mata.network/)** — the OEM sidecar next to
**[mID](https://github.com/Remade-With-Rust/mid)**,
**[rusty_alloc](https://github.com/Remade-With-Rust/rusty_alloc)**,
**[FFAI](https://github.com/Remade-With-Rust/FFAI)**, and
**[remade_ffmpeg_rs](https://github.com/Remade-With-Rust/remade_ffmpeg_rs)**.
[Jump to the ecosystem ↓](#the-remade-with-rust-ecosystem)

> **Status — `0.1.0`, pre-1.0.** The default binary (identity + vault + catalog)
> runs. Optional payloads are compile-time features. Owner-app **Pair** over
> `mata-oem-sidecar/rpc/1` is not wired yet — MATA can *see* the box on the LAN,
> not enroll it. Crates are `publish = false`; this repo is the partner
> checkout, not a crates.io crate.

---

## The headline

A manufacturing partner ships **their** NAS, camera, or router. They do not
vendor Home Computer. They drop this sidecar, pick cargo features for the SKU,
stamp a maker DID, and their software talks localhost JSON.

| | Typical vendor daemon | **mata-oem-sidecar** |
|---|---|---|
| Who it is for | The maker's own cloud | **The box, and the owner's MATA identity** |
| Auth | API keys / vendor account | **mID** — `Authorization: Bearer` only |
| What is compiled in | Whatever the binary contains, undocumented | **`GET /v1/catalog` tells the truth** |
| Optional AI | Python wheels, hub fetch | **FFAI** (Diana / Mercury / Argus) — fetch **off**, ship your own weights |
| Allocator | system / mimalloc (C) | **[rusty_alloc](https://github.com/Remade-With-Rust/rusty_alloc)** in the binaries |
| License | mixed | **MIT** |

It does **not** replace the maker's OS, installer, or network stack. Wi-Fi
bring-up is the OEM's job; the sidecar assumes the box already has an IP.
Deployed devices are almost always Linux. Windows and macOS are compile / dev
hosts. mDNS **register** is Linux-only.

---

## What this is not

- **Not Home Computer.** mDNS is `_mata-oem-sidecar._tcp.local.`, not
  `_mata-home._tcp.local.`. QUIC ALPN is `mata-oem-sidecar/rpc/1`.
- **Not an inference server yet.** Optional FFAI engines are **linked and
  probed**. Weights load on first real use, never at probe — a NAS without a
  camera does not load YOLO.
- **Not an LLM box.** `POST /v1/llm/chat` is `planned` until a ChatEngine seam
  exists. mistral.rs is not a dependency.
- **Not crates.io.** Path-deps sibling Remade With Rust checkouts, the same
  shape Apollo uses.

---

## For manufacturing partners

### 1. Pick features at **compile** time

Nothing optional is in the default binary. Combine cargo features on the
daemon (and the same flags on `mhd`):

```bash
# identity NAS
cargo build -p mata-oem-sidecar-daemon --release

# visible on the LAN
cargo build -p mata-oem-sidecar-daemon --release --features mesh

# camera SKU
cargo build -p mata-oem-sidecar-daemon --release --features mesh,vision,vlm

# Diana + Mercury + Argus
cargo build -p mata-oem-sidecar-daemon --release --features mesh,ffai
```

| Feature | Backing | Catalog when on | Role |
|---|---|---|---|
| `mesh` | iroh 0.97 | available | QUIC JSON RPC + live `iroh_node_id` in mDNS TXT |
| `compress` | [rusty_zstd](https://github.com/Remade-With-Rust/rusty_zstd) | available | compress / decompress (compress then encrypt) |
| `media` | [remade_ffmpeg_rs](https://github.com/Remade-With-Rust/remade_ffmpeg_rs) (`rff`) | preview | facade probe; default `h264-asm` (nasm) is **off** |
| `vision` | [ffai-diana](https://github.com/Remade-With-Rust/FFAI) | preview | **Diana** — detect + depth (YOLO26) |
| `asr` | [ffai-mercury](https://github.com/Remade-With-Rust/FFAI) | preview | **Mercury** — ASR + TTS |
| `ocr` | [ffai-carmenta](https://github.com/Remade-With-Rust/FFAI) | preview | **Carmenta** — OCR |
| `vlm` | [ffai-argus](https://github.com/Remade-With-Rust/FFAI) | preview | **Argus** — SmolVLM caption |
| `ffai` | the three FFAI engines | preview | `vision` + `asr` + `vlm` |
| `llm` | — | always planned | reserved |

After boot, the binary does not toggle engines. Ask it:

```bash
curl http://127.0.0.1:4243/v1/catalog
curl http://127.0.0.1:4243/v1/resources
```

Off features show as `planned` with empty backing. Compiled FFAI engines show
as `preview`. [`maker.toml.example`](maker.toml.example) is a factory note; the
daemon does not read it yet.

### 2. Stamp the maker DID at **runtime**

A maker DID is a self-certifying `did:mata:…` from an mID key. It is not
registered with MATA. Generate it, then set it on every unit:

```bash
export MATA_OEM_SIDECAR_MAKER_DID="did:mata:YOUR_SELF_CERTIFYING_DID"
export MATA_OEM_SIDECAR_MODEL="nas-4bay"
```

Those values appear on `GET /v1/status` and, with `mesh`, in mDNS TXT
(`maker_did`, `model`, `kind=oem_sidecar`). TXT is a **label** for discovery —
unsigned multicast. Cryptographic maker attribution is a signed
`MakerManifest` (`mhd attest`); Home Computer does not yet require that at
pair time.

Three identities, easy to mix up:

| Identity | What it is | How it is set |
|---|---|---|
| **Maker DID** | The company | `MATA_OEM_SIDECAR_MAKER_DID` |
| **Box id** | This unit | generated, or `MATA_OEM_SIDECAR_DEVICE_ID` |
| **Owner DID** | Whoever signed in | mID — pairing, not maker attribution |

### 3. Ship weights next to the binary

Fetch is off. Optional engines do not pull Hugging Face / `aws-lc-sys`.

| Resource | Feature | Tasks | Weights dir | Ready when |
|---|---|---|---|---|
| **Diana** | `vision` | detect, depth | `MATA_OEM_SIDECAR_DIANA_WEIGHTS` | camera + weights |
| **Mercury** | `asr` | asr, tts | `MATA_OEM_SIDECAR_MERCURY_WEIGHTS` | mic + weights (TTS: weights only) |
| **Argus** | `vlm` | vlm | `MATA_OEM_SIDECAR_ARGUS_WEIGHTS` | camera + weights |
| **Carmenta** | `ocr` | ocr | `MATA_OEM_SIDECAR_CARMENTA_WEIGHTS` | weights |

Camera is `/dev/video0` on Linux, or `MATA_OEM_SIDECAR_CAMERA=1`. Mic is
`MATA_OEM_SIDECAR_MIC=1`. Probe never constructs the inference graph.

Candle (and `onig_sys`) is a knowing C exception on vision / ocr / asr / vlm
only.

---

## Quick start

Sibling checkouts next to this repo (GitHub names):

```text
coding/
  mata-oem-sidecar/    # this repo
  mid/
  rusty_alloc/
  rusty_zstd/          # only if you enable `compress`
  remade_ffmpeg_rs/    # only if you enable `media`
  FFai/                # only if you enable vision / asr / ocr / vlm
```

Default build:

```bash
cargo test --workspace
cargo run -p mata-oem-sidecar-daemon
```

The daemon binds loopback only. Non-loopback binds are refused unless
`MATA_OEM_SIDECAR_BIND_PUBLIC=1`.

```bash
curl http://127.0.0.1:4243/v1/ping
curl http://127.0.0.1:4243/v1/catalog
curl http://127.0.0.1:4243/v1/resources
```

Factory CLI (binary name `mhd`):

```bash
cargo run -p hardware-deployer-cli -- ping
cargo run -p hardware-deployer-cli -- catalog
cargo run -p hardware-deployer-cli -- resources
```

---

## Default stack

Always in the daemon and CLI:

| Piece | Role |
|---|---|
| [rusty_alloc](https://github.com/Remade-With-Rust/rusty_alloc) | Process allocator, **binaries only** (`#[global_allocator]`). Libraries `forbid(unsafe_code)`. |
| [mID](https://github.com/Remade-With-Rust/mid) | Sign-in, verify, issuer, `mata-sign` / `mata-identity` / `mata-cap` |
| SpaceDB `spacedb-store` 0.5.2 | Per-entry encrypted vault (Argon2id) |
| axum | Localhost JSON HTTP |

Auth is `Authorization: Bearer` only. Owner grants are `edge:status`,
`edge:pair`, `edge:whoami`. Factory pack / flash / attest are never granted by
a public client sign-in.

An unpaired box boots `PairState::Ready` (wire tag `open`). Completing sign-in
on the **iroh RPC** path pairs it to the caller's DID. HTTP sign-in enrolls
grants; pairing over the owner app is not wired yet.

---

## Catalog honesty

`GET /v1/catalog` and `GET /v1/openapi` are the source of truth. Every
capability is an op before it is a package script.

| Status | Meaning |
|---|---|
| **available** | compiled in and live; names a backing crate |
| **preview** | compiled in, HAL probe only; does not load models |
| **planned** | not in this binary; empty `backing`; the path returns `501` |

If a cargo feature is off, the catalog still lists the path so a maker can see
what they would get. It does not pretend the engine is there.

`GET /v1/resources` is the shopping list for Diana, Mercury, and Argus.

HTTP when the matching feature is on:

- `POST /v1/vision/detect`, `POST /v1/vision/depth`
- `POST /v1/asr/transcribe`, `POST /v1/asr/speak`
- `POST /v1/vlm/caption`
- `POST /v1/ocr/read`, `POST /v1/media/probe`, `POST /v1/compress`

The same JSON ops are served over iroh when `mesh` is on.

---

## Mesh and the owner app

With `--features mesh` the daemon binds an iroh endpoint and advertises on
mDNS. TXT uses the same field names as Home Computer (`pair_state`,
`box_device_id`, `iroh_node_id`, `iroh_alpns`, …) plus `kind=oem_sidecar` and
`maker_did` / `model`.

The MATA owner app already **browses** `_mata-oem-sidecar._tcp.local.` and
shows OEM tiles. Pair from the owner app is **disabled**: LAN presence is not
auth, and the home-computer pair ALPN is the wrong one.

---

## Factory CLI

`mhd` is the factory / sidecar CLI (ShortLived rusty_alloc; the process exits).

```text
mhd ping | catalog | resources | whoami [seed] | status | mesh
mhd compress [hex] | decompress <hex>
mhd probe media [path] | vision | depth | ocr | asr | speak | vlm
mhd pack <maker_did> <model> <file> [outdir]
mhd flash <image> <dest> <serial>
mhd attest missing | certified
```

Pack is content-addressed. Flash writes a file, not a system disk. Attest
refuses a "certified" claim without a matching endorsement key.

---

## Environment

| Variable | Purpose |
|---|---|
| `MATA_OEM_SIDECAR_API_ADDR` | Bind address. Default `127.0.0.1:4243`. |
| `MATA_OEM_SIDECAR_BIND_PUBLIC` | Set `1` to allow a non-loopback bind. |
| `MATA_OEM_SIDECAR_DATA_DIR` | Persistent vault directory. Unset = ephemeral in-memory vault. |
| `MATA_OEM_SIDECAR_VAULT` | Vault passphrase. Required when `DATA_DIR` is set. No default. |
| `MATA_OEM_SIDECAR_DEVICE_ID` | Stable box id. Otherwise generated and stored. |
| `MATA_OEM_SIDECAR_MAKER_DID` | Maker DID in mDNS TXT / status. |
| `MATA_OEM_SIDECAR_MODEL` | Model string in mDNS TXT / status. |
| `MATA_OEM_SIDECAR_RP_ORIGIN` | mID audience. Default `mata-oem-sidecar://local`. |
| `MATA_OEM_SIDECAR_ALLOW_SEED_SIGNIN` | Set `1` for local seed sign-in. Off on a real device. |
| `MATA_OEM_SIDECAR_CAMERA` | Force camera present (`1`) or absent (`0`). |
| `MATA_OEM_SIDECAR_MIC` | Force mic present (`1`). |
| `MATA_OEM_SIDECAR_DIANA_WEIGHTS` | Directory of Diana weights. |
| `MATA_OEM_SIDECAR_MERCURY_WEIGHTS` | Directory of Mercury weights. |
| `MATA_OEM_SIDECAR_ARGUS_WEIGHTS` | Directory of Argus weights. |
| `MATA_OEM_SIDECAR_CARMENTA_WEIGHTS` | Directory of Carmenta weights. |

---

## Layout

```text
apps/mata-oem-sidecar/          daemon binary `mata-oem-sidecar`
apps/hardware-deployer-cli/     factory CLI binary `mhd`
crates/mata-oem-sidecar/        runtime, bind policy, optional iroh node
crates/hardware-deployer-api/   typed ops, catalog, RPC, HAL probes
crates/hardware-deployer-identity/
crates/hardware-deployer-store/
crates/hardware-deployer-core/  DIDs, CIDs, pair state, wire constants
crates/hardware-deployer-alloc/ rusty_alloc seam — binaries only
```

---

## Status

Working today: localhost JSON, mID sign-in, catalog honesty, optional mesh
advertise with a live iroh node id, factory pack / flash / attest, and optional
Diana / Mercury / Argus / Carmenta / rff / zstd as compile-time resources.

Not yet: owner-app Pair over `mata-oem-sidecar/rpc/1`, verified maker-DID
allowlisting in Home Computer, Linux `.deb` / OpenWrt `.ipk` / factory `dd`,
first-boot MakerManifest persist on pair, or a live ChatEngine for LLM.

---

## The Remade With Rust ecosystem

<!-- ORG BOILERPLATE — keep identical across repos -->

**Remade With Rust** is an initiative by **[Mata Network](https://www.mata.network/)**
to rebuild essential C and C++ tools in Rust — for the memory safety, the
predictable performance, and the freedom of a permissive license. Each project
is a reimplementation, not a fork: same wire protocols and file formats, new
code you can actually depend on. No copyleft. No surprises.

| Project | What it is |
|---|---|
| 🎬 **[remade_ffmpeg_rs](https://github.com/Remade-With-Rust/remade_ffmpeg_rs)** | **Our FFmpeg alternative.** Drop-in `ffmpeg` and `ffprobe` binaries — demux → decode → filter → encode → mux, rebuilt as composable Rust crates with **zero GPL/LGPL**. Apache-2.0. `rusty_h264` is its H.264 codec. |
| 🧠 **[FFAI](https://github.com/Remade-With-Rust/FFAI)** | **Our sister project: media *for* AI.** "The AI media toolkit, remade with rust." Embedded ASR + TTS (**Mercury**), OCR (**Carmenta**) and vision-language captioning (**Argus**) behind an ffmpeg-style, swap-by-name architecture — no Python, no CUDA. MIT OR Apache-2.0. |
| 🌐 **[Mata Network](https://www.mata.network/)** | **The home page.** *"Stop sacrificing your privacy for convenience."* Sovereign, self-hostable privacy infrastructure — wallet & identity, password manager, contact manager, and a browser extension that stops information leaking as you browse. Remade With Rust is its open-source arm. |

→ All projects: **[github.com/Remade-With-Rust](https://github.com/Remade-With-Rust)**

<!-- /ORG BOILERPLATE -->

## License

MIT. See [LICENSE](LICENSE). Optional FFAI weights are **not** covered by it —
you supply your own checkpoints; fetch is off in this sidecar.
