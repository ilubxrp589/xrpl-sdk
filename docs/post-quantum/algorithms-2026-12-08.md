# ML-DSA-44, UOV and Falcon-512 together (2026-12-08)

What the `pq/algorithms` branch is: the SDK's three post-quantum algorithms
in one tree, as XRPLF's branches of `xrpld` define them, with UOV's
cryptography moved into a crate of its own and the `pq_referee` example
given a Falcon mode for the Falcon referee and the Falcon transaction drill.
This file is the log: how the three sit together, the features and crates,
the numbering profiles, every merge decision, the commands, the test matrix
with counts, what failed on the way, and what is left.

"The build machine" is the separate machine every build and test ran on;
nothing was built or run on the development machine. The branch is local;
nothing was pushed.

## The branch

| Part | From | What it brought |
|---|---|---|
| `pq/uov` @`d59291e` | the starting point | `KeyType::Uov`, `crypto::uov` (a safe-Rust port of pqov `fac2ec1`), numbering profiles (`codec::Definitions`, `Profile`), `PQKeySet` / `PublicKeySet` and manifests under AlphaNet's and `xrplf/uov`'s rules, `uov-oracle/`, the `uov-*` referee commands (`uov-2026-12-08.md`) |
| `pq/falcon` @`ced34c0` | merged | `halcyon-xrpl-falcon` (PQClean's falcon-padded-512, the C code `xrpld` compiles), `KeyType::Falcon` behind the `falcon` feature (`falcon-2026-12-08.md`) |
| `pq/dilithium` @`77ce18c` | merged | the private-network drill commands of `pq_referee` (`keys-as`, `sign-as`, `sign-raw`, `multisign`, `encode`, `batch-signers`, `channel-claim`, `validator-token`, `manifest-revoke`), made after the two branches above left `pq/dilithium` at `1a6f598` |
| this branch | new | `halcyon-xrpl-uov`; the Falcon mode of `pq_referee`; `tests/algorithms.rs`; this file |

The commits, oldest first:

| Commit | What |
|---|---|
| `bd4eafd` | merge `pq/falcon` |
| `050b8a3` | merge `pq/dilithium` @`77ce18c` (the drill commands) |
| `f9eb5d2` | `halcyon-xrpl-uov`: UOV's cryptography as a crate of its own; `crypto::uov` built on it, API unchanged; the KAT and the oracle with it |
| `963d0df` | the Falcon mode of `pq_referee` |
| `a6a45a6` | `tests/algorithms.rs`: the three together, Falcon and the profiles |
| (this one) | this file, CHANGELOG, TESTING, the SDK's feature table |

## How the three sit together

| | ML-DSA-44 | UOV (OV-Ip, pkc) | Falcon-512 (padded) |
|---|---|---|---|
| `KeyType` | `Dilithium` (`"dilithium"`) | `Uov` (`"uov"`) | `Falcon` (`"falcon"`) |
| Feature | `pq` | `pq` | `falcon` (turns on `pq` and `std`) |
| Code | RustCrypto `ml-dsa` 0.1.2 | `halcyon-xrpl-uov` (safe Rust, `no_std`) | `halcyon-xrpl-falcon` (PQClean C, liboqs 0.16.0) |
| `xrpld` branch | `xrplf/quantum` @`683bd971f0` | `xrplf/alphanet-uov-falcon` @`8b755aec22` (AlphaNet), `xrplf/uov` @`666fc1d9d2` | `xrplf/falcon` @`f8b9b53bea`, the same bytes at `8b755aec22` |
| Amendment | `Quantum` | `QuantumUOV` | `QuantumFalcon` |
| Secret | 2560 bytes | the 32-byte seed | 1281 bytes |
| `SigningPubKey` | the raw 1312 bytes, or the `F1` reference | the 21-byte `F1` reference, always | the raw 897 bytes, always |
| Verifying key | the same 1312 bytes | the 46,593-byte key form `F0 01` ‖ key | the same 897 bytes |
| Signature | 2420 bytes | 135 bytes | exactly 666 bytes |
| Key form, references | `F0 02` form, `F1` and `F2` | `F0 01` form, `F1` and `F2` | none, on every branch |
| Numbering | develop's (`Quantum` profile) | AlphaNet's (`AlphaNet`) or `xrplf/uov`'s (`UovDevelop`) | any: it numbers nothing |
| Key tokens | `p…` / `a…` (1799 / 3503) | none (`xrpld` refuses every UOV form in base58) | `hf…` / `ht…` (1232), `L9…` / `ML…` (1756) |
| Seed | family seed `s…`, key type given apart | the same; the 32-byte seed is SHA-512Half of the 16 bytes | the same; two SHAKE256 stages |

Every place that takes a key tells them apart by length and first byte, with
no overlap: 33 bytes starting `ED`, `02` or `03` (classic keys); 1312 bytes
(ML-DSA-44); `F0 01` and 46,591 bytes (a UOV key form); 897 bytes starting
`09` (Falcon-512); 21 bytes starting `F1` (an account reference, resolved
through the ledger). `verify_signing_data`, `checked_public_key`,
`signing_key_account_id`, the key tokens and the `Keypair` constructors each
tell them apart this way, one arm per form.

## Features

| Crate | Feature | Adds | Builds C | `no_std` | `wasm32` |
|---|---|---|---|---|---|
| `halcyon-xrpl-core` | (default) `std` | classic keys, codec, hashes | no | without `std` | yes |
| | `pq` | ML-DSA-44 and UOV, profiles' post-quantum rules | no | yes (`--no-default-features --features pq`) | pure Rust; not built for it here |
| | `falcon` | Falcon-512, and `pq`, `std` | yes | no | no |
| `halcyon-xrpl-client`, `halcyon-xrpl-sdk` | `pq`, `falcon` | pass the core feature on | as core | | |
| `halcyon-xrpl-uov` | none | everything; always `no_std` + `alloc` | no | yes | pure Rust; not built for it here |
| `halcyon-xrpl-falcon` | none | everything | yes | no | no |

Without `pq` nothing of the three exists; with `pq` alone nothing of Falcon
exists and no C is compiled.

## The crates

```text
halcyon-xrpl-sdk ── halcyon-xrpl-client ── halcyon-xrpl-core ─┬─ ml-dsa            (pq)
                                                              ├─ halcyon-xrpl-uov    (pq)
                                                              └─ halcyon-xrpl-falcon (falcon)
```

The two algorithm crates depend on nothing of the SDK, so the validator
engine can use them alone: `halcyon-xrpl-falcon` for Falcon,
`halcyon-xrpl-uov` for UOV.

### `halcyon-xrpl-uov` (library `xrpl_uov`)

The UOV cryptography moved out of `halcyon-xrpl-core`'s `crypto::uov`,
unchanged in what it computes. Safe Rust (`#![forbid(unsafe_code)]`),
`#![no_std]` with `alloc`; dependencies `aes`, `ctr`, `shake`, `sha2`,
`zeroize`. No codec, no transaction, no `halcyon-xrpl-core`.

| Item | What |
|---|---|
| `SEED_LEN` 32, `SALT_LEN` 16, `PUBLIC_KEY_LEN` 46,591, `SIGNATURE_LEN` 135, `EXPANDED_PUBLIC_KEY_LEN` 321,300, `EXPANDED_SECRET_KEY_LEN` 278,087, `MAX_VINEGAR_ATTEMPTS` 256 | pqov's sizes |
| `KEY_FORM_PREFIX` `F0`, `KEY_FORM_TYPE` `01`, `KEY_FORM_LEN` 46,593, `XRPL_SEED_LEN` 16 | how the ledger carries a key, and a family seed |
| `public_key(seed)`, `keypair(seed) -> (public key, SecretKey)` | `generate_keypair_pkc` |
| `SecretKey`: `from_seed`, `seed`, `to_bytes` (pqov's `sk_t`), `sign_with_salt` | the expanded key, wiped on drop, `Debug` redacted |
| `sign_with_salt(seed, message, salt)` | `ov_sign` with the given salt |
| `verify(public key, message, signature)` | `ov_expand_and_verify`; a signature that is not 135 bytes is `false` |
| `derive_seed(family seed)`, `keypair_from_xrpl_seed(family seed)` | `xrpld`'s `seedFromFamilySeed`: SHA-512Half of the 16 bytes |
| `is_public_key`, `key_form(public key)`, `public_key_of_key_form(bytes)` | reading and writing the `F0 01` key form |
| `Error`: `InvalidLength { expected, got }`, `NoSolution` | `#[non_exhaustive]`; `core::error::Error` |

The crate has no random source: the caller gives the salt.
`halcyon-xrpl-core`'s `crypto::uov::sign` draws it from the operating
system, as `xrpld` draws it from OpenSSL. That module keeps its public API
exactly: the constants (now the crate's values, with their own docs and
examples), a `SecretKey` that wraps the crate's (same methods, traits and
`Debug`), the same functions with the same `CoreError`s
(`InvalidKeyLength`; `SigningFailed` with the same message), and `sign`.
`pq_key::UOV_IP` and `UOV_KEY_FORM_LEN` take the crate's values.

What moved with it: the unit tests of the field arithmetic, the lanes, the
solver and the sizes; pqov's known-answer test (`tests/kat.rs` and
`tests/vectors/uov_kat_ip_pkc.json`). `uov-oracle/` now tests the crate
directly (and `halcyon-xrpl-core`'s `crypto::uov::sign` for the random salt).

## The numbering profiles and Falcon

The profiles (`uov-2026-12-08.md`, section 1) give AlphaNet's and
`xrplf/uov`'s numbers to the post-quantum transactions, fields and entries.
Falcon has none of those, so:

- A Falcon key, its address, its key tokens and its signatures are the same
  under every numbering (`tests/algorithms.rs`
  `falcon_keys_and_tokens_do_not_depend_on_the_numbering`).
- Under AlphaNet's numbers a Falcon key signs as any key does: the
  transaction carries `NetworkID` 24100, the key and the signature go in
  whole (VL `C3 C0` and `C2 D9`), and it verifies with no lookup. A
  transaction with AlphaNet's `NetworkID` is refused under develop's numbers
  (`CoreError::WrongDefinitions`), Falcon or not
  (`falcon_signs_under_alphanet_numbers`).
- A UOV signer (by reference) and a Falcon signer (by key) sign one
  multi-signed transaction on AlphaNet; it is valid once the UOV key is
  known and unresolved without it (`uov_and_falcon_multisign_together_on_alphanet`).
- Falcon has no key form, key id or reference under any profile, and no
  profile's `PQKeySet` publishes it (`falcon_has_no_key_form_under_any_profile`).
- Manifests (`Manifest.cpp:212-233` at `8b755aec22`, `manifestKeysEnabled`):

  | Master \ signing key | classic | ML-DSA-44 | UOV | Falcon |
  |---|---|---|---|---|
  | classic (secp256k1, Ed25519) | yes | yes | yes | yes |
  | ML-DSA-44 | yes | yes | yes | yes (5,313 bytes) |
  | UOV | no | no | yes | **no** |
  | Falcon | yes | yes | yes (48,309 bytes) | yes (3,144 bytes) |

  The SDK's one rule, "a UOV master signs only for a UOV signing key", is
  `xrpld`'s: a master held as a key form needs a signing key held as one.
  Each amendment must also be enabled, which the SDK cannot see. The
  manifest's signing data is the same under every numbering
  (`manifests_mixing_the_algorithms`).

## The merges

`pq/falcon` into `pq/algorithms` (`bd4eafd`). Every Falcon line of
`pq/falcon` is its own `#[cfg(feature = "falcon")]` line, as that branch
planned, so each conflict kept both sides:

| File | Conflict | Resolution |
|---|---|---|
| `address.rs` | `KeyType` docs and variants; `Display`; `FromStr` and its "expected" message; `encode_seed` | `Uov` (`pq`) then `Falcon` (`falcon`); the message names five types with `falcon`, four with `pq` alone; both seeds are family seeds (`0x21`) |
| `crypto/signing.rs` | `Keypair::from_seed`, `from_private_key`, `sign_message`, their docs; `verify_signing_data` | one arm each; the UOV key-form check, then the Falcon check |
| `crypto/mod.rs` | the module docs | all three schemes named |
| `wasm_bindgen_exports.rs` | `sign_message`'s match | both arms (never taken: a seed string reads as neither) |
| `manifest.rs` | `sign_manifest`'s docs | both rules |
| `halcyon-xrpl-core/Cargo.toml` | `pq` (UOV added `aes`, `ctr`), the new `falcon`, both dependency blocks | both |
| `CHANGELOG.md` | both "Added" entries | UOV's and Falcon's "Added", then UOV's "Changed" |
| `.push-guard-allow` | both sets of published test seeds | both |

Auto-merged and read by hand: the workspace members and `Cargo.lock`;
`pq_key` (Falcon's doc line and its `signing_key_account_id` arm, beside
UOV's key forms: `key_form` refuses 897 bytes, so a Falcon key gets no form,
id or reference); `signing_key.rs` (897-byte keys taken; one
`UNTAKEN_PUBLIC_KEY` per feature set); the client's and SDK's `falcon`
features; `PARITY.md`, `TESTING.md`, `deny.toml`.

`pq/dilithium` @`77ce18c` (`050b8a3`). `pq/uov` had run `rustfmt` on
`pq_referee.rs` and added the `uov-*` commands, an `@<path>` argument reader
and a UOV-aware `typed_keys`; `77ce18c` added the drill commands to the
unformatted file. Resolved by taking `pq/uov`'s file and adding `77ce18c`'s
parts unchanged (its docs, three imports, the helpers `base64`,
`public_json` and `batch_signer`, the nine commands, their names in the
unknown-command message). So `pq/algorithms` is again a superset of its
base, and the drill commands take `@<path>` arguments and the `uov` and
`falcon` key types.

## The referee's Falcon mode

`cargo build --release -p halcyon-xrpl-core --features falcon --example
pq_referee`. The `falcon-*` commands mirror the `uov-*` ones and take
`@<path>` arguments; without the `falcon` feature they answer an error
naming it.

| Command | Arguments | Answer |
|---|---|---|
| `falcon-keygen` | | a random seed and `falcon-derive`'s answer for it |
| `falcon-derive` | `<seed>` | address, the 897-byte key, its SHA-512Half (`xrpld`'s key hash), `hf…` and `ht…` tokens, SHA-256 of the 1281-byte secret and of its `L9…` token (`validation_create`'s `validation_private_key`), the `Manifest` entry index |
| `falcon-sign` | `<seed> '<tx json>'` | the signed transaction, blob, ID, stored blob, the SDK's verdicts, `signature_len` 666 |
| `falcon-msign` | `<seed> '<tx json>'` | one `Signers` entry for the seed's account |
| `falcon-multisign` | `'<tx json>' <seed>:<key type>[:<key\|ref>] ...` | the multi-signed transaction, `Signers` in account-ID order; any key type, ML-DSA-44 also by reference |
| `falcon-batch` | `<seed> <key type> '<batch json>' [<seed>:<key type>:<account> ...]` | the inner `BatchSigners`, then the outer signature; the inner blobs and IDs; both verdicts |
| `falcon-claim` | `<seed> <channel id> <drops>` | a payment channel claim signature and its verdict |
| `falcon-validator-token` | `<master seed> <master key type> <signing seed> <sequence>` | an `xrpld` `[validator_token]` with a Falcon signing key (`[validator_key_type] falcon`; `ValidatorKeys.cpp:140-175` at `8b755aec22`), the manifest, both keys' public parts |
| `falcon-manifest` | `<master seed> <master key type> <signing seed> <sequence> [domain]` | a manifest with a Falcon signing key, as `uov-manifest` reports one |
| `falcon-revoke` | `<master seed> <master key type>` | a revocation manifest |
| `falcon-verify` | `<blob hex>` | decoded (develop's numbers, else AlphaNet's), every signature verified, re-encoded |
| `falcon-forge` | `<blob hex> flip\|unpadded\|nonzero-padding\|header` | the blob with its `TxnSignature` broken that way (`xrpld` must refuse each: `FalconAlgorithm.cpp:51-61`), and the SDK's verdict |

- **Numbering.** A transaction is encoded under the numbering its
  `NetworkID` asks for: AlphaNet's for 24100, develop's for anything else
  (a private network's 24199, or none). Each answer says which
  (`"numbering"`).
- **Randomness.** Falcon signing draws a 40-byte nonce and a 48-byte sampler
  seed from the operating system for each signature. `--random <hex>` right
  after the command gives them instead: each Falcon signature takes the next
  88 bytes, in the order the command signs (multi-signers and `BatchSigner`s
  in the order given, then the outer signature; a manifest's signing key,
  then its master key); the answer adds `random_used` and `random_left`.
  The same stream gives the same bytes, so a referee run can be replayed and
  compared byte for byte. Other key types sign as always.

## Tests

| Suite (on the build machine) | `1a6f598` (base) | `pq/uov` | `pq/falcon` | `pq/algorithms` |
|---|---|---|---|---|
| `cargo test --workspace` (default features) | 1434 | 1467 | 1471 | **1535** |
| `cargo test -p halcyon-xrpl-core --features pq` | 1053 | 1130 | 1053 | **1125** |
| `cargo test -p halcyon-xrpl-client --features pq` | 433 | 437 | 433 | **437** |
| `cargo test -p halcyon-xrpl-sdk --features pq` | 59 | 60 | 59 | **60** |
| `cargo test -p halcyon-xrpl-core --features falcon` | — | — | 1100 | **1179** |
| `cargo test -p halcyon-xrpl-client --features falcon` | — | — | 433 | **437** |
| `cargo test -p halcyon-xrpl-sdk --features falcon` | — | — | 59 | **60** |
| `cargo test -p halcyon-xrpl-core --features pq,falcon` | — | — | — | **1179** |
| `cargo test --workspace --all-features` | — | — | — | **1770** |
| `cargo test -p halcyon-xrpl-uov` | — | — | — | **31** |
| `cargo test -p halcyon-xrpl-falcon` | — | — | 37 | **37** |

Every run passes; none is ignored (doc tests included; the live Testnet
tests are off without `--cfg xrpl_live_tests`). The other columns are the
branches' own logs. How the counts add up:

- **Default features**: 1434 + `pq/uov`'s 33 + `halcyon-xrpl-falcon`'s 37
  + `halcyon-xrpl-uov`'s 31 = 1535. The UOV tests that moved were all
  behind `pq`, so the default count only gains the new crate's.
- **Core with `pq`**: `pq/uov`'s 1130, less the 7 tests that moved to the
  crate (5 unit tests of the arithmetic, the solver and the sizes; the 2
  of `kat.rs`), plus 2 new tests of the wrapper (the constants and errors
  are the crate's and the old ones; `sign` draws a fresh salt) = 1125.
- **Core with `falcon`**: 1125 + `pq/falcon`'s 47 + `tests/algorithms.rs`'s
  7 = 1179; `pq,falcon` is the same feature set (`falcon` turns on `pq`).
- **`halcyon-xrpl-uov`**: 7 unit tests (the 5 moved, error messages, the
  family-seed paths agree), 2 of `kat.rs`, 22 doc tests.

Also on the build machine:

| Check | Result |
|---|---|
| pqov's known answers, release (`cargo test --release -p halcyon-xrpl-uov --test kat`) | 100 of 100 entries equal pqov's; the file's SHA-256 is pqov's `cf1de4ef…f592` |
| The oracle, pqov `fac2ec1`'s reference C (`uov-oracle`, 200 cases, release) | 200 cases equal (public keys, 278,087-byte expanded secret keys, signatures with the same salt, verdicts both ways, and `crypto::uov::sign`'s random salts); 400 tampered and 200 foreign-key refusals agree; 800 random signatures and 800 changed public keys get the same verdict (6 accepted by both): exactly the `pq/uov` run's figures |
| The referee's Falcon mode (`smoke_falcon.py`, release `pq_referee` of `a6a45a6`, SHA-256 `80c09eef…0c25`) | 37 of 37 checks, below |
| Clippy, `-D warnings`, all targets | clean: `halcyon-xrpl-uov`; core, client and SDK with `falcon` and with `pq`; the workspace with default features and with `--all-features` |
| `no_std` | `cargo check -p halcyon-xrpl-core --no-default-features` with and without `pq`; `cargo check -p halcyon-xrpl-uov` |
| Rustdoc, `-D warnings` | clean: the two algorithm crates, core, client and SDK with `falcon`; with `pq`; the workspace with default features and `--all-features` |
| `cargo package -p halcyon-xrpl-uov` | 8 files, built from the package |
| The final run, on the committed tree | clippy (`falcon`, `--all-features`, the crate), `halcyon-xrpl-uov` 31, the workspace 1535, core with `falcon` 1179, `--all-features` 1770, rustdoc, packaging, the smoke test and `rustfmt` again: all as above |
| `rustfmt --check` | clean for every file this branch touched |

The smoke test's checks: `falcon-derive` gives `xrpld`'s seeded vector (key
hash `0415C929…A0DE`, `rEhdoydvjTGJ5L3UQE2vn9Du2nQDNt1gtK`, xrpl.js's key)
and tokens of the right prefixes and lengths; `falcon-keygen` equals
`falcon-derive` of its seed; **`falcon-sign --random 00..57` of xrpl.js's
payment gives xrpl.js's PQClean-signed blob byte for byte**, verifies,
uses 88 bytes; the same stream gives the same blob, the operating system's
another; a stream that is not whole draws is refused, and an unused draw is
reported; `falcon-verify` of `xrpld`'s own signed payment (its hash, a
re-encoding to the same bytes); the four forgeries are refused by the SDK
(the unpadded one shorter than 666 bytes) and an unknown one is refused;
signing and verifying under AlphaNet's numbers (`"numbering": "alphanet"`);
`falcon-multisign` with a Falcon, a secp256k1 and an ML-DSA-44 signer by
reference (three sorted `Signers`, valid with the referenced key,
unresolved without, one draw); `falcon-msign`; `falcon-batch` (outer and
`BatchSigner` valid, two inner IDs, two draws); `falcon-claim`;
`falcon-validator-token` Falcon/Falcon (3,144 bytes, a 1281-byte secret,
the token's manifest is the manifest) and secp256k1/Falcon (1,682-1,684);
`falcon-manifest` with a 22-byte domain (3,168), refused for a UOV master,
reproducible with a stream; `falcon-revoke` (1,575); the drill commands
with Falcon keys (`keys-as`, `sign-as`, `channel-claim`,
`manifest-revoke`, `multisign`) and `keys-as` of a UOV key (no token);
`uov-derive` still under AlphaNet's numbers; an unknown `falcon-` command
names the commands.

## Commands

On the build machine, each run under the shared build lock and the guard
that stops a run below a RAM or disk floor, through the post-quantum lab's
wrapper with this tree's own source and target folders (`F` = the `falcon`
features of core, client and SDK; `Q` = their `pq` features):

```text
cargo clippy -p halcyon-xrpl-uov --all-targets -- -D warnings
cargo clippy -p halcyon-xrpl-core -p halcyon-xrpl-client -p halcyon-xrpl-sdk --features $F --all-targets -- -D warnings
cargo clippy -p halcyon-xrpl-core -p halcyon-xrpl-client -p halcyon-xrpl-sdk --features $Q --all-targets -- -D warnings
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo check -p halcyon-xrpl-core --no-default-features [--features pq]
cargo check -p halcyon-xrpl-uov
cargo build --release -p halcyon-xrpl-core --features falcon --example pq_referee
python3 -I smoke_falcon.py <pq_referee> crates/xrpl-core/tests/vectors/falcon_xrpljs.json
cargo test -p halcyon-xrpl-uov --no-fail-fast
cargo test -p halcyon-xrpl-falcon --no-fail-fast
cargo test --workspace --no-fail-fast
cargo test -p halcyon-xrpl-{core,client,sdk} --features pq --no-fail-fast
cargo test -p halcyon-xrpl-{core,client,sdk} --features falcon --no-fail-fast
cargo test -p halcyon-xrpl-core --features pq,falcon --no-fail-fast
cargo test --workspace --all-features --no-fail-fast
cargo test --release -p halcyon-xrpl-uov --test kat -- --nocapture
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p halcyon-xrpl-uov -p halcyon-xrpl-falcon \
    -p halcyon-xrpl-core -p halcyon-xrpl-client -p halcyon-xrpl-sdk --features $F
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps -p halcyon-xrpl-core -p halcyon-xrpl-client \
    -p halcyon-xrpl-sdk --features $Q
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps [--all-features]
cargo package -p halcyon-xrpl-uov --allow-dirty
PQOV_SRC=<pqov checkout at fac2ec1> UOV_ORACLE_CASES=200 \
    cargo test --release --manifest-path uov-oracle/Cargo.toml -- --nocapture
rustfmt --edition 2021 --check <the files this branch touches>
```

The smoke driver (`smoke_falcon.py`, kept in the run folder, not in the
repository) runs the release `pq_referee` offline and checks every Falcon
command and the drill commands with Falcon keys; its checks are listed
under Tests.

## Failures and lessons

- **The base had moved.** `pq/dilithium` gained `77ce18c` (the drill
  commands) after both branches left it. Read `git log
  <base>..<base branch>` before a merge of two siblings: merging only the
  two would have left `pq/algorithms` behind its own base, and the Falcon
  mode would have copied commands the base already had.
- **The first clippy run** stopped on one error in the new test (an unused
  import of `SigningKey`: `Keypair` has inherent `sign_signing_data` and
  `verifying_key`, so the trait was never needed), and a failed target ends
  clippy's run for that feature set before it reaches the other targets.
  After the fix every feature set was run again, the example included.
  Nothing else failed to compile; the closure-lifetime trap of a `|keys|
  Signer { keys, stream }` closure was avoided by a constructor, found by
  reading before the build.
- **Desk-check what a command does with every key it takes.** The first
  draft of the Falcon mode called `verify_transaction(..)?` on every signed
  transaction, which is an error, not `false`, when a signer signs by
  reference (a UOV key, an ML-DSA-44 key by `F1`): `falcon-multisign` with a
  `dilithium:ref` signer would have failed. The answers now carry the error
  as the verdict and resolve references with the signers' own keys.
- **Test a `no_std` crate on its own, not only in the workspace.** Three
  of the new crate's doc examples use `hex::decode(..)?`, whose error is a
  `std::error::Error` only with `hex`'s `std` feature. `cargo test
  --workspace` passed them (core turns that feature on, and Cargo unifies
  it), `cargo test -p halcyon-xrpl-uov` failed them. The crate's
  dev-dependency now asks for `hex/std` itself; the library stays `no_std`.
- **A doc example holds a published vector or nothing.** The crate's
  `derive_seed` example needs the 16 bytes inside `snMwVWs2…`; they were
  decoded from the base58 seed and checked against `xrpld`'s
  `77AAED26…8278` before they went in.
- **The lockfile and formatting come back from the build machine.** The
  wrapper copies the local tree over the remote one, so the `Cargo.lock`
  the first remote run updated (the new crate) was copied back before the
  next run, and so were the files `rustfmt` rewrote there (no tool runs on
  the development machine).
- **rustfmt and the move.** In the crate, `SecretKey::sign_with_salt`'s
  signature fits on one line (its error type is shorter than
  `CoreError`); the drill commands merged from `77ce18c` were not
  formatted and are now.

## Left undone

- **Pushing** (blocked on purpose), and with it CI: the new crate builds on
  every target CI has (pure Rust), but `cargo package --workspace` and
  `cargo-semver-checks` need `halcyon-xrpl-uov` and `halcyon-xrpl-falcon`
  published (or Cargo's workspace packaging) before `halcyon-xrpl-core`
  packages; publish order: the two algorithm crates, then core.
- **The Falcon referee and the Falcon transaction drill** themselves: the
  commands are ready (and pass an offline smoke test); the runs against
  `xrpld` are next. Not yet submitted to an `xrpld`: Falcon multi-signing,
  `Batch`, counterparty, sponsor and manifests (checked against the SDK's
  own verification and AlphaNet's real manifests only).
- **The validator engine's use of `halcyon-xrpl-uov`**: the crate is ready
  for it; the engine still has to depend on it.
- **rustfmt drift of the base** (`falcon-2026-12-08.md`): the files this
  branch touched are formatted; the base's other unformatted files are not,
  so `cargo fmt --all --check` still fails until they are formatted once.
- **Rules the SDK cannot see**, as before: it does not know which of
  `Quantum`, `QuantumUOV` and `QuantumFalcon` a ledger has enabled.
