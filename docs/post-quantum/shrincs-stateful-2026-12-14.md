# SHRINCS stateful signatures: one leaf each, never twice (2026-12-14)

On 13 December the SDK learned SHRINCS (`KeyType::Shrincs`, the
`shrincs` feature) and signed on the **stateless** path only: 5,777 bytes
per signature, deterministic, no state to keep
([`shrincs-2026-12-13.md`](shrincs-2026-12-13.md)). This note covers what
`pq/shrincs` adds on 14 December: the **stateful** path, the short
signatures SHRINCS is built for (548 bytes for an account key's first, at
most 1,031), each made with a one-time leaf that must never sign again.

It covers how a signature is made, what the SDK enforces and what no code
can, the counter in a file and how it survives crashes, recovery from an
account's history, the referee commands for the live drill, the tests (a
signing process killed at random moments, over and over), and what is
left. *Update, the same night:* the branch is pushed (a test branch, not
merged), and the live drill ran on XRPLF's AlphaNet: 50 of 50 submissions
as expected, every leaf used once as AlphaNet's own history shows
([the lab's report](https://github.com/ilubxrp589/xrpl-pq-lab/blob/main/referee/alphanet-drill-shrincs-stateful-2026-12-14.md)).

Refs (as in the 13 December note):

| | Repository @ commit | What |
|---|---|---|
| **SH** | XRPLF/rippled `xrplf/alphanet-shrincs` @`c9e7eeeb5e` | SHRINCS in `xrpld` (`crates/shrincs`, `Shrincs.cpp` tests) |
| **RS** | AppliedPQC/shrincs-rs @`4bef57d3b98d6b7520a6de905f49062dc30741e8` | the implementation `xrpld` pins, vendored here as `halcyon-xrpl-shrincs` |
| **JS** | XRPLF/xrpl.js `xrplf/shrincs` @`050fff61c5` | xrpl.js's SHRINCS `Wallet` |

"The build machine" is the separate machine every build and test ran on;
nothing was built or run on the development machine.

## Commits

On top of `0628caa` (the 13 December docs):

| Commit | What |
|---|---|
| `f861373` | feat(core): SHRINCS stateful signing: `StatefulSigner` over a `LeafCounter` |
| `f7aadb8` | feat(core): `shrincs-leaf-file`: `LeafFile`, a SHRINCS leaf counter in a file |
| `95780bd` | feat(pq_referee): `--leaves`, `shrincs-leaves-init`/`-show`, `shrincs-scan` |
| `c29f754` | test(core): the crash test numbers its keys past 255 |
| (this one) | docs: this note and the CHANGELOG |

## Why a leaf must never sign twice

A SHRINCS key signs two ways under one public key: statelessly (SLH-DSA
with SHRINCS's parameters, any number of signatures, 5,777 bytes each)
and statefully (a Merkle tree of one-time WOTS+C keys, the leaves). A
one-time key that signs two different messages gives away enough of its
secret hash chains for anyone holding both signatures to sign other
messages under that leaf: forgeries `xrpld` accepts. So a stateful
signer must know, for certain, which leaves are used, and must lose a leaf
rather than ever risk using one again.

`xrpld` never signs statefully (`shrincsSign` passes no state; SH
`crates/shrincs/src/lib.rs:53-64`), and verifies both paths. AlphaNet's
own master and publisher keys sign statefully with XRPLF's tools, which is
why the SDK has verified stateful signatures since 13 December.

## The leaves of an XRPL key

`xrpld` gives each key role a tree shape (`shrincs::Role`):

| Role | Structure | Stateful leaves |
|---|---|---|
| Account | `00 1F` (unbalanced, depth 31) | 32 |
| Validator master | `00 1F` | 32 |
| Validator signing (and a validator token's key) | `00 00` (depth 0) | none: stateless only |

The counter `c` picks a leaf with RS's `fxmss::leaf_select`: in the
unbalanced tree, `c` < 31 is the leaf of index 1 at height 254 − `c`, and
`c` = 31 the leaf of index 0 at height 224. The deeper the leaf, the
longer its authentication path; a signature is
1 + 16 + ⌈depth/8⌉ + 514 + 16 · depth bytes, depth = `c` + 1 (31 for
`c` = 31):

| Counter | Leaf (index, height) | Signature |
|---|---|---|
| 0 | (1, 254) | 548 bytes |
| 1 | (1, 253) | 564 |
| 3 | (1, 251) | 596 |
| 5 | (1, 249) | 628 |
| 7 | (1, 247) | 660 |
| 8 | (1, 246) | 677 |
| 15 | (1, 239) | 789 |
| 16 | (1, 238) | 806 |
| 30 | (1, 224) | 1,031 |
| 31 | (0, 224) | 1,031 |
| 32 and up | none | stateless: 5,777 bytes |

After 32 stateful signatures the key keeps signing, statelessly, for
ever.

What is signed does not change: SHA-512Half of the signing data (a
32-byte digest, such as a manifest's, signs as itself), empty context, no
added randomness. RS makes R from the leaf's address and the message, so
one leaf over one message gives the same bytes every time.

## The API

All in `xrpl_core::crypto::shrincs`.

### `LeafCounter` (the `shrincs` feature, `no_std`)

```rust
pub trait LeafCounter {
    fn public_key(&self) -> &[u8];
    fn reserve(&self, budget: u64) -> Result<Option<u64>, CoreError>;
    fn next(&self) -> Result<u64, CoreError>;
}
```

The one thing stateful signing rests on. Its contract, in its
documentation:

- `reserve` never returns a value it returned before for this key, not
  after a crash, a power cut or a restart, and not to another thread or
  process. The new count is on durable storage **before** `reserve`
  returns. A value reserved and never used is a leaf lost (safe); a value
  used twice is a forgery waiting (not).
- `reserve` returns `Ok(None)` once `budget` values are reserved; the
  signer then signs statelessly.
- It is the only counter for the key: not a copy, not a restored backup,
  not a second counter for the same seed elsewhere.
- When unsure, it fails: an error stops the signature.

`&T` is a `LeafCounter` when `T` is, so one counter can serve several
signers in turn. `LeafFile` (below) is one implementation; a database row
or a hardware monotonic counter could be others.

### `StatefulSigner<C: LeafCounter>` (the `shrincs` feature, `no_std`)

A `SigningKey`, so it signs wherever a `Keypair` does:
`sign_transaction`, `sign_for_multisigning`, `batch::sign_batch_as`,
`sign_payment_channel_claim`, `manifest::sign_manifest`, their `async`
forms, and everything built on them.

```rust
let signer = StatefulSigner::new(keypair, counter)?;
let signed = sign_transaction(&tx, &signer)?;   // 548 bytes at counter 0
signer.remaining()?;                             // 31
```

`new` refuses: a key pair that is not SHRINCS; a counter for another
public key; a tree with no stateful leaf (a validator signing key, depth
0); a tree of more than 2^16 leaves (no XRPL key has one). Each signature
goes, in this order:

1. **Reserve.** `counter.reserve(budget)`; `None` → the stateless
   signature, 5,777 bytes, as a `Keypair` makes it.
2. **Check the value.** A value at or past the key's leaves is refused.
   A value this signer was already handed is refused (one bit per leaf,
   set atomically: a broken counter that repeats itself is caught within
   one signer, across threads).
3. **Sign** with the leaf the value names (`xrpl_shrincs::sign(message,
   [], sk, Some(c), None)`).
4. **Check the signature** before releasing it: its path must be the
   stateful one at exactly that leaf (`signature_path`), and it must
   verify under the public key (`verify_raw`, as `xrpld` checks). If not,
   it is an error and the bytes are dropped; the leaf stays used.

Its `Debug` shows the public key and the budget, never the secret key.
`sign_message(data)` and `sign_digest(&[u8; 32])` sign outside a
transaction. It is `Send`/`Sync` when its counter is; threads share it
by reference or `Arc`.

A plain `Keypair` is unchanged: it signs statelessly, byte for byte as
on 13 December. Nothing signs statefully unless a `StatefulSigner` and a
counter are built for it.

### `stateful_counter(structure, signature) -> Option<u64>` (`no_std`)

The inverse of `leaf_select`: the counter a stateful signature used, read
from its leaf's height and index (index 1 → 254 − height, index 0 → the
tree's depth), then confirmed by mapping it forward again. `None` for a
stateless signature or a leaf not of that tree. It reads bytes and
verifies nothing: run it over signatures a ledger has already accepted.

### `LeafFile` (the `shrincs-leaf-file` feature; Unix and Windows)

A `LeafCounter` in a file. The feature turns on `shrincs` and `std` and
adds one dependency, `fs4` 1.1 (file locks: `flock` on Unix,
`LockFileEx` on Windows), because `std`'s `File::lock` needs Rust 1.89
and the SDK's MSRV is 1.88. The client and SDK crates pass the feature
through.

The file is four lines of text:

```text
xrpl-shrincs-leaves v1
public_key F7…(98 hex digits)
next 3
sha256 …(SHA-256 of the three lines above, lower-case hex)
```

| Function | Does |
|---|---|
| `LeafFile::create(path, public_key)` | starts a count at 0; refused if the file exists ("starting its count again would reuse leaves") |
| `LeafFile::create_at(path, public_key, next)` | starts a count at `next`: for a key whose earlier counters are known used (see Recovery) |
| `LeafFile::open(path, public_key)` | opens an existing count; refused if it is missing, damaged, for another key, or held |
| `LeafFile::inspect(path)` | reads a count without opening it for signing: `LeafFileState { public_key, next }` |

**Nothing starts a count implicitly.** A missing file is an error that
says so; only `create`/`create_at` make one, and they never overwrite.

**Reading** takes at most 1 KiB and requires the bytes to be exactly the
file this version writes for that key and count: one changed byte, a
missing line, an extra byte or a wrong checksum is refused.

**Reserving** (under a mutex) goes:

1. Read the file again; it must say what this signer last wrote. If it
   says anything else (a backup put back, another tool, a hand edit), the
   signer stops.
2. `next` ≥ budget → `Ok(None)`, and nothing is written.
3. Write `next + 1` to `<file>.tmp` (mode 0600 on Unix), flush it to
   disk (`sync_all`), rename it over the file, flush the rename (Unix:
   `fsync` of the directory; Windows: the file reopened and flushed),
   and read the file back.
4. Only then return the old `next`.

Any failure in 1 or 3 **poisons** the `LeafFile`: every later `reserve`
fails with the first reason, until the file is opened again (which reads
the disk afresh). The count on disk is never guessed or rolled back.

**One signer at a time.** `create` and `open` take an exclusive,
non-blocking lock on `<file>.lock` (created 0600 if missing, never
deleted) and hold it until the `LeafFile` is dropped or the process ends.
The lock is on the side file because the count file is replaced by
rename at every reservation. A second `open` of the same count is refused
("another signer holds it"), whether from another process or from the
same one (a `flock` belongs to the open file, not the process). Rust
opens files close-on-exec, so a child process does not inherit the lock.

### What the SDK enforces, and what no code can

Enforced: one leaf per reservation, durable before signing; a value
outside the key's leaves or repeated within a signer refused; a missing,
damaged, foreign, held or rewritten-underneath count refused; a failed
write stops the signer; every stateful signature checked at its leaf and
verified before release; validator signing keys never stateful.

Not checkable, and the operator's to keep: **one counter per key, ever.**
A copy of the count file, a backup restored over a newer count, the same
seed signing statefully on a second machine, or with a second tool, all
reuse leaves and none of them can be seen from inside one counter. In
particular, xrpl.js's SHRINCS `Wallet` (JS) signs a key's first
transaction at counter 0 and keeps the mark in memory only: a seed that
has signed with xrpl.js has used leaf 0 at least, and possibly more
leaves in other runs. Scan before starting a count for such a key.

## Recovery: start a count from the ledger

After a lost or doubtful count file, or for a seed that signed elsewhere,
read the counters the ledger shows used and start past the highest:

1. Fetch the account's history (`account_tx`, all pages, binary or JSON).
2. `pq_referee shrincs-scan <public key> <that JSON>` reports every
   signature of the key (as the account, as a multi-signer, as a `Batch`
   signer, on a payment channel claim), the counter of each stateful one,
   `duplicates` (must be empty), and `next_safe`, one past the highest.
3. `LeafFile::create_at(path, key, next_safe)` (or `pq_referee
   shrincs-leaves-init <seed> <file> <next_safe>`).

Signatures that never reached a validated ledger (a transaction signed
but not submitted, or not yet validated) are not in the history: a
margin past `next_safe` covers them. A validator master key's manifest
signatures are not in any account's history; check its published
manifests by hand.

## Referee commands (`pq_referee`)

Built for the live drill:

```sh
cargo build --release -p halcyon-xrpl-core --example pq_referee \
  --features falcon,mldsa65,slhdsa,shrincs,shrincs-leaf-file
```

**`--leaves <file>`** (anywhere after the command, with
`shrincs-leaf-file`) on `shrincs-sign`, `shrincs-msign`,
`shrincs-multisign`, `shrincs-batch` and `shrincs-claim`: the key the file
counts for signs statefully, every other key of the command as before.
The answer is the command's usual JSON plus:

```json
"leaves": {
  "file": "…", "public_key": "F7…", "address": "r…",
  "used": [{"counter": 0, "signature_len": 548, "path": "stateful"}],
  "next": 1, "budget": 32, "remaining": 31
}
```

`used` has one entry per signature the file's key made in the command
(a multi-signature or `Batch` may hold more than one). A command none of
whose signatures is by the file's key is an error. The file is held for
the command's run, so a second command on the same file at the same time
is refused.

**`--crash-after-reserve`** (with `--leaves`): the process ends with exit
status 9, a line on stderr and nothing on stdout as soon as a counter
value is on disk and before anything is signed. The crash a drill makes:
that leaf is lost, and the next command takes the one after it.

| Command | Answer |
|---|---|
| `shrincs-leaves-init <seed> <file> [<next>]` | starts the count of the seed's account key at 0 (or `next`); refused if the file exists. `file`, `public_key`, `address`, `next`, `budget`, `remaining` |
| `shrincs-leaves-show <file>` | reads a count without signing. `file`, `public_key`, `address`, `next`, `remaining_if_account_key`, `held_by_a_signer` |
| `shrincs-scan <public key hex> <transactions> [<structure hex>]` | `<transactions>` is JSON text, `@path` or a path: one `account_tx` answer, a list of them, or a list of transactions (`tx_blob`, `tx_json` or `tx`); structure defaults to `001F`. Transactions are counted once by hash; a blob's hash is SHA-512Half of `TXN\0` and its own bytes (binary `account_tx` gives none), and a blob carrying AlphaNet's `NetworkID` is read in AlphaNet's numbering unless `--profile` chose one. `public_key`, `structure`, `transactions_read`, `signatures` (each `hash`, `transaction_type`, `ledger_index`, `where`, `path`, `counter`, `signature_len`), `stateful`, `stateless`, `counters_used`, `duplicates` (each `counter`, `hashes`), `highest`, `next_safe` |

`shrincs-scan` reads no network, like every referee command: the drill
driver fetches `account_tx` and hands it over. `where` is `TxnSignature`,
`Signers[i]`, `BatchSigners[i]`, `BatchSigners[i].Signers[j]` or
`Signature` (a claim, matched by its `PublicKey`).

## Tests

All on the build machine, Rust 1.94.0 (MSRV checks on 1.88.0).

`crates/xrpl-core/tests/shrincs_stateful.rs` (`shrincs`), counters in
memory:

- **every_leaf_once_then_the_stateless_fallback**: one account key signs
  33 times. Signatures 0 to 31 are stateful, each at the leaf the table
  above names, each the size the formula gives, each verifying
  (`shrincs::verify`, `verify_signing_data`) and failing over other data,
  each leaf distinct, `stateful_counter` reading each counter back; the
  33rd and 34th are stateless, 5,777 bytes, the key pair's own signature;
  the count ends at 32.
- **xrplds_stateful_vector_signed_again**: `xrpld`'s stateful vector (SH
  `Shrincs.cpp:450-478`: the account key of the seed
  `snMwVWs2hZzfDUF3p2tHZ3EgmyhFs`, counter 0, SHA-512Half of
  `"SHRINCS stateful"`). The signer's first signature equals `xrpld`'s 548
  bytes **byte for byte**, both as signing data and as a digest.
- **every_signing_path_takes_the_next_leaf**: through the SDK's own
  functions, a payment (counter 0, 548 bytes); the same payment again
  (counter 1: another leaf, other bytes, both valid); a multi-signature
  (2); a `Batch` signer (3); a payment channel claim (4); a validator
  manifest signed by a stateful master key (counter 0 of its own count:
  6,439 bytes instead of 11,668). Each verifies with the SDK's existing
  verifiers.
- **the_signer_refuses**: a secp256k1 key; a counter for another key; a
  validator signing key; a counter that returns a value past the leaves,
  the same value twice, or an error (nothing signed in each case); and
  `Debug` shows nothing secret.
- **threads_share_one_signer**: 8 threads × 5 signatures through one
  signer: 32 distinct counters, then 8 stateless signatures.
- **stateful_counter_reads_the_leaf_back**: all 32 counters of `00 1F`
  inverted; stateless, foreign-tree and short inputs give `None`.

`crates/xrpl-core/tests/shrincs_leaf_file.rs` (`shrincs-leaf-file`, Unix
and Windows; the kill tests Unix only):

- **the_count_survives_a_reopen**: the four-line format, mode 0600, only
  the file and its `.lock` left in the directory.
- **a_count_is_never_started_on_its_own**: `open` of a missing file fails
  and creates nothing; `create` over an existing count fails and leaves
  it as it was; a key that is not SHRINCS gets no file.
- **any_changed_byte_is_refused**: every byte of a valid file XORed with
  `0x01`, `0x20` and `0x80` in turn, the file cut short, lengthened,
  emptied and over 1 KiB: each is refused.
- **a_file_for_another_key_is_refused**.
- **one_signer_at_a_time_in_one_process** and
  **one_signer_at_a_time_across_processes** (a child process holds it).
- **a_spent_tree_writes_nothing**: at 32, `reserve` gives `None` and the
  file's bytes and modification time stay.
- **a_count_changed_underneath_stops_the_signer**: an older count put
  back under an open signer (a restored backup) stops it.
- **a_failed_write_stops_the_signer**: the directory made read-only
  mid-run; the signer stops, stays stopped once the directory is
  writable again, and the count on disk is untouched; opening it again
  carries on from it.
- **a_signer_on_a_leaf_file_uses_every_leaf_once**: 32 stateful then
  stateless, through a file.
- **killed_signers_never_use_a_leaf_twice**, the crash test: a child
  process opens a count and signs until its tree is spent, printing each
  counter as it is used; the parent kills it with SIGKILL at a random
  moment aimed at the signing loop (calibrated by timing whole runs), then
  starts the next child on the same file, until the key is spent, then a
  fresh key. Each round checks that the child's counters lie inside the
  range the file moved through while it lived and were never seen before.
  The default is 150 rounds; `SHRINCS_CRASH_ROUNDS` sets more. A run
  of **1,000 rounds** on 14 December: 518 keys, 16,214 stateful
  signatures, 347 leaves lost to a kill, 483 processes killed before
  their key was spent, **0 leaves used twice**. A process took 34 ms to
  start signing and 368 ms to sign through a whole tree. (The first
  1,000-round attempt stopped at its 257th key: the test numbered keys
  with a byte, which wrapped, and `LeafFile::create` refused to start
  a count over key 1's existing file, as it must. Fixed in `c29f754`.)

`pq_referee`'s own tests add **shrincs_leaf_file_commands**: init and
show; `--leaves` on sign (548 then 564), multisign, claim and batch, each
taking the next counter; a held file refused by sign and reported by
show; the refusals (a command that never signs with the file's key, a
missing file, a crash flag without a file, the flag on another key
type); and `shrincs-scan` over two pages in binary mode plus one JSON
claim, with a repeated transaction counted once and a leaf seen in two
transactions reported as a duplicate.

### Counts

Test counts, the same runs before (`5d2c46b`, unchanged by `0628caa`)
and after (this branch's head, Rust 1.94.0 on the build machine):

| Run | Before | After | |
|---|---|---|---|
| workspace, default features | 1,641 | 1,641 | unchanged |
| core, default | 1,034 | 1,034 | unchanged |
| core, `pq` | 1,198 | 1,198 | unchanged |
| core, `pq,falcon` | 1,252 | 1,252 | unchanged |
| core, `pq,falcon,mldsa65,slhdsa` (release) | 1,332 | 1,332 | unchanged |
| core, `--no-default-features` | 221 | 221 | unchanged |
| core, `shrincs` (release) | 1,252 | 1,260 | +6 `shrincs_stateful`, +2 doc tests |
| core, all five algorithms (release) | 1,386 | 1,394 | the same 8 |
| core, `shrincs-leaf-file` (release) | — | 1,272 (+2 ignored) | +11 `shrincs_leaf_file`, +1 doc test |
| core, all five + `shrincs-leaf-file` (release) | — | 1,406 (+2 ignored) | |
| core, the two new files (debug) | — | 17 (+2 ignored) | |
| `halcyon-xrpl-client`, `shrincs` / `shrincs-leaf-file` (release) | 448 | 448 / 448 | |
| `halcyon-xrpl-sdk`, all (release), without / with `shrincs-leaf-file` | 75 | 75 / 75 | |
| `halcyon-xrpl-shrincs` (release) | 24 | 24 | |
| `pq_referee` tests, without / with `shrincs-leaf-file` | — | 8 / 9 | +1 `shrincs_leaf_file_commands` |

The two ignored tests are the crash test's and the lock test's child
processes, run only by their parents. Also clean: `clippy -D warnings`
(workspace, all targets, all features; core under `shrincs`,
`falcon,shrincs`, `mldsa65,slhdsa`, `pq`, `shrincs-leaf-file`, all five
with `shrincs-leaf-file`, `--no-default-features`, and `no_std` with
`shrincs`); `rustdoc -D warnings` (workspace all features, core
`shrincs`, core `--no-default-features`); `rustfmt --check`; MSRV 1.88.0
(`check -D warnings`: workspace all features, core
`--no-default-features`, core `no_std` + `shrincs`); `cargo package
--workspace`.

The release `pq_referee` with
`falcon,mldsa65,slhdsa,shrincs,shrincs-leaf-file`: SHA-256
`13f1554c6a328ef092f1abd10195d77ad53f8fc01f064d360649fb9d709b2c90`.

## Decided differently from the first plan

- **`shrincs-scan` reads JSON, not an RPC URL.** The referee has never
  touched a network (its first lines say so), and a scan that fetches by
  itself would be the one exception. The drill driver fetches
  `account_tx` (all pages) and passes it on.
- **Referee arguments are positional** (`shrincs-leaves-init <seed>
  <file> [<next>]`), as every other referee command's are.
- **The signer keeps its own record of values handed out** (one bit per
  leaf) on top of the counter's contract, so a counter that breaks its
  promise within one process is caught rather than trusted.
- **The count file is re-read before every reservation**, so a file put
  back underneath an open signer is caught at the next signature, not at
  the next open.
- **The lock dependency is limited to Unix and Windows targets**
  (`cfg(any(unix, windows))`); `wasm32` and `no_std` builds never see it,
  and `LeafFile` does not exist there.

## Left undone

- ~~**The live drill** on AlphaNet~~: done the same night, 50 of 50 as
  expected, with a crash and a scan of AlphaNet's history
  ([report](https://github.com/ilubxrp589/xrpl-pq-lab/blob/main/referee/alphanet-drill-shrincs-stateful-2026-12-14.md)). Its offline run found that `shrincs-scan` could
  not hash an AlphaNet blob given without its ID; fixed in `9a93202`
  before anything was submitted.
- **Windows** is written for (the lock, the rename, the flush) but was
  not built or tested: the build machine has no Windows target.
- **An independent review** of the counter and its crash handling. The
  crash test shows no reuse over its rounds; it cannot show there is
  none.
- **Power loss** was not simulated: a killed process exercises the
  write order, not the disk's own honesty about `fsync`. A disk or
  filesystem that acknowledges a flush it has not made can still lose
  the newest count.
