# Testing

How the SDK is tested, where each test's data comes from, and how to run or
refresh it. [PARITY.md](PARITY.md) lists what the tests establish against
`rippled` 3.5.0, with the numbers.

## Running the tests

```bash
cargo test --workspace                  # everything offline: unit, fixtures, doc examples, CLI
cargo test -p halcyon-xrpl-core         # one crate
cargo test codec_ -- --nocapture        # by name, with the tests' own counts printed
cargo test -p halcyon-xrpl-core --features falcon   # with Falcon-512 keys (builds C: needs a C compiler)
cargo test --release -p halcyon-xrpl-uov --test kat -- --nocapture   # all 100 of pqov's UOV known answers (a debug build checks 3)
RUSTFLAGS="--cfg xrpl_live_tests" cargo test -p halcyon-xrpl-sdk --test live_testnet -- --nocapture   # the live Testnet test
XRPL_PQ_XRPLD=http://127.0.0.1:15905 cargo test -p halcyon-xrpl-sdk --features falcon --test pq_xrpld -- --nocapture   # against a standalone post-quantum xrpld
```

The offline suite needs no network and takes well under a minute on a laptop.
The live test needs the XRPL Testnet faucet and takes about two minutes.

## How the tests are organized

| Kind | Where | What it holds |
|---|---|---|
| Unit tests | `#[cfg(test)]` module of each source file | The rules of one module, often with `rippled`'s own answers as the expected values |
| Fixture tests | `crates/*/tests/*.rs` | Whole-crate behaviour against recorded real-network data |
| Doc examples | `///` and `//!` comments | Every example in the API docs compiles and runs |
| Transport tests | `#[cfg(test)]` of `client.rs`, `ws.rs`, `http.rs` | `submit_and_wait` and `autofill` against a mock server that answers each call as `rippled` would (every outcome path, on a paused clock); the WebSocket client against a local WebSocket server (per-subscription events, drop closes, reconnect and resubscribe); HTTP body caps and URL-free errors against a local server |
| CLI tests | `crates/xrpl-cli/tests/cli.rs` | The offline `hxrpl` commands, run as a user would; the `--yes` guard against a local server that says which network it is on |
| Live test | `crates/xrpl-sdk/tests/live_testnet.rs` | End to end on Testnet (`--cfg xrpl_live_tests`) |
| Post-quantum end to end | `crates/xrpl-sdk/tests/pq_xrpld.rs` | The client and SDK helpers against a standalone `xrpld` of XRPLF's post-quantum branches (`XRPL_PQ_XRPLD`; skipped without it) |
| Fuzz targets | `fuzz/fuzz_targets/` | Never panic, and round trips hold, on any input |
| Benchmarks | `benchmarks/` | Speed against xrpl-rust on the same inputs ([BENCHMARKS.md](BENCHMARKS.md)) |

## The fixtures

Expected values come from real servers and networks, not from this SDK. Each
fixture records where it came from.

| File | Contents | Source |
|---|---|---|
| `crates/xrpl-core/tests/fixtures/rippled_signed_transactions.jsonl` | One of each of the 83 user transaction types, every field filled, with `rippled`'s `tx_blob` and `hash` | `rippled` 3.5.0 `sign`, offline |
| `crates/xrpl-core/tests/fixtures/transactions.jsonl` | 186 transactions, 51 types, as validated | Mainnet and Testnet (`tx`) |
| `crates/xrpl-core/tests/fixtures/mainnet_ledger_objects.jsonl` | 20 ledger entries, 15 types | Mainnet ledger #107827070 (`ledger_data`) |
| `crates/xrpl-core/tests/fixtures/xrpljs/` | Transaction metadata and expected balance changes | xrpl.js's own test fixtures |
| `tests/vectors/codec-fixtures.json` | 34 transactions and 261 ledger entries with their bytes | XRPLF codec fixtures (shared with xrpl.js) |
| `crates/xrpl-core/src/codec/definitions.json` | Every type, field and result code | `rippled` 3.5.0 `server_definitions` |
| `crates/xrpl-client/tests/fixtures/rippled/` | 45 recorded responses: every public `rippled` and Clio method, some in two forms (binary, with options); API version 2 | `rippled` 3.4.1 on mainnet; Clio (`s2.ripple.com`) for Clio-only methods; Testnet for what the live test creates |
| `crates/xrpl-client/tests/fixtures/streams/` | Messages of every stream kind, and `path_find` updates, API version 2 | `rippled` 3.4.1 on mainnet (WebSocket) |
| `crates/xrpl-core/tests/vectors/dilithium_keys_rippled.json` | 95 seeds with the SHA-512Half of their ML-DSA-44 public and secret keys and their addresses, and the `"masterpassphrase"` known answer (the `pq` feature) | `rippled` `xrplf/quantum` branch at `ee54310ad4`, `SecretKey_test.cpp` (`kDilithiumTestVectors`, lines 1722-2200; lines 404-421), transcribed by script |
| `crates/xrpl-core/tests/vectors/acvp_ml_dsa_44_{keygen,siggen,sigver}.json` | Every ML-DSA-44 test of NIST's ACVP keyGen (25), sigGen (120) and sigVer (60) vector sets for FIPS 204, unchanged, each answer checked against `expectedResults.json` (the `pq` feature) | `usnistgov/ACVP-Server` at `c719d09ba78c58c8a2083f0967c23fafb2e088bc`, `gen-val/json-files/ML-DSA-*-FIPS204/internalProjection.json`, ML-DSA-65 and -87 groups left out, by script |
| `crates/xrpl-core/tests/vectors/dilithium_xrpljs.json` | A dilithium payment signed by an `xrpld` of the `xrplf/quantum` branch: seed, key, address, signing data, signature, signed blob and hash (the `pq` feature) | xrpl.js `xrplf/quantum` branch at `15368c0b5f`, `packages/ripple-keypairs/test/fixtures/dilithium.json`, unchanged inside a header |
| `crates/xrpl-core/tests/fixtures/pq_xrpld_e2e.json` | A `PQPublicKey` and a `Manifest` entry as `ledger_entry` returned them, and an applied `PQKeySet` and `SetManifest` blob with its ID, from each of two servers (develop numbers; AlphaNet's): every typed post-quantum model against what a real `xrpld` wrote | the SDK's end-to-end tests (`pq_xrpld.rs`, `XRPL_PQ_RECORD`) against standalone `xrpld`s of `xrplf/quantum` @`683bd971f0` and `xrplf/alphanet-uov-falcon` @`8b755aec22`, 2026-12-08 (throwaway keys), extracted from the records by script |
| `crates/xrpl-core/tests/fixtures/witness_separation_683bd97.json` | 20 ledgers made under the `WitnessSeparation` amendment (transactions stored without their signatures), as `ledger` answers with `binary`, `transactions`, `expand`, API version 2, and each of their 20 transactions as submitted | a standalone `xrpld` of XRPLF's `xrplf/quantum` at `683bd971f0` with `Quantum`, `WitnessSeparation` and `OnChainManifests` enabled at genesis, the post-quantum referee's run of 2026-12-08 (throwaway keys) |
| `crates/xrpl-core/tests/vectors/key_tokens_rippled.json` | The base58 node and account key tokens of the `"masterpassphrase"` seed for secp256k1, Ed25519 and ML-DSA-44 (1799- and 3503-character tokens), with its node ID and addresses | `rippled` `xrplf/quantum` branch at `ee54310ad4`, `Seed_test.cpp` (lines 114-503), joined from its split string literals |
| `crates/xrpl-falcon/tests/vectors/falcon_padded_512_kat0.rsp` | NIST's known-answer entry 0 for Falcon-padded-512 (seed, message, keys, signed message), regenerated byte for byte by `tests/kat.rs`; its SHA-256 is liboqs's pinned value (the `falcon` feature's crate) | liboqs 0.16.0 `kat_sig Falcon-padded-512` (`tests/KATs/sig/kats.json`, "single" = `91842d41…0395`); built from the constants of `rippled` `xrplf/falcon` @`f8b9b53bea` `Falcon.cpp:36-164` and the NIST DRBG's `seed`, by script, and checked against that hash |
| `crates/xrpl-core/tests/vectors/falcon_xrpljs.json` | A falcon wallet from the seed of entropy 00..0F (`xrpld`'s own seeded vector): key, address, a payment's signing data, PQClean's signature, the PQClean-signed blob, and the same payment as a standalone `xrpld` of `xrplf/falcon` signed it, with its hash (the `falcon` feature) | xrpl.js `xrplf/falcon` branch at `3522e88f8f`, `packages/ripple-keypairs/test/fixtures/falcon.json` and `packages/xrpl/test/fixtures/rippled/falconPayment.json`, unchanged inside a header |
| `crates/xrpl-core/tests/vectors/falcon_xrpld.json` | `xrpld`'s Falcon answers for 100 seeds (`wallet_propose`: key, address, `ht…` token) and, for 8 of them, `validation_create` (`hf…` and `L9…` node tokens), an offline-signed payment and a payment channel claim (the `falcon` feature) | a standalone, offline `xrpld` of XRPLF's `xrplf/alphanet-uov-falcon` at `8b755aec22` (`0.0.0-dev+8b755ae`, binary SHA-256 `e9f62ece…f05f`) with `QuantumFalcon` enabled, 2026-12-08, by `crates/xrpl-core/scripts/record_falcon_xrpld.py` (`collect`, then `shape`, which reproduces the file byte for byte from the raw answers); the seeds' text forms left out (throwaway keys) |
| `crates/xrpl-uov/tests/vectors/uov_kat_ip_pkc.json` | The SHA-256 of each of the 100 entries of pqov's NIST known-answer file for OV-Ip-pkc (`PQCsignKAT_278087.rsp`) and of the whole file, which `tests/kat.rs` regenerates byte for byte through `halcyon-xrpl-uov` (the crate behind the `pq` feature's UOV keys) | the `.rsp` pqov `fac2ec1fe6`'s own reference build wrote (`make VARIANT=2 PARAM=3 KAT=1 PQCgenKAT_sign`), whose SHA-256 is pqov's `SHA256SUMS` line (`cf1de4ef…f592`) |
| `crates/xrpl-core/tests/vectors/uov_xrpld.json` | `xrpld`'s three UOV key vectors (seed, key form SHA-256, key id, `F1` and `F2` references, key hash, message, salt, signature), their NodeIDs, and `xrplf/uov`'s family-seed wallet vector (the `pq` feature) | `xrplf/alphanet-uov-falcon` @`8b755aec22` `UOV.cpp:53-96`, byte-identical in `xrplf/uov` @`666fc1d9d2` `UOVVectors.h` and xrpl.js `xrplf/uov` @`5feb115f75` `uov.json`, compared field by field |
| `crates/xrpl-core/tests/vectors/uov_xrpld_auf.json` | A standalone `xrpld`'s UOV answers for 24 seeds: `wallet_propose` and `validation_create` with `key_type: uov`, two offline-signed `AccountSet`s, a refused `channel_authorize`, and `server_definitions` (the `pq` feature) | a standalone, offline `xrpld` of `xrplf/alphanet-uov-falcon` @`8b755aec22` with `QuantumUOV` enabled, 2026-12-08; nothing submitted; key forms kept as SHA-256 |
| `crates/xrpl-falcon/tests/vectors/xrpld_seeded_keys.txt` | The same 100 seeds with SHA-512Half of `xrpld`'s public key, a line each (the `falcon` feature's crate) | derived from `falcon_xrpld.json` by script |
| `crates/xrpl-core/tests/vectors/falcon_alphanet.json` | AlphaNet's validator list as served (a Falcon publisher key and 3,144-byte manifest, six validators with Falcon masters and 3,168-byte manifests, the publisher's signature over the blob: fifteen signatures `xrpld` made) and the six validators' `hf…` keys from its status feed (the `falcon` feature) | `https://alphanet.vl.xrplf.org/vl.json` and `https://alphanet.ws.xrplf.org/status/api/network`, read 2026-12-08 15:45Z; the list unchanged inside a header with its SHA-256 |

The recordings keep every field, but not what identifies the server they
were recorded from: in `server_info` and `server_state`, the host name
(`hostid`) and node key (`pubkey_node`) are replaced, and the file's
`"scrubbed"` list names them (the recorder does this itself).

Unit tests that compare against `rippled` carry a comment saying which call
produced the expected value (for example `// rippled 3.4.1 offline sign of
the Payment ...`), so any expected value can be re-derived.

### Refreshing fixtures

- **Responses.** `crates/xrpl-client/scripts/record_fixtures.py responses
  --rippled <url>` sends each recorded request again to a mainnet `rippled`
  (the Clio-only ones to a mainnet Clio), in API version 2, and writes the
  answers in place; `record_fixtures.py streams --ws <url>` records the
  stream messages, an order book snapshot and a `path_find` search from a
  `rippled`'s admin WebSocket. The Testnet recordings come from the live
  test run with `XRPL_RECORD_DIR=<dir>`: it writes the responses to the
  requests it makes in the fixture format; copy them into
  `crates/xrpl-client/tests/fixtures/rippled/`.
- **`Number` rules.** `crates/xrpl-core/scripts/probe_number.py` asks a
  `rippled` node (through `simulate`, which applies nothing) how it writes and
  reads `Number` values. The tables in `src/codec/number.rs` are its answers.
- **Token values.** `crates/xrpl-core/scripts/probe_iou.py` asks the same
  way how `rippled` reads a token value from JSON (syntax, rounding, range);
  the table in `src/types/amount.rs` (`reads_token_values_as_rippled_does`)
  holds its answers.
- **Ledger entry IDs without a sample.** `rippled`'s `ledger_entry` reports
  the index it computes even for an entry that does not exist; the expected
  IDs in `hashes.rs` (`new_keylets_match_rippled`) came from it.
- **Definitions and typed models.** When `rippled` releases a new version
  (the weekly definitions check opens an issue), record its
  `server_definitions` result over
  `crates/xrpl-client/tests/fixtures/rippled/server_definitions.json`, copy
  its types, fields, transaction and ledger entry types and result codes into
  `crates/xrpl-core/src/codec/definitions.json` (CI checks the two agree),
  and run `crates/xrpl-core/scripts/gen_transactions.py` and
  `gen_ledger_objects.py`.
  These regenerate the typed transactions, ledger entries and flags. The
  test `every_type_is_checked_against_rippled` then names any new transaction
  type that no fixture covers yet.

## The live Testnet test

`--cfg xrpl_live_tests` (in `RUSTFLAGS`) enables `crates/xrpl-sdk/tests/live_testnet.rs`. It
funds two wallets from the Testnet faucet, submits one transaction of each
kind that creates a ledger entry, two batches and a multi-signed transaction,
and checks every hash, entry ID and parsed response against what the network
did. A transaction whose amendment Testnet has not enabled (`temDISABLED`) is
skipped, not failed. CI runs it after every push to `main`.

## The post-quantum end-to-end tests

`crates/xrpl-sdk/tests/pq_xrpld.rs` (the `http` and `pq` features; Falcon-512
with `falcon`) runs the client and SDK helpers against a real `xrpld` of
XRPLF's post-quantum branches. Without `XRPL_PQ_XRPLD` every test passes at
once, saying it was skipped, so the suite runs offline everywhere.

Point `XRPL_PQ_XRPLD` at the admin RPC port of a **standalone** `xrpld`
(`xrpld --conf <file> -a --start`), bound to 127.0.0.1, started for the run
and stopped after it: the tests fund accounts from the standalone genesis
account and close ledgers themselves (`ledger_accept`). The server's
`server_definitions` decide what runs: under the develop numbers
(`xrplf/quantum` @`683bd971f0`, or @`ab285170bf` with rippled 3.5.0 merged
in) the ML-DSA-44 checks, under AlphaNet's (`xrplf/alphanet-uov-falcon`
@`8b755aec22`) the UOV, Falcon-512 and ML-DSA-44 checks; a check that needs
an amendment the server has not enabled says so and passes, and where an
outcome depends on `fixCleanup3_5_0` the test reads whether it is enabled
and expects that outcome. The tests take turns (one ledger, one genesis
account).

| Test | What it proves |
|---|---|
| `codec_definitions_are_the_servers_and_check_their_hash` | `codec_definitions` / `from_server_definitions` read the server's numbers, refuse a cut answer, and agree with the bundled profile on every post-quantum item and `PqResult`; under the develop numbers the bundled definitions (3.5.0's and the post-quantum items) agree with the server's on every item both have |
| `autofill_prices_a_pq_key_set_and_submit_and_wait_applies_it` | `autofill`'s `PQKeySet` fee is the profile's (one drop less is `telINSUF_FEE_P`), both proofs apply through `submit_and_wait`, the fee charged is exactly autofill's, and the answer reads back as the typed model |
| `ledger_entry_finds_a_published_key_by_every_form` | every `ledger_entry` form the server takes finds the entry (and the forms it does not take are refused), typed as `PQPublicKey` |
| `submit_and_wait_applies_each_algorithm` | `sign_and_submit` with each algorithm the server has, by key and by reference |
| `multisigning_takes_every_key_type` | `autofill_for_multisigning`, `sign_for_multisigning` with every key type, `collect_signers_with_keys`, through `submit_and_wait` and `submit_multisigned` |
| `manifests_go_on_the_ledger_and_read_back` | `autofill` of a typed `SetManifest` gives `SetManifest::envelope`, `submit_and_wait` applies it, `submit {manifest}` builds the same bytes, `manifest_entry` by every form, typed `Manifest` entries, the profile's `tefPAST_MANIFEST_SEQ`, and a fee off by one refused at ingress |
| `witness_separation_omits_signatures_and_the_sdk_reads_it` | under `WitnessSeparation`: `verified_ledger`, `verify_ledger_response` of an API version 1 binary answer, and `signatures_omitted` |
| `a_batch_with_a_multisigned_batch_signer_is_applied` | a `Batch` whose other account approves through its signer list (`sign_batch_for`, `multisigned_batch_signer`, `add_batch_signers`), one per key type the server takes for the members (by key and by reference); the `BatchSigner` has no `SigningPubKey`, and `autofill` gave the inner transactions the network's `NetworkID` above 1024. The old form (`SigningPubKey: ""` beside the `Signers`) is `temBAD_SIGNATURE` under `fixCleanup3_5_0` and applied without it (needs `BatchV1_1`) |
| `a_batch_s_inner_transactions_carry_the_network_id` | `autofill` gives a `Batch`'s inner transactions the network's `NetworkID` above 1024 and none at 1024 or below, and the batch is applied; with the inner `NetworkID` taken out or another network's (above 1024), or present (1024 or below), `xrpld` refuses it, `temINVALID_INNER_BATCH` (needs `BatchV1_1`) |
| `a_weak_ed25519_signing_key_is_refused` | the SDK refuses to sign or multi-sign with a weak Ed25519 key and `verify_transaction` refuses one; built by hand (a signature anyone can make for the identity point), a payment from the identity key's account, from its unreduced encoding's, and one multi-signed by a signer-list member with the identity key are `temBAD_SIGNATURE` under `fixCleanup3_5_0` and applied without it |
| `a_loan_s_multisigned_counterparty_signature_is_applied` | a vault, a loan broker, and a `LoanSet` whose `CounterpartySignature` the broker's owner gives through its signer list (`sign_for_counterparty`, `add_counterparty_signers`; `autofill` prices its signers); the old form of the `CounterpartySignature` as for a `BatchSigner` (needs `LendingProtocol`, `SingleAssetVault`, `MPTokensV1`) |
| `a_multisigned_sponsor_signature_is_applied` | `sign_for_sponsor` and `add_sponsor_signers`; the old form of the `SponsorSignature` as for a `BatchSigner` (needs the `Sponsor` amendment) |

`XRPL_PQ_RECORD=<file>` appends every submission (its intent, the expected
and the actual outcome, read back with `tx`) and every `ledger_entry` answer
to a JSON record, which the post-quantum lab's transaction log reads.
`docs/post-quantum/sdk-quality-2026-12-09.md` has the runs and their
results, `docs/post-quantum/sdk-090-merge-2026-12-09.md` the runs with
`fixCleanup3_5_0` after the 0.9.0 merge, and
`docs/post-quantum/sdk-batch-networkid-2026-12-09.md` the inner-`NetworkID`,
weak-key and `LoanSet` runs (networks 1025, 1024 and 24100; a vault and a
loan broker with the lending amendments).

## Fuzzing

```bash
rustup toolchain install nightly && cargo install cargo-fuzz
python3 fuzz/seed_corpus.py                       # seed every target from the fixtures
cargo +nightly fuzz run fuzz_roundtrip            # until stopped
cargo +nightly fuzz run fuzz_roundtrip -- -max_total_time=120
cargo +nightly fuzz run fuzz_roundtrip fuzz/artifacts/fuzz_roundtrip/crash-…   # replay a crash
```

| Target | Requires |
|---|---|
| `fuzz_decode` | Decoding any bytes never panics |
| `fuzz_roundtrip` | Whatever decodes encodes again, and decodes to the same JSON |
| `fuzz_encode` | Encoding any JSON, for submission or for signing, never panics |
| `fuzz_models` | Typed transactions and ledger entries never panic on any JSON, and a typed transaction writes back what it read |
| `fuzz_hashes` | Transaction hashes and Batch signing data never panic, from bytes or JSON |
| `fuzz_utils` | The string and metadata utilities never panic |
| `fuzz_amount` | The amount codec never panics |
| `fuzz_address` | Address and seed decoding never panic |

CI fuzzes each target for a minute on every pull request and for 15 minutes
every Monday, and uploads any crashing input.

## Minimum supported Rust version

Every crate needs Rust 1.88: for the URL handling in `reqwest`, and for the
RustCrypto releases with the fixes for RUSTSEC-2026-0387 (`crypto-bigint`
0.7.6 needs 1.87, `sha2` 0.11.1 needs 1.88). Each crate declares it as
`rust-version`. CI checks it with the locked dependencies, so a dependency
update that raises it fails there before it reaches a release. Raising the
MSRV is a minor-version change and goes in the CHANGELOG, except when a
security fix needs it: then the patch release raises it and says so (0.8.2,
`halcyon-xrpl-core` from 1.85).

## Continuous integration

`.github/workflows/ci.yml` runs on every push and pull request:

| Job | Runs |
|---|---|
| Test | `cargo test --workspace` on Linux, macOS and Windows |
| SemVer | `cargo-semver-checks` against the release on crates.io: no breaking change unless the version says so |
| Package | `cargo package --workspace`: each crate builds from its packaged files alone |
| Clippy | `cargo clippy --workspace --all-targets --all-features -- -D warnings` |
| Format | `cargo fmt --check` |
| MSRV | `cargo check --locked` on Rust 1.88: every crate with all features, and core with none (`no_std`) |
| WASM build | Clippy for `wasm32-unknown-unknown` (core, client, SDK, with `wasm`), and the client's unit tests in Node.js |
| Features | Clippy for the client and the SDK with no features, `http` only and `ws` only |
| Definitions | The codec's definitions are the recorded `server_definitions` answer (`check_definitions.py --offline`) |
| Benchmarks and examples | The benchmarks and the Cloudflare Worker example (outside the workspace) build |
| Docs | `cargo doc` with warnings as errors, on stable and as docs.rs builds it (nightly, `--cfg docsrs`); every relative link in the crates' READMEs resolves on crates.io and on GitHub (`scripts/check_readme_links.py`) |
| Licences and sources | `cargo-deny`: every dependency's licence is allowed, crates come from crates.io |
| Security Audit | `cargo audit` against the RustSec database |
| Live Testnet Tests | The live test (`--cfg xrpl_live_tests`), after pushes to `main` |

`.github/workflows/fuzz.yml` runs the fuzz targets as described above.

`.github/workflows/definitions.yml` runs every Monday (and by hand): it
compares `rippled`'s definitions on Devnet, Testnet and mainnet with the
SDK's (`crates/xrpl-core/scripts/check_definitions.py`), and when a network
knows something new (a transaction type, field, ledger entry, result code
or flag) opens an issue that lists exactly what changed and how to catch up.
Devnet gets a new `rippled` first, so the issue comes before mainnet
changes.

## The rules the code is held to

The workspace denies, in library code:

- `unsafe`;
- `unwrap` and `expect`;
- unchecked indexing.

A test module opts out explicitly with
`#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]`.
Every public item is documented (`#![warn(missing_docs)]`, with docs built
with warnings as errors).
