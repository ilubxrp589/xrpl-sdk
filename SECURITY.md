# Security Policy

## Supported versions

| Version | Supported |
|---------|-----------|
| 0.9.x   | Yes: security fixes are released as 0.9.x |
| 0.8.x   | Security fixes only, until 2027-03-31; upgrade to 0.9 (the CHANGELOG says how) |
| 0.7.x   | No: upgrade to 0.9 (the CHANGELOG says how to update for each change) |
| 0.6.x and older | No: upgrade to 0.9 (0.6.0 fixed the issues listed in its CHANGELOG under "Security") |

## Reporting a vulnerability

**Do not open a public issue.** Report it privately through GitHub: on the
repository's **Security** tab, choose **Report a vulnerability**. Please
include what is affected (crate, version, function), how to reproduce it,
and what an attacker could do with it.

The report is acknowledged and you are kept informed. A confirmed issue is
fixed in a release, with an advisory that credits you unless you ask
otherwise.

## What the SDK does to stay safe

This section states what the code does; each claim is covered by tests.

### Keys and secrets ([docs/CRYPTO.md](docs/CRYPTO.md))

- `Seed` and `Keypair` wipe their secret bytes when dropped, and their
  `Debug` output never shows them. Key derivation wipes its intermediate
  secrets; secret keys and seed strings are returned in `Zeroizing` buffers.
- Seeds come from the operating system's random source, never a user-space
  generator.
- Errors never carry a secret: seed decoding errors name the kind of
  mistake, not a character of the seed or a checksum computed from it. No
  crypto code logs anything; clients log the server's host, never a URL
  (URLs can hold API keys), and transport errors leave the URL out.
- secp256k1 signs only a 32-byte hash and verifies only 33-byte compressed
  keys and low-S signatures; Ed25519 verification is strict. Signing and
  verifying both refuse a weak Ed25519 key (a point of small order, or a
  `y` that is not reduced: anyone can sign for one), as `rippled` 3.5.0
  does once `fixCleanup3_5_0` is enabled; signing has refused it since
  0.9.1.
- Rust may leave copies of moved bytes that are not wiped, and in
  WebAssembly the page's JavaScript can read all of memory: treat the
  process as able to see its keys.

### What gets signed

- The codec refuses what `rippled` refuses instead of changing the
  transaction: a field name it does not define (a misspelt `DestinationTag`
  is an error, not dropped), an integer too large for its field (it is not
  wrapped), malformed amounts, currencies and arrays. Where the SDK
  deliberately differs from `rippled`, [docs/PARITY.md](docs/PARITY.md) says
  so.
- `Client::autofill` refuses a fee above the client's cap (2 XRP unless set
  otherwise), so a busy network or a dishonest server cannot make a
  transaction spend more.
- `Client::submit_and_wait` reports only final outcomes, looks the
  transaction up by the ID it computes itself, and says "outcome unknown"
  (with the hash) rather than guess, so a payment that went through is never
  reported as failed and resent.
- `hxrpl` asks the server which network it is on before it submits anything,
  and needs `--yes` anywhere but Testnet or Devnet.

### Inputs from servers

- Response bodies are capped (128 MiB); base58 strings over 128 characters
  are refused before decoding; the binary decoder limits nesting to 16
  levels and reads only canonical field headers.
- The binary codec is fuzzed in CI (round trip, typed models, hashes,
  utilities) and checked against `rippled`'s own answers (3.4.1, re-run on
  3.5.0).

### Code

- No `unsafe` code (`unsafe_code = "forbid"` in every crate). `unwrap`,
  `expect`, unchecked indexing and narrowing `as` casts are denied by
  Clippy in library code; each remaining exception states why it cannot
  fail.
- TLS is `rustls`; OpenSSL is not used. `cargo audit` runs in CI;
  `deny.toml` holds the license and source policy for `cargo deny`.

## Known advisories

- **[RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650.html),
  [RUSTSEC-2026-0649](https://rustsec.org/advisories/RUSTSEC-2026-0649.html)
  and [RUSTSEC-2026-0659](https://rustsec.org/advisories/RUSTSEC-2026-0659.html)**
  (`serde_json`, published 2026-12-06). 0650: parsing a `Value` from
  untrusted input that uses the `RawValue` token can overflow the stack
  (denial of service). 0649: deserializing a `RawValue` from a `Map` skips
  its validation. 0659: a map with `bool` keys can produce an error message
  that is not UTF-8.
  - **Not affected by itself:** 0650 and 0649 need `serde_json`'s
    `raw_value` feature (without it, the `RawValue` token is an ordinary
    key and `RawValue` does not exist), and nothing in the SDK or its
    dependencies enables it; the SDK has no map with `bool` keys (0659).
  - **But:** features are shared across a build. If another crate in an
    application enables `raw_value`, the `serde_json` the SDK parses server
    responses with is the vulnerable one, and a malicious server could crash
    the application (0650). Update it there: `cargo update -p serde_json`
    (1.0.157 or later).
  - **Lockfiles on 1.0.157 from 0.9.1** (with `serde` 1.0.230; 1.0.229 is
    yanked), so `cargo audit` is clean and
    `cargo install halcyon-xrpl-cli --locked` builds with the fixed version.
- **[RUSTSEC-2026-0620](https://rustsec.org/advisories/RUSTSEC-2026-0620.html)**
  (`curve25519-dalek`, published 2026-11-29): its AVX-512 backend can get
  a scalar multiplication with an attacker-chosen point wrong.
  - **Affected only on a nightly compiler and a CPU with AVX-512 IFMA:**
    0.8.3 and older use `ed25519-dalek` 2 on `curve25519-dalek` 4.1.3,
    which picks that backend at run time only when built with nightly. There
    Ed25519 verification (`ed25519::verify`, `verify_transaction`) could
    report a valid signature under an attacker-chosen key as invalid. Key
    derivation and signing multiply the fixed base point, not a chosen one.
    A build with a stable compiler, the SDK's minimum version included, is
    not affected.
  - **Fixed in 0.9.0,** which uses `ed25519-dalek` 3 on `curve25519-dalek`
    5.1.0 or later. Signatures are the same as before. On 0.8.x with a
    nightly compiler, build with
    `RUSTFLAGS='--cfg curve25519_dalek_backend="serial"'`, the advisory's
    workaround.
- **[RUSTSEC-2026-0592](https://rustsec.org/advisories/RUSTSEC-2026-0592.html)**
  (`url`, published 2026-11-20): `Url::origin()` can overflow the stack on
  nested `blob:` URLs.
  - **Not affected:** `url` reaches the SDK only through `reqwest` and its
    `tower-http`, the `http` feature's transport, and neither they nor the
    SDK call `Url::origin()` (checked in `reqwest` 0.12.28 and `tower-http`
    0.6.11).
  - **Lockfile on 2.5.9 from 0.8.3,** so `cargo audit` is clean and
    `cargo install halcyon-xrpl-cli --locked` builds with the fixed `url`.
    A project that depends on the SDK resolves `url` itself:
    `cargo update -p url`.
- **[RUSTSEC-2026-0387](https://rustsec.org/advisories/RUSTSEC-2026-0387.html)**
  (`crypto-bigint`, published 2026-10-23): operations meant to be
  constant-time could branch on secret values, depending on the compiler
  and CPU, and leak them through timing.
  - **Affected:** 0.8.1 and older, for secp256k1 keys. They derive keys and
    sign with `k256` 0.13, whose scalar arithmetic is `crypto-bigint` 0.5's.
    Ed25519 keys (the default) are not affected.
  - **Fixed in 0.8.2,** which uses `k256` 0.14 on `crypto-bigint` 0.7.6 or
    later (0.8.3's lockfile has 0.7.11) and needs Rust 1.88. Update with `cargo update -p halcyon-xrpl-core` (the
    crate with the fix; the others need it from 0.8.2 on). Signatures are the
    same as before.
