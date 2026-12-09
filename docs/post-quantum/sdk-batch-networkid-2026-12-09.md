# A `Batch`'s inner `NetworkID`, weak Ed25519 keys, and a `LoanSet`'s `CounterpartySignature`, against `xrpld` (2026-12-09)

The 0.9.0 merge (`sdk-090-merge-2026-12-09.md`) left three questions open.
This file is the log of closing them: what `xrpld` requires, with the lines
that say so; what changed in the SDK; the runs against standalone `xrpld`s,
expected and got; and the test matrix before and after.

1. **Inner transactions and `NetworkID`.** `autofill` of a `Batch` put the
   network's `NetworkID` on the outer transaction only. The end-to-end test
   had set it on the inner ones by hand for AlphaNet (network 24100).
2. **Weak Ed25519 keys.** `rippled` 3.5.0 refuses a transaction signed
   with a weak Ed25519 key under `fixCleanup3_5_0`. 0.9.0 checked that rule
   offline only.
3. **A `LoanSet`'s `CounterpartySignature` in the old form.** It was not
   tested live, because a `LoanSet` needs a vault and a loan broker first.

Line numbers are XRPLF's files at `xrplf/quantum` @`ab285170bf` (Q) and
`xrplf/alphanet-uov-falcon` @`8b755aec22` (AUF). "The build machine" is
the separate machine every build, test and `xrpld` ran on. Each ran under
the shared build lock and a guard that stops a run below a RAM or disk
floor; nothing was built or run on the development machine. The branch is
local; nothing was pushed.

## 1. What `xrpld` requires of an inner transaction's `NetworkID`

The same as of any transaction, because `xrpld` checks each inner
transaction as a transaction of its own:

- `Batch::preflight` runs the whole `preflight` on each inner transaction,
  with `TapBatch` (Q `Batch.cpp:454-463`, AUF `:400-409`). Any result but
  `tesSUCCESS` refuses the batch with `temINVALID_INNER_BATCH` (Q `:463`,
  AUF `:409`), and logs the inner result at debug level
  (`inner txn preflight failed: …`).
- That `preflight` is `Transactor::invokePreflight`, which starts with
  `preflight1` (Q `Transactor.h:727`). `preflight1` starts with
  `preflight0` (Q `Transactor.cpp:306`, AUF `:256`).
- `preflight0` applies the network rule to every transaction that is not a
  pseudo-transaction, and an inner transaction is not one (Q and AUF
  `Transactor.cpp:77-99`). On a network whose ID is 1024 or less, a
  `NetworkID` is `telNETWORK_ID_MAKES_TX_NON_CANONICAL` (`:82-88`). Above
  1024, none is `telREQUIRES_NETWORK_ID` (`:93-94`) and another network's is
  `telWRONG_NETWORK` (`:96-97`). Nothing exempts `TapBatch` or
  `tfInnerBatchTxn`.

So on AlphaNet each inner transaction must carry 24100, exactly as the outer
one must, and on mainnet, Testnet and Devnet neither may carry one. This is
not post-quantum: 0.9.0's `autofill` has the same gap on any network above
1024.

**The fix** (`xrpl-client`, `fill_batch`, which both `autofill` and
`autofill_batch` use): after the outer transaction is filled, each inner
transaction without a `NetworkID` (missing or `null`) gets the outer one's
when that is above 1024, and none otherwise. An inner transaction's own
`NetworkID` is kept: `autofill` fills what is missing and corrects nothing.
`autofill_batch` reads the outer `NetworkID` it is given and asks the
server nothing more. The `autofill`, `autofill_batch` and core `batch`
docs say so.

## 2. Weak Ed25519 keys

`preflightCheckSigningKeys` (Q `Transactor.cpp:126-177`, from `preflight1`)
refuses a `SigningPubKey` that `isWeakEd25519Key` calls weak, with
`temBAD_SIGNATURE` once `fixCleanup3_5_0` is enabled (`:149-153`), and the
same for each `Signers` entry (`:168-172`). `isWeakEd25519Key`
(`PublicKey.cpp:96-125`) matches the ten small-order encodings of
`kEd25519SmallOrderPoints` and any `y` that is not reduced. Without the
amendment, nothing else looks at the key. `xrpld`'s Ed25519 check is
ed25519-donna's `ed25519_sign_open` (`Ed25519Algorithm.cpp:46-56`), which
tests R = S·B − h·A and nothing about A's order. For A = the identity point,
R = the base point's encoding and S = 1 verify for every message, with no
secret key. So, without the amendment, anyone can spend from an account
whose master key is such a key, or sign as a signer-list member that has
one.

What 0.9.0 implemented (`5b4f855`): `ed25519::is_weak_public_key`
(`isWeakEd25519Key`, checked against 3.5.0's ten vectors); `ed25519::verify`,
and so `verify_transaction`, refuses a weak key; and a key derived from a
seed or a secret key is never weak. It did not refuse to **sign**. A
`SigningKey` of one's own (a remote signer, a hardware key) that reported a
weak key was signed for by the synchronous functions: `sign_with` checks
the key's shape, not its signature. Only the asynchronous paths verify what
they get back.

**The fix** (`xrpl-core`, `signing_key::checked_public_key`, which every
signing path goes through): a 33-byte `ED…` key that `is_weak_public_key`
calls weak is refused, `SigningKeyFailed` ("its public key is a weak Ed25519
key …"). That covers `sign_transaction`, `sign_for_multisigning`, the
`Batch`, sponsor and counterparty signatures, payment-channel claims and
manifests, sync and async. This is not post-quantum either: 0.9.0 has the
same gap.

## 3. `CounterpartySignature`

`LoanSet::preflight` checks a `CounterpartySignature` with
`preflightCheckSigningKeys` as an inner signature object (Q
`LoanSet.cpp:102-106`). Under `fixCleanup3_5_0` that refuses a present but
empty `SigningPubKey` beside its `Signers` (`Transactor.cpp:135-140`),
`temBAD_SIGNATURE`. `loan::add_counterparty_signers` writes no
`SigningPubKey` there (0.9.0), so nothing in the SDK changes; the run below
proves it live. A loan needs `SingleAssetVault`, `MPTokensV1` and
`LendingProtocol` (`checkLendingProtocolDependencies`,
`LendingHelpers.cpp:225-237`). Without `LendingProtocolV1_1` a broker may
lend from an open-ended vault, so the setup is four transactions and no
waiting.

## Commits

| Commit | What |
|---|---|
| `bd12bc5` | `fill_batch` gives inner transactions the outer `NetworkID` above 1024; `checked_public_key` refuses a weak Ed25519 key; unit tests for both; `pq_xrpld.rs`: the multi-signed `BatchSigner` test takes the inner `NetworkID` from `autofill` (asserted), and three new tests (below); `TESTING.md` |
| (this one) | this file and the CHANGELOG |

## The tests added

- `client::tests::autofill_gives_a_batch_s_inner_transactions_the_network_id`:
  networks 1025 and 21338 fill the outer and the missing or `null` inner
  `NetworkID`s, and 1024, 1 and 0 add none; an inner transaction's own
  `NetworkID` (a wrong one) is kept. With the outer `NetworkID` already set
  (24100, `"24100"`, 1024), `autofill` and `autofill_batch` follow it and
  ask the server nothing.
- `crypto::signing_key::tests::a_weak_ed25519_key_is_refused_everywhere`:
  for the identity point and its unreduced encoding `EDEE FF…FF 7F`,
  `sign_transaction`, `sign_transaction_async`, `sign_for_multisigning`
  (sync and async), `sign_batch`, `sign_batch_for`, `sign_as_sponsor`,
  `sign_as_counterparty`, `sign_payment_channel_claim` and
  `revoke_master_key` each refuse it (`SigningKeyFailed`, "weak Ed25519");
  `verify_transaction` refuses a transaction signed with it by hand.
- `pq_xrpld.rs` (end to end, skipped without `XRPL_PQ_XRPLD`):
  `a_batch_s_inner_transactions_carry_the_network_id`,
  `a_weak_ed25519_signing_key_is_refused` and
  `a_loan_s_multisigned_counterparty_signature_is_applied` (described in
  `docs/TESTING.md`).

## Against real `xrpld`s

Five runs, each a standalone `xrpld` (`-a --start`) on 127.0.0.1:15905
only (its sockets recorded before and after), under the build lock, with its
log at debug level (so each refusal's reason is `xrpld`'s own line), stopped
by its PID after the tests. The expected results were written before the
runs (the lab's `referee/sdk-batch-networkid-2026-12-09.md`, sha256
`3fd310e3…`, 06:25 UTC):

| Run | `xrpld` | Network | Amendments | Tests | Submissions |
|---|---|---|---|---|---|
| `net1025` | `0.0.0-dev+ab28517` | 1025 | the merge's `fix350` set (`fixCleanup3_5_0` on) | the inner-`NetworkID` and multi-signed `BatchSigner` tests, 2 of 2 | 24, every one as expected |
| `net1024` | the same | 1024 | the same | the inner-`NetworkID` test, 1 of 1 | 4, every one as expected |
| `alphanet` | `0.0.0-dev+8b755ae` | 24100 | AlphaNet's | the two `Batch` tests, 2 of 2 | 26, every one as expected |
| `lending` | `ab28517` | 0 | `fix350` plus `MPTokensV1`, `SingleAssetVault`, `LendingProtocol` | inner `NetworkID`, weak keys, `LoanSet`: 3 of 3 | 20, every one as expected |
| `lending-off` (control) | `ab28517` | 0 | the same without `fixCleanup3_5_0` | weak keys, `LoanSet`: 2 of 2 | 15, every one as expected |

| Row | Expected | Got |
|---|---|---|
| a `Batch` as `autofill` fills it, network 1025 / 24100 | inner `NetworkID` 1025 / 24100 (asserted), `tesSUCCESS` | `tesSUCCESS`, `tesSUCCESS`; both inner payments applied (the next batch's sequences moved on) |
| … network 1024 / 0 | no `NetworkID` anywhere (asserted), `tesSUCCESS` | `tesSUCCESS`, `tesSUCCESS` |
| the inner `NetworkID` taken out (1025, 24100) | `temINVALID_INNER_BATCH` | `temINVALID_INNER_BATCH`, in no ledger; `xrpld`: "inner txn preflight failed: Transactions submitted to this node/network must include a correct NetworkID field." |
| the inner `NetworkID` N + 1 (1025, 24100) | `temINVALID_INNER_BATCH` | the same; "… Transaction specifies a Network ID that differs from that of the local node." |
| the inner `NetworkID` the network's own (1024, 0) | `temINVALID_INNER_BATCH` | the same; "… Transactions submitted to this node/network must NOT include a NetworkID field." |
| the multi-signed `BatchSigner` test, inner `NetworkID` from `autofill` | as at 05:46 | as at 05:46: every key type `tesSUCCESS`; the old form `temBAD_SIGNATURE` on 1025, applied on 24100 |
| payment from the identity-key account, from the `EDEE…7F` account, multi-signed by an identity-key member (signature R = B, S = 1, by hand: the SDK refuses to sign) | `temBAD_SIGNATURE` with `fixCleanup3_5_0`, `tesSUCCESS` without | `temBAD_SIGNATURE` × 3 ("weak Ed25519 signing key", twice; "weak Ed25519 multi-sig signing key"); `tesSUCCESS` × 3 in the control |
| vault, deposit, broker; `LoanSet` with the `CounterpartySignature` multi-signed (secp256k1 + ML-DSA-44), the SDK's form | `tesSUCCESS`, `Fee` 30 | `tesSUCCESS`, `Fee` 30, with and without the amendment |
| the same with `SigningPubKey: ""` beside the `Signers` | `temBAD_SIGNATURE` with the amendment, `tesSUCCESS` without | `temBAD_SIGNATURE` ("empty SigningPubKey in inner signature"); `tesSUCCESS` in the control |
| the same `LoanSet` in the SDK's form, after the refusal | `tesSUCCESS` | `tesSUCCESS` |

Every submission (89) is in the lab's transaction log with its screenshot
(`referee/sdk-e2e-*-2026-12-09-01*.json`).

## The test matrix

On the build machine, Cargo 1.96.0, every build, test, lint and package
command with `--locked`; every count passed (none failed or ignored; doc
tests included; `pq_xrpld.rs` in skip mode). The before column is the
branch as it was (`0162898`), run again today as a whole for this
comparison.

| Suite | before (`0162898`) | now (`bd12bc5`) |
|---|---|---|
| `cargo test --workspace` (default features) | 1607 | **1609** |
| `cargo test -p halcyon-xrpl-{core,client,sdk} --features pq` | 1709 | **1714** |
| `cargo test -p halcyon-xrpl-{core,client,sdk} --features falcon` | 1763 | **1768** |
| `cargo test -p halcyon-xrpl-core --features pq,falcon` | 1244 | **1245** |
| `cargo test --workspace --all-features` | 1857 | **1862** |
| `cargo test -p halcyon-xrpl-uov -p halcyon-xrpl-falcon` | 68 | **68** |

Test by test (each suite's names compared, doc tests without their line
numbers): every test that passed before passes now, and the new ones are
the two unit tests (in every suite that builds them) and the three
end-to-end tests (where `pq` is on).

| Check | before | now |
|---|---|---|
| `cargo fmt --all -- --check` | clean | clean |
| clippy `-D warnings --all-targets`: default, `pq`, `falcon`, core `pq,falcon`, `--all-features`, the two algorithm crates, `no_std` with and without `pq` | clean | clean |
| rustdoc `-D warnings`: default, `pq`, `falcon` (with the algorithm crates), `--all-features`, `no_std` with and without `pq` | clean | clean |
| `no_std`: `cargo check` / `build -p halcyon-xrpl-core --no-default-features [--features pq]`, `cargo check -p halcyon-xrpl-uov` | build | build |
| `cargo package -p <crate> --locked --list` for all six, `-p halcyon-xrpl-uov`, `-p halcyon-xrpl-falcon`, `--workspace --locked` | pass | pass |

## Commands

As the 0.9.0 merge's (its section "Commands"), in one lock slot for the
five runs and the matrix, under the guard; each run:

```text
xrpld --conf <xrpld-fix350-net1025.cfg | -net1024 | xrpld-alphanet.cfg | -lending | -lending-off, paths in the run folder> -a --start
curl -d '{"method":"log_level","params":[{"severity":"debug"}]}' http://127.0.0.1:15905
XRPL_PQ_XRPLD=http://127.0.0.1:15905 XRPL_PQ_RECORD=<record> \
    cargo test -p halcyon-xrpl-sdk --features falcon --test pq_xrpld --locked -- --test-threads=1 --nocapture <filters>
```

## Failures and lessons

- **A name in `json!` is not always a variable.** The first unit test named
  a variable `null`, which `json!` reads as the JSON literal, so the batch
  had a bare `null` where a `{"RawTransaction": …}` belonged. Renamed.
- **`.as_str()` on a `&str` is an unstable method**, not a no-op:
  `Wallet::classic_address` returns `&str`, and the test called `.as_str()`
  on it. The compiler said so on the build machine; the test now owns a
  `String`.
- **Clippy's `indexing_slicing`** is denied in the core test module (only
  `unwrap` and `expect` are allowed there); the new test allows it, as the
  end-to-end tests do.
- **A file name of the 05:46 run was reused.** The lab's sockets file of an
  earlier AlphaNet run was overwritten by this one's (the same name pattern),
  caught by `git status` before the commit and restored; this run's files are
  named after their records now.
- **AlphaNet's code retried each refused batch** at each of the next seven
  open ledgers, logging the same refusal each time; `ab285170bf` logged
  each once. Neither applied any of them.

## Left undone

- **Both fixes belong in 0.9.x too** (`main` / `sdk-next`): neither is
  post-quantum. They were made on this branch only, as asked; carrying them
  over is a separate change.
- **`xrplf/uov`** (no `xrpld` of it on the build machine) and the public
  networks were not used: nothing was submitted to AlphaNet or any public
  network.
- **Pushing** (blocked on purpose), and with it CI and publishing.
