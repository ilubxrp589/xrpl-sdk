# The post-quantum branch to release quality (2026-12-09)

What the `pq/algorithms` branch gained to be released: typed models of the
post-quantum transactions, ledger entries and results; the client and SDK
helpers proven end to end against real `xrpld` builds of XRPLF's branches;
the helpers an earlier review found missing; and the cleanup (formatting,
lints and docs in every feature combination, packaging in publish order).
This file is the log: what changed and why, the rules each change follows
with the `xrpld` lines that set them, the end-to-end runs and their
results, the test matrix with counts, the publish order, what failed on the
way, and what is left.

Line numbers are XRPLF's files at the commits named: Q is `xrplf/quantum`
@`683bd971f0` (the develop numbers), AUF `xrplf/alphanet-uov-falcon`
@`8b755aec22` (AlphaNet's numbers), U8 `xrplf/uov` @`666fc1d9d2`. "The build
machine" is the separate machine every build, test and `xrpld` ran on, each
under the shared build lock and a guard that stops a run below a RAM or disk
floor; nothing was built or run on the development machine. The branch is
local; nothing was pushed.

## Commits

| Commit | What |
|---|---|
| `b3fa26e` | `cargo fmt --all` of the base's six unformatted files, and nothing else |
| `804e560` | core: the typed models, `PqResult`, multi-signed sponsor signatures; API version 1 ledger answers, `SetManifest` hashing, `manifest_key_name` without `pq`, rustdoc without `std`; `tests/post_quantum_models.rs` and the real-`xrpld` fixture |
| `827c645` | client and SDK: `SetManifest` in `autofill` and `submit_and_wait`, every `ledger_entry` form, `collect_signers_with_keys`, the `Wallet` sponsor helpers; `tests/pq_xrpld.rs` |
| (this one) | this file, CHANGELOG, CONTRIBUTING (publish order), TESTING, PARITY |

The lab's transaction log has every submission of the end-to-end runs, with
a screenshot of each (`referee/sdk-e2e-*.json`, 110 rows).

## 1. Typed models

`formats.rs` in `transaction/models` and `types/ledger_object` is generated
from `rippled` 3.4.1's `server_definitions`, which has none of the
post-quantum items. The new models are written by hand beside it
(`transaction/models/post_quantum.rs`, `types/ledger_object/post_quantum.rs`)
in the generated style: `#[non_exhaustive]` structs, `rippled`'s names,
`new` with the required fields and `with_…` for the others, a doc example
on every item. `Tx` and `LedgerObject` gain a variant for each, through a
macro that appends them to the generated list, so the generated files are
untouched. `POST_QUANTUM_NAMES` (one in each module) lists them.

JSON names a field, not its number, so one struct serves every numbering
that uses its names; the numbers come from the active definitions
(`Definitions::scope`) when it is encoded. Where a rule differs between
numberings, `validate()` and the fee helpers follow the active profile.

### Transactions

| Model | Develop (Q) | AlphaNet (AUF) | `xrplf/uov` (U8) |
|---|---|---|---|
| `PQKeySet` | 96; `PQPublicKey` Blob 52, `PQKeyID` Hash160 5, `PQKeySignature` Blob 53 | 242; the same names, Blob 246, Hash160 254, Blob 247 | (named `PublicKeySet`) |
| `PublicKeySet` | — | — | 96; `KeyForm`, `KeyID`, `KeySignature` |
| `SetManifest` + `SignedManifest` | 97; `Manifest` STObject 40 | 253; STObject 240 | 97 |

(`transactions.macro:1090-1108` at Q and U8, `:1090-1110` at AUF;
`sfields.macro:33, 174, 226, 340-342, 424`.)

- `PQKeySet::publish(account, key_form)`, `delete(account, key_id)`,
  `publish_key(account, key)` (`pq`: a key or key form, as a key pair's
  `verifying_key()`), `is_publishing()`, `publication_fee_drops(base)`;
  the same on `PublicKeySet`.
- `validate()` is `PQKeySet::preflight`'s rules that need neither the
  ledger nor a signature (`PQKeySet.cpp:64-111` at Q, `:63-107` at AUF,
  `PublicKeySet.cpp:65-115` at U8): exactly one of the key form and the key
  id; the proof only when publishing; a key form of the type the active
  profile publishes (`F0 02` ‖ 1312 bytes under the develop numbers, `F0 01`
  ‖ 46,591 on AlphaNet and U8; either under definitions with no
  key-publishing transaction); a proof of that algorithm's length (2420 or
  135 bytes). A `PublicKeySet` under the develop or AlphaNet numbers, or a
  `PQKeySet` under U8's, is refused by name ("the active definitions … have
  no PublicKeySet transaction"), since it could not be encoded. The rule
  that the key signs the transaction itself when there is no proof needs the
  signature, so it stays in `pq_key_set::check_pq_key_set`, which checks a
  signed one.
- `publication_fee_drops`: ⌊base × bytes / 10⌋ under the develop numbers
  and U8, one drop per byte on AlphaNet (`Profile::publication_fee_drops`).
- `SignedManifest`: `from_bytes` (strict: a field a manifest does not have is
  refused), `to_bytes`, `verify`, `is_revocation`.
- `SetManifest::envelope(manifest, sequence, network_id, base_fee)`: the one
  canonical envelope (`canonicalSetManifest`, `SetManifest.cpp:65-97` at Q):
  `Account` the master key's name's account, `Sequence`, `NetworkID` only
  above 1024, the canonical `Fee` base × (100 + 10 × bytes) at the voted
  base fee, empty `SigningPubKey` and `TxnSignature`. The sequence is the
  master account's in the open ledger (0 without one) under the develop
  numbers and U8, and always 0 on AlphaNet (`SetManifest.cpp:64-81` at AUF).
  `canonical_fee_drops(base)`. `validate()` is the canonical shape as far as
  it needs no ledger (`SetManifest::preflight`, `SetManifest.cpp:191-238` at
  Q): no field beyond the envelope's, empty signature fields, the master's
  account, and `Sequence` 0 on AlphaNet.
- `Tx::from_value` of any of these is typed now (it was `Tx::Other`), so
  `pq_key_set::publish_key`'s JSON reads back as `Tx::PQKeySet` or
  `Tx::PublicKeySet` by the active profile.

### Ledger entries

| Model | Develop (Q) | AlphaNet (AUF) | `xrplf/uov` (U8) |
|---|---|---|---|
| `PQPublicKey` | 0x0092, `'k'`; type 2, 1312 bytes | 0x0214, `'8'`; type 1, 46,591 bytes | (named `PublishedKey`) |
| `PublishedKey` | — | — | 0x0092, `'k'`; `PublicKeyType`, `PublicKeyData` |
| `Manifest` | 0x004D, `'M'`; the keys; `OwnerNode` | 0x021A, `'&'`; key forms in `PublicKey` / `SigningPubKey`; `Version`; no `OwnerNode` | 0x004D; `F2` references there, the forms in `MasterKeyForm` / `SigningKeyForm`; `OwnerNode` |

(`ledger_entries.macro:643-678` at Q, `633-668` at AUF, `643-680` at U8.)
`PQPublicKey` and `PublishedKey` give `key_bytes`, `key_form`, and with
`pq` `key_id` and `to_entry` (the `PqPublicKeyEntry` the signature checks
take, which checks the key against each reference before trusting it).
`Manifest` gives `manifest_bytes` (the signed manifest rebuilt from any
layout, `manifest::manifest_from_entry`) and `is_revocation`; its
`OwnerNode`, `Version`, `MasterKeyForm` and `SigningKeyForm` are optional,
which is what lets one struct read all three layouts. The two real
`Manifest` entries the end-to-end runs read confirm the difference: the
develop copy has `OwnerNode`, AlphaNet's has none.

### Results

`codec::definitions::PqResult`: `NoPublishedKey`, `InsufficientReserve`,
`ManifestFeeMismatch`, `PastManifestSequence`, `RevokedManifest`,
`ManifestKeyInUse`, with `name(profile)`, `code(profile)` (read from that
profile's bundled definitions), `from_name`, `from_code` and `message`:

| | develop | AlphaNet | U8 |
|---|---|---|---|
| `NoPublishedKey` | `terNO_PQ_KEY` −80 | `terNO_PQ_KEY` −1 | `terNO_PUBLISHED_KEY` −80 |
| `InsufficientReserve` | `terINSUF_RESERVE` −81 | — | −81 |
| `ManifestFeeMismatch` | `telMANIFEST_FEE_MISMATCH` −382 | −301 | −382 |
| `PastManifestSequence` | `tefPAST_MANIFEST_SEQ` −171 | −103 | −171 |
| `RevokedManifest` | `tefREVOKED_MANIFEST` −170 | −104 | −170 |
| `ManifestKeyInUse` | `tefMANIFEST_KEY_IN_USE` −169 | −105 | −169 |

Both servers' own `server_definitions` gave exactly these codes (section
2).

## 2. The client helpers against a real `xrpld`

`crates/xrpl-sdk/tests/pq_xrpld.rs` runs the client and SDK helpers against
a standalone `xrpld` when `XRPL_PQ_XRPLD` names its admin URL, and skips
cleanly otherwise (so the test matrix runs it in skip mode everywhere). Its
design:

- The server's `server_definitions` decide what runs (the client's
  `codec_definitions`, the helper under test): the ML-DSA-44 checks under
  the develop numbers; the UOV, Falcon-512 and ML-DSA-44 checks under
  AlphaNet's. Every signing and encoding call runs inside those
  definitions' scope. A check whose amendment the ledger lacks says so and
  passes.
- One ledger and one genesis account, so the tests take turns (a lock);
  a background task closes a ledger every 700 ms (`ledger_accept`), so
  `submit_and_wait` waits on real validated ledgers.
- A transport wraps the HTTP client and keeps every `submit` and
  `submit_multisigned` with `xrpld`'s answer; the test notes each
  submission's step, intent, signer and expected outcome first, and at the
  end reads every outcome back with `tx` over every ledger of the run. With
  `XRPL_PQ_RECORD` that record and every `ledger_entry` answer (as `xrpld`
  sent it) go to a JSON file, which the lab's transaction log reads.

### The runs

On the build machine, under the build lock for the whole time each `xrpld`
ran, each `xrpld` standalone (`-a --start`), bound to 127.0.0.1 only (its
sockets, recorded before and after: the one 127.0.0.1:15905 listener), and
stopped by its PID after the tests (none left running):

| Run | `xrpld` | Config | Amendments enabled | Tests |
|---|---|---|---|---|
| Q | `0.0.0-dev+683bd97` | the referee's `xrpld-features.cfg` | `Quantum`, `WitnessSeparation`, `OnChainManifests` (and the default-yes `fixBatchV1_2`, `fixCleanup3_1_3`, `fixRemoveNFTokenAutoTrustLine`) | 8 of 8 passed (the sponsor test skipped: no `Sponsor`) |
| AUF | `0.0.0-dev+8b755ae` | the referee's `xrpld-alphanet.cfg` (network 24100) | `Quantum`, `QuantumUOV`, `QuantumFalcon`, `OnChainManifests`, `BatchV1_1` (and the three default-yes) | 8 of 8 passed (sponsor and WitnessSeparation skipped) |
| Q + sponsor | `0.0.0-dev+683bd97` | `xrpld-features.cfg` plus `Sponsor` and `fixCleanup3_4_0` | as Q, and those two | 1 of 1 (the sponsor test) |

The first attempt (the same three servers) passed 6 of 8 on each numbering
and the sponsor test: two expectations of the test were wrong, not the
SDK (section "Failures and lessons"). Its 52 submissions are in the lab's
log too.

### Results per helper

| Helper | Develop numbers (Q) | AlphaNet's numbers (AUF) |
|---|---|---|
| `codec_definitions` / `from_server_definitions` | hash `E5323B1E…1A71` recomputed and matched; a cut answer refused; profile `Quantum`; `PQKeySet` 96, `SetManifest` 97; the 7 post-quantum fields and 6 results equal the bundled develop numbering | hash `9A4F67BD…6C17`; profile `AlphaNet`; 242 / 253; the fields (246, 254, 247, 247, 245, 239, 240) and the 5 results AlphaNet has equal the bundled AlphaNet numbering |
| `autofill` of a typed `PQKeySet` | `Fee` 1324 (10 + ⌊10 × 1314 / 10⌋); 1323 refused `telINSUF_FEE_P`; 1324 applied and charged exactly | `Fee` 46,603 (10 + 46,593); 46,602 refused `telINSUF_FEE_P`; 46,603 applied and charged exactly |
| `submit_and_wait`, both proofs | proof (a) by `F1` and proof (b) (a secp256k1 account, 2420-byte `PQKeySignature`) `tesSUCCESS`; the answer reads back as `Tx::PQKeySet` | the same with a 135-byte UOV proof |
| `ledger_entry` (`PQPublicKey`) | found by `for_key_id` (the entry ID), `for_entry_id`, `index`; the address and `F1` forms refused (`malformedRequest`) | found by `for_key_id` (the key id), `for_address`, `for_reference`, `index`; the 64-hex ID refused (`malformedRequest`) |
| …each answer | a typed `PQPublicKey`: index = `keylet::pq_public_key`, `key_id`, `Owner`, `to_entry` verifies for the key id | the same in AlphaNet's key space `'8'` |
| `sign_and_submit` / `submit_and_wait` per algorithm | ML-DSA-44 whole key (1312-byte `SigningPubKey`), ML-DSA-44 by `F1` (21 bytes, after `PQKeySet` via `sign_and_submit` with `AccountReference`) | ML-DSA-44 whole key, UOV by `F1`, Falcon-512 (897 bytes); each blob verified by `verify_transaction_with_keys` |
| Multi-signing | `SignerListSet` quorum 4: secp256k1, Ed25519, ML-DSA-44, ML-DSA-44 by `F1`; `autofill_for_multisigning` `Fee` 50; `collect_signers` refuses the reference, `collect_signers_with_keys` takes it; applied through `submit_and_wait` and through `submit_multisigned` | quorum 5: secp256k1, Ed25519, ML-DSA-44, UOV by `F1`, Falcon-512; `Fee` 60; the same two paths |
| `SetManifest`: `autofill` of the typed model | equals `SetManifest::envelope` (the master account's `Sequence`); applied by `submit_and_wait` with no `LastLedgerSequence` | equals the envelope (`Sequence` 0); applied the same way (a 93,474-byte UOV + UOV manifest, 9,348,400 drops) |
| …`submit {manifest}` | `xrpld`'s envelope is `SetManifest::envelope`'s, byte for byte; applied | the same |
| …refusals | one drop under the canonical fee: `invalidTransaction` ("Fee is not the canonical SetManifest fee for this server's open ledger"); an older sequence: `tefPAST_MANIFEST_SEQ` (−171) | the same; `tefPAST_MANIFEST_SEQ` (−103) |
| `manifest_entry` | both copies found by the master's and the signing key's hex, by each entry ID, by the master's base58 node token (1799 characters), by `index`; each a typed `Manifest`, `manifest_bytes` = the manifest, verified, each copy's `ManifestID` the other | both copies by the keys' `F2` references (hex), by each entry ID, by `index`; the master's 46,593-byte key form is refused (`malformedRequest`): the entries are at the reference |
| WitnessSeparation | an ML-DSA-44 payment stored in 1,391 bytes (3,814 submitted); `verified_ledger` proves it (`signatures_omitted`); `verify_ledger_response` of the **API version 1** binary answer (`meta` as hex) gives the same ledger; version 1's JSON marks it `"signatures_omitted": true`, which `ledger::signatures_omitted` reads and `verify_transaction` refuses saying the signatures were omitted | (WitnessSeparation is not on AlphaNet's code) |
| Sponsor, multi-signed (Q + sponsor) | an `AccountSet` with `Sponsor`, `SponsorFlags` 1, its `SponsorSignature` multi-signed by a secp256k1 and an ML-DSA-44 member (`sign_for_sponsor`, `add_sponsor_signers`; `SigningRules::Current` read from the ledger): applied, the sponsor charged exactly 3 base fees | — |

Every submission, 58 in the final runs (27 + 27 + 4) and 52 in the first,
is in the lab's transaction log, with its screenshot.

### `xrplf/uov`

There is no `xrpld` of U8 on the build machine, so `PublicKeySet`,
`PublishedKey`, U8's `Manifest` layout and the `published_key` request form
are checked offline only (unit and doc tests, the derived `uov_develop`
numbering), as before.

## 3. Helpers that were missing

- **Multi-signed sponsor signatures** (`transaction::sponsor`):
  `sponsor_multisigning_data` (`"SPM\0"` ‖ the signed fields ‖ the member's
  account ID; `"SMT\0"` before `fixCleanup3_4_0`; `signingPrefix`,
  `Sign.cpp:54-73`), `sign_for_sponsor` and `sign_for_sponsor_async` (any
  key type, a reference included), `add_sponsor_signers` (account-ID order,
  each once, 1 to 32, `{"Signers": […]}` with no key or signature of its
  own, as `STTx::checkSign` reads a multi-signed object, `STTx.cpp:280-298`);
  the SDK's `Wallet::sign_as_sponsor` and `Wallet::sign_for_sponsor`.
  Applied by a real `xrpld` (section 2).
- **`verify_ledger_response` and API version 1**: version 1's binary
  `ledger` answer names each transaction's metadata `meta` (hex), version 2
  `meta_blob` (`LedgerToJson.cpp:147-156` at Q); both are read now, and a
  ledger asked for without `binary` gets an error saying so. Checked
  offline (the mainnet fixture turned into its version 1 form) and against
  Q's own version 1 answer.
- **The `SetManifest` envelope builder**: `SetManifest::envelope` (section
  1), byte for byte `xrpld`'s on both numberings.
- And what the end-to-end work found missing in the helpers themselves:
  - `autofill` of a `SetManifest` added a `LastLedgerSequence` and an
    open-ledger fee, which `xrpld` refuses; it now fills the canonical form
    (`fill_set_manifest`).
  - `submit_and_wait` refused a `SetManifest` (no `LastLedgerSequence`);
    it now waits `LAST_LEDGER_OFFSET` ledgers and then answers
    `OutcomeUnknown` (a canonical envelope can always be relayed again, so
    it never "expires").
  - `hash_signed_tx` refused a `SetManifest` as unsigned; it hashes it as a
    pseudo-transaction (`SetManifest::checkSign`, `SetManifest.cpp:240-246`).
  - `collect_signers` failed on a signer by account reference with a key
    length error; it now refuses it naming `collect_signers_with_keys`,
    which checks it with the key a `PqKeyLookup` gives.
  - `manifest::manifest_key_name` named a UOV key form by its `F2`
    reference only with the `pq` feature (it used `pq_key`), so a build
    without it computed a UOV master's `SetManifest` account wrongly; the
    name is a hash of the form's bytes and needs no UOV code, so it is the
    same in every build now (found by the real AlphaNet fixture, below).
  - `PqPublicKeyRequest` could only write the active profile's one form;
    `for_entry_id`, `for_address` and `for_reference` write each form a
    branch takes, and `ManifestEntryRequest` gains `for_entry_id` and
    `for_node_public_key`.

## 4. Cleanup

- **Formatting**: `cargo fmt --all -- --check` refused six files of the base
  (`ledger.rs` and five tests). One commit formats them and nothing else
  (`b3fa26e`; each file compared with whitespace and commas removed). Every
  later commit is formatted.
- **Lints and docs in every feature combination**: clippy with
  `-D warnings` and `--all-targets` over default, `pq`, `falcon`,
  `pq,falcon`, `--all-features`, the two algorithm crates, and `no_std`
  with and without `pq`; rustdoc with `-D warnings` over default, `pq`,
  `falcon`, `--all-features` and `no_std` with and without `pq`. The base
  was clean except rustdoc without `std`: 65 links from always-built docs
  to `std`-only items failed `cargo doc --no-default-features --features pq`.
  Those links are right in every published build (docs.rs builds with
  `std`), so `lib.rs` allows `rustdoc::broken_intra_doc_links` only when
  `std` is off, with a comment saying why.
- **Packaging, in publish order** (now in `CONTRIBUTING.md`):

  | Order | Crate | Depends on |
  |---|---|---|
  | 1 | `halcyon-xrpl-uov`, `halcyon-xrpl-falcon` (either first) | nothing in the workspace |
  | 2 | `halcyon-xrpl-core` | both, optionally (`pq`, `falcon`) |
  | 3 | `halcyon-xrpl-client` | core |
  | 4 | `halcyon-xrpl-sdk` | core, client |
  | 5 | `halcyon-xrpl-cli` | sdk |

  `cargo package -p <crate> --locked --list` for each, `cargo package -p
  halcyon-xrpl-uov` and `-p halcyon-xrpl-falcon` (each built from its
  package: the Falcon C code compiles from the packaged vendor files), and
  `cargo package --workspace --locked` (Cargo 1.96: all six, built from
  their packages in that order against a local registry of the packages
  just made) all pass. Nothing was published.

## 5. The test matrix

On the build machine, the committed tree (the final run, `804e560` and
`827c645` as committed; every count
passed, none failed or ignored; doc tests included; the live Testnet tests
are off without `--cfg xrpl_live_tests`, and `pq_xrpld.rs` runs in skip mode
without `XRPL_PQ_XRPLD`):

| Suite | `pq/algorithms` before (`ba25e66`) | now |
|---|---|---|
| `cargo test --workspace` (default features) | 1535 | **1580** (+45) |
| `cargo test -p halcyon-xrpl-{core,client,sdk} --features pq` | 1622 (1125 + 437 + 60) | **1681** (+59) |
| `cargo test -p halcyon-xrpl-{core,client,sdk} --features falcon` | 1676 (1179 + 437 + 60) | **1735** (+59) |
| `cargo test -p halcyon-xrpl-core --features pq,falcon` | 1179 | **1220** (+41) |
| `cargo test --workspace --all-features` | 1770 | **1829** (+59) |
| `pq_xrpld.rs` against `xrpld` 683bd97 / 8b755ae / 683bd97 + `Sponsor` | — | **8 / 8 / 1** |

Where the new tests are: `tests/post_quantum_models.rs` (8 without `pq`,
10 with it: the real `xrpld` fixture, the witness-separation run's
transactions through the typed models, every profile's `validate` rules,
the canonical `SetManifest`, every `PqResult` against every bundled
numbering, API version 1 ledger answers, the typed entries, a multi-signed
sponsor signature with a member by reference, AlphaNet's `PQKeySet` read
back typed), two client tests (`autofill` of a `SetManifest` under each
profile and at the fee cap; `submit_and_wait` of one, with no last
ledger), the typed checks added to `tests/uov.rs`'s manifest layouts, and
the doc examples of every new item (core, client, SDK).

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | clean |
| clippy `-D warnings --all-targets`: default, `pq`, `falcon`, core `pq,falcon`, `--all-features`, the two algorithm crates, `no_std` with and without `pq` | clean |
| rustdoc `-D warnings`: default, `pq`, `falcon` (with the algorithm crates), `--all-features`, `no_std` with and without `pq` | clean |
| `no_std`: `cargo check -p halcyon-xrpl-core --no-default-features [--features pq]`, `cargo build … --features pq`, `cargo check -p halcyon-xrpl-uov` | build |
| `cargo package` | each crate's file list; `halcyon-xrpl-uov` and `halcyon-xrpl-falcon` built from their packages; `--workspace --locked`, all six in publish order | pass |


## Commands

On the build machine, through the lab's wrapper with this tree's own
source and target folders, under `flock` on the shared lock and the guard;
one script ran every phase in one lock slot (`F` = the `falcon` features of
core, client and SDK, `Q` = their `pq` features):

```text
cargo fmt --all && cargo fmt --all -- --check
cargo clippy --workspace --all-targets [--all-features] -- -D warnings
cargo clippy -p halcyon-xrpl-{core,client,sdk} --features $Q|$F --all-targets -- -D warnings
cargo clippy -p halcyon-xrpl-core --features pq,falcon --all-targets -- -D warnings
cargo clippy -p halcyon-xrpl-uov -p halcyon-xrpl-falcon --all-targets -- -D warnings
cargo clippy -p halcyon-xrpl-core --no-default-features [--features pq] -- -D warnings
cargo test -p halcyon-xrpl-sdk --features falcon --test pq_xrpld --no-run
xrpld --conf <the referee config, paths in the run folder> -a --start       # then:
XRPL_PQ_XRPLD=http://127.0.0.1:15905 XRPL_PQ_RECORD=<record> \
    cargo test -p halcyon-xrpl-sdk --features falcon --test pq_xrpld -- --test-threads=1 --nocapture
cargo test --workspace [--all-features] --no-fail-fast
cargo test -p halcyon-xrpl-{core,client,sdk} --features $Q|$F --no-fail-fast
cargo test -p halcyon-xrpl-core --features pq,falcon --no-fail-fast
cargo check|build -p halcyon-xrpl-core --no-default-features [--features pq]
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps <each feature set above>
cargo package -p <crate> --locked --allow-dirty [--list]
cargo package --workspace --locked --allow-dirty
```

## Failures and lessons

- **The first run's two failures were the test's, and both taught
  something.** (1) A `SetManifest` one drop under the canonical fee is not
  `telMANIFEST_FEE_MISMATCH` at `submit`: `xrpld` refuses it at ingress,
  `invalidTransaction` "fails local checks: Fee is not the canonical
  SetManifest fee for this server's open ledger"
  (`checkManifestIngressFee`, `OnChainManifests.cpp:129-179` at Q,
  `:48-95` at AUF); the `tel` is preclaim's answer to an envelope that
  passed another server's ingress. The lab's referee had seen the same
  answer (U6, F7); `PqResult::ManifestFeeMismatch` and `SetManifest`'s docs
  now say it. (2) API version 2's `submit_multisigned` answer puts `hash`
  beside `tx_json`, not in it (the SDK's `SubmitResult::hash`). Read an
  answer's ID where the version puts it.
- **A refused transaction is still known to `tx`.** After
  `telINSUF_FEE_P`, `tx` found the blob in `xrpld`'s cache with
  `validated: false` and no ledger index; the first run's record called
  that "in a ledger not validated". The test now records it as in no
  ledger, with `xrpld`'s answer in the note, and the lab's reader reads the
  first run's rows the same way.
- **A test that stops still records what it sent.** The first run's two
  failing tests had already submitted; their records came from the
  transport's log at the panic, without outcomes (the next run's `xrpld`
  wiped that ledger). Every one of them is in the transaction log, marked
  so.
- **A fixture from a real server caught a feature-dependent answer.** The
  verification run before the last failed one test with default features
  only: AlphaNet's real `SetManifest` (a UOV master) did not pass its own
  `validate()` without `pq`, because `manifest_key_name` named a UOV key
  form by its reference only with `pq`. Every `pq` run had passed. Run a
  test of protocol data in the feature set that does not need the
  cryptography, too.
- **Clippy found two things the compiler did not**: a closure type complex
  enough to need an alias (`collect`'s key lookup) and two needless
  borrows in the test. A failed target stops clippy's run for that
  feature set, so every set was run again.
- **Two things a desk check caught before any build**: `let-else` on a
  field and then using that field in the `else` (rewritten as `match`), and
  `Box<dyn SigningKey>` in a vector of tuples, which needs an explicit
  coercion (a `boxed` helper). And a `.as_ref()` on `&Box<dyn SigningKey>`
  that inference could not resolve for a generic parameter (`&**key`).
- **The lock is shared.** This work waited about an hour behind another
  agent's `xrpld` build (`--parallel 1`); one script ran every phase in one
  slot afterwards (17 minutes for the whole matrix and three `xrpld` runs),
  and a queued run was cancelled (by its own PID) rather than left to check
  a tree that had changed since it was copied.

## Left undone

- **`xrplf/uov` against a server**: no U8 `xrpld` exists on the build
  machine (section 2).
- **`telMANIFEST_FEE_MISMATCH` itself** was not produced: it needs an
  envelope that passed one server's ingress reaching an open ledger with
  other fee settings (two servers with different fee votes).
- **Typed `TransactionResult`**: results stay strings in the SDK's answers;
  `PqResult` maps the post-quantum ones by meaning.
- **`verify_transaction` of a `SetManifest`** still says it is not signed;
  the authority is the manifest's signatures, which
  `SignedManifest::verify` checks.
- **Pushing** (blocked on purpose), and with it CI, crates.io publishing
  (not done), and the SemVer check against the last release.
