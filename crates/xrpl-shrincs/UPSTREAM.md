# halcyon-xrpl-shrincs and upstream

This crate is AppliedPQC's [shrincs-rs](https://github.com/AppliedPQC/shrincs-rs)
at commit `4bef57d3b98d6b7520a6de905f49062dc30741e8` (2026-12-08, version
`0.1.0+f6ec72b`, tree `e9c10a0d81d4caf6fb0fa988f4467423ed4195b4`, CC0-1.0),
the commit XRPLF's `xrpld` builds for its `QuantumShrincs` keys (its
`crates/shrincs/Cargo.toml` pins this `rev`; the AlphaNet build `5f17c29`
runs it). It implements the draft BIP
[SHRINCS/shrincs-bip](https://github.com/SHRINCS/shrincs-bip) at `f6ec72b`.

The SDK's commit `vendor(shrincs): AppliedPQC/shrincs-rs 4bef57d3b9,
verbatim` adds the upstream files unchanged (each blob equals the pinned
tree's); the commit after it makes every change below, so its diff is the
whole difference from upstream.

## What changed

| File | Change | Why |
|---|---|---|
| `src/lib.rs` | `#![no_std]`, `#![forbid(unsafe_code)]`, `extern crate alloc`, and `use alloc::{format, string::String, vec::Vec}` | The SDK's core crate builds without `std`; upstream's code uses only `Vec`, `String` and `format!` from it. |
| `src/lib.rs` | `impl std::error::Error` is `impl core::error::Error` | The same trait (Rust 1.81 and later), without `std`. |
| `src/lib.rs` | Two constants, `DRAFT_COMMIT` (`"f6ec72b"`) and `UPSTREAM_COMMIT` | Upstream's version carries the draft commit as build metadata; this crate's version is the SDK's (`0.9.2`). |
| `src/lib.rs` | A section "In the Halcyon XRPL SDK" at the end of the crate documentation; the example's `use shrincs::` is `use xrpl_shrincs::` | The crate name. |
| `src/{fxmss,hash,stateless,wots}.rs` | One `use alloc::…` line each | `no_std`. |
| `src/hash.rs` | The `Blake3` suite (behind upstream's `blake3` feature) is removed | Not SHRINCS, and not what `xrpld` builds; the SDK has no feature for it. SHA-256 (`hash::Sha256`) is unchanged. |
| `tests/suites.rs` | The `blake3_suite` module is removed | It tests the removed suite. |
| `tests/kat.rs` | The version test reads `DRAFT_COMMIT` in place of the version's build metadata | As above. |
| `tests/*.rs` | `shrincs::` paths are `xrpl_shrincs::` (and rustfmt re-wraps the lines that grew) | The library's name. |

Nothing else: no line of the scheme (`adrs`, `fxmss`, `hash::Sha256`,
`params`, `stateless`, `wots`, `keygen`, `sign`, `verify`) changes. The
hash is `sha2` 0.10, the version upstream pins.

## Not copied

`.github/`, `Cargo.lock`, `README.md`, `examples/` (a benchmark and an
interoperability driver), `interop.py` and `regenerate-kat.py` (which need
the draft's own repository). `fetch-vectors.sh` is kept: `tests/acvp.rs`
runs NIST's SLH-DSA ACVP vectors when they are present (set `ACVP_DIR`),
and skips otherwise, as upstream's does.

## Checked

The tests carry upstream's checks unchanged: the draft's reference-Python
known answers (`tests/kat.json`), upstream's published CSVs (`keygen.csv`,
SHA-256 `bb95274a3fdcca72c7743fe0f4336827e62bab92f8a048320edacfc0548f672a`;
`signatures_valid.csv`, SHA-256
`d63891b6bbc7076b8e7b2b7e8c8e6a8ed346d45f1b2f77c2d37f49a9e21c364a`, every
row), the structure rules, and NIST's ACVP SLH-DSA vectors at the standard
sets when present. The SDK's own tests (`halcyon-xrpl-core`, feature
`shrincs`) add `xrpld`'s XRPL vectors and the AlphaNet validator list.
