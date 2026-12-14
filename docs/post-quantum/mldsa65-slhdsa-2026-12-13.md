# ML-DSA-65 (`KeyType::MlDsa65`) and SLH-DSA-SHA2-128s (`KeyType::Sphincs`): AlphaNet's new account keys (2026-12-13)

What the `pq/mldsa65-slhdsa` branch adds so that the SDK signs and verifies
with the two key types XRPLF turned on on AlphaNet on 2026-12-13, byte for
byte as `xrpld` does: the design, every byte rule with the `xrpld` line that
sets it, the test vectors, the referee commands for the live drill, the test
counts, where this differs from the byte spec, and what is left. The branch
starts from `pq/algorithms` at `1152258`; nothing was pushed.

Refs (the pins of the byte spec this work follows, re-checked unchanged on
2026-12-13 before coding):

| | Repository @ commit | What |
|---|---|---|
| **AN** | XRPLF/rippled `alphanet` @`a867de5e66d72f8fd404f32614f850d9ff4a14fc` | the compose AlphaNet runs (its tree equals the live build `3.5.0-alphanet.3+5f17c29`) |
| **ML** | XRPLF/rippled `xrplf/alphanet-ml-dsa-65` @`2aa8752177d36f445c941a389b04417be1a0616d` | ML-DSA-65 (pq-crystals reference, mode 3) |
| **SLH** | XRPLF/rippled `xrplf/alphanet-slh-dsa` @`e81ab6cee5e134dcffb4fddc20184ea75110fc1e` | SLH-DSA-SHA2-128s (slhdsa-c from liboqs 0.16.0) |
| **DIL** | XRPLF/dilithium @`3032292cfd4d94e0df9bd49a0098669ca9166aa1` (pq-crystals/dilithium `444cdcc84e` and a Makefile change) | the ML-DSA C code ML builds |
| **JS** | XRPLF/xrpl.js `xrplf/sphincs` @`422442b0019b3fd9bc8bc72659152a2029bb8827` | the SLH-DSA fixtures (no xrpl.js branch has ML-DSA-65) |
| **ACVP** | usnistgov/ACVP-Server tag `v1.1.0.41` = `b121fee031dc65d32c96f4109a42a10dacbe2076` | the NIST vectors rippled's tests cite |

Line numbers are AN's unless marked. "The spec" is our byte-level research
note for these two schemes (sections A–K; cited as §). "The build machine"
is the separate machine every build and test ran on; nothing was built or
run on the development machine.

## What XRPLF built, in one paragraph

`xrpld` on AlphaNet gains two key types behind two amendments, both enabled
in ledger 1,083,649: **`ml-dsa-65`** (`KeyType::MLDSA65 = 8`,
`QuantumMLDSA65`), FIPS 204 ML-DSA-65 from the pq-crystals reference code,
an *account* key only; and **`sphincs`** (`KeyType::Sphincs = 6`,
`QuantumSphincs`), FIPS 205 SLH-DSA-SHA2-128s from slhdsa-c, which may also
be a validator's master or signing key. Both sign the raw message (pure, empty
context), both are hedged (fresh randomness per signature), both derive keys
from an ordinary family seed, and neither adds a transaction type, field,
ledger entry or result code (spec §G). XRPLF published two payments signed
with them (spec §I); both are this branch's verify goldens.

## Commits

| Commit | What |
|---|---|
| `8b81a6b` | feat(core): ML-DSA-65 and SLH-DSA-SHA2-128s keys (`mldsa65`, `slhdsa`) |
| `100490e` | test(core): ML-DSA-65 and SLH-DSA goldens, fixtures and NIST vectors |
| `50f9819` | feat(pq_referee): `mldsa65-*` and `slhdsa-*` drill commands |
| (this one) | docs: this note and the CHANGELOG |

## Design

### ML-DSA-65: the crate we already had

`ml-dsa =0.1.2`, which signs ML-DSA-44 for `KeyType::Dilithium`, defines
`MlDsa65` unconditionally (spec §J1). `crypto::mldsa65` is a copy of
`crypto::dilithium` with the ML-DSA-65 sizes, sharing its private helpers
(`Rnd`, the injected-`rnd` random source; `shake256`), which became
`pub(super)` for that and nothing else. No new crate; `fips204` (test-only)
gains its `ml-dsa-65` feature for the cross-check.

### SLH-DSA: RustCrypto `slh-dsa` 0.2.0, a new optional dependency

The spec (§J2.1) weighed RustCrypto's `slh-dsa` 0.2.0 against vendoring
slhdsa-c. We took the crate: safe Rust (the core crate stays
`forbid(unsafe_code)`), no C compiler, and every one of its dependencies was
already in `Cargo.lock`, so the lockfile gains exactly one package
(`slh-dsa 0.2.0`, checksum `0dd7976c…13a8`) and one dependency line. It is
pinned `=0.2.0` because the key generation calls
`SigningKey::slh_keygen_internal`, which is `#[doc(hidden)]` (spec §K.4), with
`default-features = false` and `zeroize` (so a dropped `SigningKey` wipes
SK.seed and SK.prf). The decisive check of the choice is that its signatures
equal `xrpld`'s and NIST's byte for byte (below), which they do. Its README
says it "has never been independently audited".

### Features

| Feature | Turns on | Gives |
|---|---|---|
| `mldsa65` | `pq` | `KeyType::MlDsa65`, `crypto::mldsa65` |
| `slhdsa` | `pq`, `dep:slh-dsa` | `KeyType::Sphincs`, `crypto::slhdsa` |

Both are off by default, also in `halcyon-xrpl-client` and
`halcyon-xrpl-sdk` (which forward them). Without them nothing changes: the
default, `pq` and `pq,falcon` builds compile the same code and pass the same
tests as before (counts below). With them, `KeyType` has more variants (a
`match` without a wildcard arm in a dependent crate stops building, as for
`Uov` and `Falcon`).

### Where a key is told apart

Every surface that reads a bare key now knows both shapes, in this order
(none overlaps): 1312 bytes (ML-DSA-44); the UOV key form; 897 bytes `09…`
(Falcon); **33 bytes `F5…` (SLH-DSA)**; **1952 bytes (ML-DSA-65)**; `ED…`;
otherwise secp256k1. The places: `verify_signing_data`, `checked_public_key`
(signing), `check_token_key` (tokens), `pq_key::signing_key_account_id`,
`Keypair::from_seed` / `from_private_key` / `sign_message`, the manifest
checks, and the `wasm` exports. Before this branch a 33-byte `F5` key fell
through to secp256k1 and gave an error, not `false` (spec §J2.4).

## The byte rules

| Rule | ML-DSA-65 | SLH-DSA-SHA2-128s | `xrpld` / spec |
|---|---|---|---|
| Key type | `"ml-dsa-65"` | `"sphincs"` | `KeyType.h:15-17, 36-41, 63-68`; §B1 |
| Amendment | `QuantumMLDSA65` = `87F1A498…C24E` | `QuantumSphincs` = `6204441C…8223` | enabled in ledger 1,083,649 (§I) |
| Public key | 1952 bytes, raw, no prefix | 33 bytes: `F5` ‖ PK.seed ‖ PK.root | `PublicKey.h:150-165`; `Protocol.h:717-719` |
| Told by | length 1952 alone | length 33 **and** first byte `F5` | `PublicKey.cpp:293-294, 314-315` |
| Secret key | 4032 bytes, FIPS 204 expanded (ρ, K, tr, s1, s2, t0) | 64 bytes: SK.seed ‖ SK.prf ‖ PK.seed ‖ PK.root | `SecretKey.h:38-41` |
| Signature | exactly 3309 bytes, checked first | exactly 7856 bytes, checked first | `sign.c:308`@DIL; `sphincs_keys.cpp:73-89` |
| Mode | pure ML-DSA, empty context (M′ = `00 00` ‖ M) | pure SLH-DSA, empty context | `mldsa65_keys.c:84-98`; `sphincs_keys.cpp:56-89` |
| Hedging | 32-byte `rnd` per signature | 16-byte `addrnd` per signature | §D; `sphincs_keys.cpp:57-71` |
| Seed text | family seed `s…` (`0x21`), the type travels beside it | the same | `Seed.h:134`; §C1 |
| Seed → key | ξ = SHA-512Half(seed16); `KeyGen_internal(ξ)` | SHAKE256(`"XRPL SLH-DSA-SHA2-128s key"` ‖ seed16)[..48] = SK.seed ‖ SK.prf ‖ PK.seed; `slh_keygen_internal` | `SecretKey.cpp:901-905, 948-959, 984-1003` |
| Secret → public | `t1` recomputed, `tr` compared | key regenerated, PK.root compared | `mldsa65_keys.c:100-121`; `sphincs_keys.cpp:91-119` |
| Signed input | the raw data: `STX\0`, `SMT\0`, `BCH\0`, `CLM\0` (and `MAN\0` for SLH-DSA); a digest signs as its 32 bytes | the same | `SecretKey.cpp:580-584, 730-733`; `PublicKey.cpp:434-440, 613-619` |
| Account ID | RIPEMD-160(SHA-256(all 1952 bytes)) | RIPEMD-160(SHA-256(all 33 bytes, `F5` included)) | `AccountID.cpp:149-160`; §B2 |
| Tokens | `AccountPublic` only: 2673 characters, `p…` | all four: public 52 (`n…`, `a…`), secret 94 | `tokens.cpp:306-338`; `SecretKey.cpp:1230-1235`; §C2 |
| Manifests | refused as master or signing key | allowed (with `QuantumSphincs`); two SLH-DSA keys ≈ 15.8 KB, within the 15,928-byte bound for a listed manifest | `Manifest.cpp:83-85`; `Sphincs.cpp:659-673` |
| VL prefixes | key `C7 DF`; signature `CD 2C` | key `21`; signature `DE EF` | codec |

## The API

- `KeyType::MlDsa65` / `KeyType::Sphincs`; `Display`, `FromStr` and serde
  as `"ml-dsa-65"` / `"sphincs"`.
- `crypto::mldsa65`: `PUBLIC_KEY_LEN` (1952), `SECRET_KEY_LEN` (4032),
  `SIGNATURE_LEN` (3309), `QUANTUM_MLDSA65`, `is_public_key`,
  `derive_keypair`, `public_key`, `sign` and `sign_digest` (both `std`),
  `verify`, `verify_digest`.
- `crypto::slhdsa`: `PUBLIC_KEY_HEADER` (`0xF5`), `PUBLIC_KEY_LEN` (33),
  `SECRET_KEY_LEN` (64), `SIGNATURE_LEN` (7856), `SEED_DOMAIN`,
  `QUANTUM_SPHINCS`, `is_public_key`, `derive_keypair`, `public_key`, `sign`
  and `sign_digest` (both `std`: no random source for the hedging without
  it), `verify`, `verify_digest`.
- Each has a hidden `test_vectors` module (outside the SemVer promise): the
  signing code with the random bytes given (`sign_with_rnd`,
  `sign_with_addrnd`), and what NIST's vectors need (key generation from ξ or
  from the three FIPS 205 seeds, signing and verifying with a context).
- Everything else goes through the existing API: `Seed::from_base58_with_type`,
  `Keypair`, `sign_transaction`, `sign_for_multisigning`,
  `batch::sign_batch(_as)`, `sign_payment_channel_claim`,
  `verify_transaction`, `encode_key_token`, `manifest::sign_manifest`, and the
  SDK's `Wallet`.
- `verify` returns `Err(InvalidKeyLength)` for a key of the wrong length (and,
  for SLH-DSA, `Err(ValidationError)` for 33 bytes not starting `F5`), and
  `Ok(false)` for a signature of any length but the exact one.

## Test vectors and what they check

| Test | Where | Checks |
|---|---|---|
| XRPLF's AlphaNet payments | `tests/mldsa65_slhdsa_alphanet.rs` | `C3D7A6A8…` (ML-DSA-65, ledger 1,083,720) and `A5040E8A…` (SLH-DSA, ledger 1,083,711): the saved JSON re-encodes under AlphaNet's numbering to a blob of the saved length (5,342 / 7,980 bytes) that hashes to the saved ID; the **real signature verifies** over the re-encoded signing data (through `verify_signing_data`, the scheme's `verify` and `verify_transaction`); one flipped bit at the start, middle or end, and a signature one byte short, are refused; the key's account ID is `Account`; the ML-DSA-65 key's `AccountPublic` token is the spec's `pYFqBXwyWNGH…vcUDnx` (2,673 characters) and it has no `NodePublic` token; the SLH-DSA key's token is `aKWVmMfe5K79…pTn9GW`; the two `EnableAmendment` IDs are the amendments' |
| xrpl.js and `xrpld` (SLH-DSA) | `tests/slhdsa_xrpljs.rs` | the fixture seed (`sp6JdwovBCsiwnMhXuvZGZtPUoGVj`, 00..0F) gives the fixture key `F52E3163…B80C`, its SHA-512Half (`kSeededPublicKeyHash`), the address `rttzSwqc7szsNFgPoRFk1qgwMajehKCXV`, the tokens `aKWCjoj…UNT3` / `nHTEjgD…zJRp`, and the 48-byte keygen input `F37DE1C0…FC10E`; xrpl.js's private key is `F5` ‖ the SDK's 64 bytes; **`xrpld`'s cross-implementation signature** (message 00..1F, `addrnd` 0x5A × 16) is made byte for byte by the SDK's own signing code (SHA-512Half `A00B2D3A…544A`, `kSeededSignatureHash`); slhdsa-c's signature over the payment's signing data verifies, and not over other data; the payment JSON encodes to that signing data; both signed blobs (xrpl.js's and `xrpld`'s) verify and re-encode to themselves, and `xrpld`'s hashes to `EA94D628…FD1E`; a flipped bit is refused; the SDK's own blob for the payment is laid out exactly as `xrpld`'s (equal but for the 7,856 signature bytes) |
| NIST ACVP | `tests/mldsa65_slhdsa_acvp.rs` | **ML-DSA-65 keyGen** (25, tgId 2, incl. rippled's tcId 26): SDK keys from ξ, the secret key read back, and `fips204` agree; **ML-DSA-65 sigVer** (15, tgId 3 external/pure, incl. rippled's tcId 35): every verdict, the empty-context one through the SDK's `verify` and `verify_signing_data`, and each valid case's secret key read back; **SLH-DSA keyGen** (10, incl. rippled's tcId 1); **SLH-DSA sigGen** (14: tgId 19 deterministic and tgId 55 hedged, external/pure, with contexts), every signature **byte for byte** through the SDK's signing code, the hedged empty-context one through `sign_with_addrnd` (the path every XRPL signature takes), and rippled's tcId 157 by its pinned SHA-512Half `D7327EAB…A8E4`; **SLH-DSA sigVer** (14, tgId 19, incl. rippled's tcId 266 pass and 253 "modified signature - R"): every verdict, the empty-context ones through the SDK's `verify`. All five groups were cut unchanged from NIST's files at `v1.1.0.41`, each answer checked equal to `expectedResults.json`, and rippled's own constants checked equal to NIST's (keyGen, sigGen tcId 157, sigVer 266 and 253) |
| ML-DSA-65 surfaces | `tests/mldsa65.rs` | key type text and serde; amendment ID; family seed; the seed 00..0F's ξ (`kTestSeedXi`) and its key, **equal to `fips204`'s** (public key SHA-512Half `79E998DC…1D62`, address `rPbmLuTvmTJJDPAe3h9kDwaMtdgUTqrSFM`; we know of no published value for this key, spec §K.3); 300 random seeds' keys equal to `fips204`'s, and 20 signatures verified each way; account ID over all 1,952 bytes; `AccountPublic` tokens 2,673 characters for derived keys and the extremes, no `NodePublic` or secret tokens; 1,951/1,953-byte keys refused; 3,308/3,310/0-byte signatures refused; VL prefixes and codec round trip; flipped bits refused; hedged signing, and the same `rnd` gives the same bytes; multi-signing beside Ed25519 and ML-DSA-44; claims; a `Batch` signer and a `Batch` outer signature; no manifest (signing refused, a hand-made one answers `false`); digests; secret keys read back, wrong lengths and a changed `tr` refused; keys that lie about their public key refused |
| SLH-DSA surfaces | `tests/slhdsa.rs` | key type; amendment; family seed; the key is `slh_keygen_internal` of the SHAKE256 input (layout of both keys); account ID over all 33 bytes (and not without `F5`); all four tokens (52 / 94 characters) for derived keys and the extremes; `F4…` and 34-byte `F5…` keys refused everywhere (and an `F5` key no longer reaches secp256k1); 7,855/7,857/0-byte signatures refused; VL prefixes and codec round trip; flipped bits refused; hedged signing, the same `addrnd` gives the same bytes; multi-signing beside Ed25519 (and ML-DSA-65 when both features are on); claims; `Batch` signer and outer signature; manifests (SLH-DSA/SLH-DSA within 15,928 bytes, with secp256k1 and Ed25519 on either side, damage refused, revocation); digests; secret keys read back, a changed PK.root, wrong lengths and xrpl.js's 65-byte form refused |
| Unit tests | `src/crypto/mldsa65.rs`, `src/crypto/slhdsa.rs` | out-of-range secret-key coefficients refused without a panic; random signatures refused without a panic; hedged and deterministic signing; the keygen input of the spec's seed; key shapes |
| Referee | `examples/pq_referee.rs` | every `mldsa65-*` and `slhdsa-*` command end to end under AlphaNet's numbering (below) |

## Commands

`pq_referee` gained the drill commands of `falcon-*` for both key types,
under the prefixes `mldsa65-` and `slhdsa-`, with the same JSON answers.
Seeds are family seeds read as the command's key type. Every command that
takes a `<key type>` (the existing private-network commands included) also
takes `ml-dsa-65` and `sphincs`. Built with:

```sh
cargo build --release -p halcyon-xrpl-core --example pq_referee --features falcon,mldsa65,slhdsa
```

| Command | Does |
|---|---|
| `<p>-keygen` | a fresh random seed and its keys |
| `<p>-derive <seed>` | the keys of a seed (address, key, key hash, tokens; SHA-256 of the secret) |
| `<p>-sign [--random <hex>] <seed> '<tx json>'` | single-sign, under the numbering `NetworkID` asks for (24100 → AlphaNet) |
| `<p>-msign <seed> '<tx json>'` | one `Signers` entry |
| `<p>-multisign '<tx json>' <seed>:<key type>[:<key\|ref>] …` | the multi-signed transaction |
| `<p>-batch <seed> <key type> '<batch json>' [<seed>:<key type>:<account> …]` | the inner `BatchSigners`, then the outer signature |
| `<p>-claim <seed> <channel id> <drops>` | a payment channel claim signature |
| `<p>-verify <blob hex>` | decode, verify, re-encode |
| `<p>-forge <blob hex> flip\|truncate\|key-header` | one bit of `TxnSignature` changed (the middle byte), `TxnSignature` one byte short, or (SLH-DSA only) `SigningPubKey`'s `F5` changed to `F4` |

`--random <hex>` (right after the command) gives the signatures' random
bytes instead of the operating system: 32 bytes per ML-DSA-65 signature
(`rnd`), 16 per SLH-DSA signature (`addrnd`), in the order the command signs;
the answer reports `random_used` and `random_left`. An ML-DSA-65 key's
`node_public`, `node_private_sha256` and `manifest_entry_index` are `null`
(it has none).

### One run of every command

The release build above, run once per command on 2026-12-13 with the public
test seed `sp6JdwovBCsiwnMhXuvZGZtPUoGVj` (00..0F), xrpl.js's public Ed25519
test seed `sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r` (`rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD`)
as the other party, and this payment (the `Account` is the scheme's address
for the seed):

```json
{"TransactionType":"Payment","Account":"<address>","Destination":"rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh","Amount":"1000000","Fee":"12","Sequence":5,"NetworkID":24100}
```

The multi-signed transaction is
`{"TransactionType":"AccountSet","Account":"rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh","Fee":"36","Sequence":2,"NetworkID":24100}`;
the `Batch` (Ed25519 outer signer, `Flags` 65536) holds two 1,000-drop
payments, one each way. Long values are cut below. Every answer that has
`verify` said `true`, and every `check_*` said `Valid`.

```text
$ pq_referee mldsa65-derive sp6JdwovBCsiwnMhXuvZGZtPUoGVj
 "address": "rPbmLuTvmTJJDPAe3h9kDwaMtdgUTqrSFM",
 "key_type": "ml-dsa-65",
 "account_public": "pXZJ19H6qdxcYjYUxcofF4Si…DrX79TvG (2673 chars)",
 "public_key_len": 1952,
 "public_key_hash": "79E998DC44384E0C8140C86EB64FDF1C997EF993EDAC1DEB8AFAA62256291D62",
 "private_key_len": 4032,
 "private_key_sha256": "23910A042492C1F96B2858D07894572A03FA5D1B3BF71A34B626243BD5EC981B",
 "node_public": null, "node_private_sha256": null, "manifest_entry_index": null

$ pq_referee slhdsa-derive sp6JdwovBCsiwnMhXuvZGZtPUoGVj
 "address": "rttzSwqc7szsNFgPoRFk1qgwMajehKCXV",
 "key_type": "sphincs",
 "account_public": "aKWCjojZHXQq4W4RGrQepWYU4dbC7SkNYuKFEKgbAoMQ4Xv7UNT3",
 "node_public": "nHTEjgDGhSz1YtHsP7ePTH18dbUadWi9QoxuL9EAWTnRQDcXzJRp",
 "public_key": "F52E3163E853BA48FAF24874FCB9FFC10E724D2A89AD0637E16D7D191C6FA1B80C",
 "public_key_hash": "B5911DD8A7EEC5E26DCEE7EAD53B6071109B7A0A3B0101C746DCD2FDDC3DACCF",
 "private_key_len": 64,
 "private_key_sha256": "2B6A387E35B277F2C492F0A223054B5D609422AB6ADEEFFD3A3DC0ED23807070",
 "manifest_entry_index": "A7793151313333523263D6D896B9C180C339FCF2B2597AF01306A240F5C4C918"

$ pq_referee mldsa65-sign --random 5A…5A (32 bytes) sp6JdwovBCsiwnMhXuvZGZtPUoGVj '<payment>'
 "hash": "44825C844EF65EC018E35093237A7C7DFF6CCF0A72EE51E923B23A911138DFCD",
 "signature_len": 3309, "random_used": 32, "random_left": 0,
 "tx_blob": "1200002100005E2424000000…F2F937E8 (10684 chars)",
 "check_with_own_key": "Valid", "check_without_keys": "Valid", "verify": true

$ pq_referee slhdsa-sign --random 5A…5A (16 bytes) sp6JdwovBCsiwnMhXuvZGZtPUoGVj '<payment>'
 "hash": "0A35E650E3B2817CF79CFCF8D296F3349E035301C3593FC0463377125AB47010",
 "signature_len": 7856, "random_used": 16, "random_left": 0,
 "tx_blob": "1200002100005E2424000000…F2F937E8 (15938 chars)",
 "check_with_own_key": "Valid", "check_without_keys": "Valid", "verify": true
```

The two signatures above are fixed by their random bytes, so these hashes
are reproducible. The rest, signed with the operating system's random
bytes, differ every run; what they showed:

| Command | Answer (ML-DSA-65 / SLH-DSA) |
|---|---|
| `<p>-keygen` | a new seed; key 1952 / 33 bytes; `account_public` 2673 / 52 characters; `node_public` `null` / `n…` |
| `<p>-sign <seed> '<payment>'` | `signature_len` 3309 / 7856; `tx_blob` 10,684 / 15,938 hex characters; `verify: true` |
| `<p>-msign <seed> '<payment>'` | a `Signer` with the scheme's key and a 6,618 / 15,712-character `TxnSignature` |
| `<p>-multisign '<AccountSet>' <seed>:<type> sEdSK…:ed25519` | two `Signers`, sorted by account ID; `verify: true` |
| `<p>-batch sEdSK… ed25519 '<batch>' <seed>:<type>:<address>` | the scheme's `BatchSigner`, both inner IDs, the Ed25519 outer signature; `batch_signers_verify: true`, `verify: true` |
| `<p>-claim <seed> 5DB01B7F…BDB3 1000000` | `signature_len` 3309 / 7856; `verify: true` |
| `<p>-verify <signed payment>` | `check: Valid`, `reencodes_to_same_blob: true`, `is_mldsa65_key` / `is_slhdsa_key: true`, `verify: true` |
| `<p>-forge <signed payment> flip` | `sdk_verify: false`, signature length unchanged |
| `<p>-forge <signed payment> truncate` | `sdk_verify: false`, `signature_len` 3308 / 7855 |
| `slhdsa-forge <signed payment> key-header` | `SigningPubKey` `F4…`; `sdk_verify: "refused: invalid key length: expected 33 bytes, got 33"` (the secp256k1 code's message for a 33-byte key it cannot read; it predates this branch) |

## Tests

Every run on the build machine with `cargo +1.94.0`, `--locked`, on
`50f9819` (the code of this branch; this commit changes documentation
only, one rustdoc line included), against the base `1152258`. All passed, none failed, none ignored.

| Run | Tests at `1152258` | Tests at `50f9819` |
|---|---|---|
| workspace, default features | 1,612 | 1,612 |
| `halcyon-xrpl-core`, default | 1,030 | 1,030 |
| core, `pq` | 1,194 | 1,194 |
| core, `pq,falcon` | 1,248 | 1,248 |
| core, `mldsa65` (release) | — | 1,233 |
| core, `slhdsa` (release) | — | 1,236 |
| core, `pq,falcon,mldsa65,slhdsa` (release) | — | 1,328 |
| `halcyon-xrpl-client`, `mldsa65,slhdsa` (release) | — | 448 |
| `halcyon-xrpl-sdk`, `falcon,mldsa65,slhdsa` (release) | — | 75 |

The unchanged counts are the point: without the new features the new test
files compile to nothing and no existing test changed its verdict. Two
existing tests now read the feature set: `five_key_types`
(`tests/algorithms.rs`) expects the longer list of key types in its refusal
message when either feature is on, and
`only_key_tokens_read_past_128_characters` (`tests/dilithium.rs`) expects
2,673 for `AccountPublic` with `mldsa65`. The new tests with all features:
`mldsa65` 17, `slhdsa` 15, `slhdsa_xrpljs` 5, `mldsa65_slhdsa_alphanet` 3,
`mldsa65_slhdsa_acvp` 5, `pq_referee` 7 (2 new: `mldsa65_drill_commands`,
`slhdsa_drill_commands`; a third, `a_new_key_type_needs_its_feature`, runs
when either feature is off).

Also clean, on the same commit: `clippy --workspace --all-targets
--all-features -D warnings`, and clippy `-D warnings` for each of
`mldsa65`, `slhdsa`, both, and both with `falcon`; `cargo doc --all-features`
with `-D warnings`; `cargo fmt --check`; a `no_std` check
(`--no-default-features --features mldsa65,slhdsa`); `cargo metadata
--locked` for `fuzz/` and `uov-oracle/`.

## Where this differs from the spec, or adds to it

Nothing in the spec turned out wrong in a way that changes bytes; every
byte rule above held against `xrpld`'s and NIST's vectors and XRPLF's
payments. What differs, and what we decided where the spec left a choice:

- **The 15,928-byte bound is for a manifest in a validator list.** The spec
  (§Short answer, §E2, §J2.6) says SLH-DSA manifests are allowed "up to
  15,928 B" (`Manifest.h:305-326`). In AN, `kMaxSphincsManifestBytes` is the
  bound `maxListedValidatorManifestBytes` gives a manifest inside a
  validator list (`Sphincs.cpp:659-673`, test `listed_manifest_bound`); a
  manifest on its own is bounded by `maxManifestBytes`, which is
  `kMaxManifestBytes` whenever the post-quantum rules are on
  (`Manifest.cpp:292-298`). The SDK keeps its single bound
  (`MAX_MANIFEST_LEN`, 96,000 bytes, the UOV one) and the tests check that a
  two-SLH-DSA manifest (with a `Domain`) fits within 15,928 bytes.
- **Citations that drift by a line or two in the spec.** `Manifest.cpp:83-85`
  and `:83-86` both appear for `manifestKey`'s refusal (the refusal is
  83-85); `sphincsPublicKey` is `sphincs_keys.cpp:91-119`, where §A2 and
  §J2.2 give `:92-121`. No rule depends on either.
- **An ML-DSA-65 secret key with an out-of-range coefficient is refused.**
  `xrpld`'s `xrpl_mldsa65_public_from_secret` unpacks s1 and s2 without a
  range check and compares only `tr` (`mldsa65_keys.c:100-121`). The SDK
  checks first that every 4-bit coefficient of s1 ‖ s2 is at most 8 (η = 4),
  because `ml-dsa` 0.1.2 panics on one above (`BitUnpack`, its
  `encode.rs:76`); such a key is malformed (no key generation makes one),
  so only a corrupted or forged secret key is affected, and it gets an
  error instead of a panic (`mldsa65::expanded_key`; unit test
  `a_coefficient_out_of_range_is_refused_not_a_panic`).
- **xrpl.js's 65-byte SLH-DSA private key (`F5` ‖ 64 bytes) is not read.**
  The spec (§J2.2) left it open. `xrpld` never makes or reads one
  (`parseBase58<SecretKey>` takes 64 bytes, `SecretKey.cpp:1230-1235`), so
  the SDK takes only the 64 bytes; the test shows the two forms differ by
  the header alone.
- **`slhdsa::sign` does not check PK.root**, as `sphincsSign` does not
  (`sphincs_keys.cpp:56-71`); `Keypair::from_private_key` and
  `slhdsa::public_key` do, as `sphincsPublicKey` does.
- **Key type names are read case-insensitively** (`"ML-DSA-65"`,
  `"SPHINCS"`), as the SDK reads every key type; `xrpld`'s
  `keyTypeFromString` is case-sensitive. Written, they are always lower
  case.
- **Token caps follow the feature.** With `mldsa65`,
  `KeyToken::AccountPublic.max_len()` is 2673 (`tokens.cpp:323-338`); the
  other kinds keep 1799 / 3503, so a `NodePublic` token can never carry a
  1952-byte key. Without the feature, 1799 as before.
- **Not behind AlphaNet's NetworkID** (spec §J3): behind the features only,
  as UOV and Falcon are (see "Left undone").
- **More NIST vectors than the spec asked.** §J1.7 and §J2.7 name rippled's
  ACVP cases; the branch carries their whole NIST groups (ML-DSA-65 keyGen
  25 and sigVer 15; SLH-DSA keyGen 10, sigGen 14, sigVer 14), checked
  against `expectedResults.json`. The SLH-DSA sigGen and sigVer files (38
  and 31 MB) were downloaded on the build machine only, cut there, and
  checked: rippled's `kSigGen*` (tgId 19 tcId 157, by the signature's
  SHA-512Half) and `kSigVerPass*` / `kSigVerFail*` (tcId 266, 253) are
  NIST's, byte for byte.
- **The SDK's own ML-DSA-65 key for the seed 00..0F** (spec §K.3) is pinned:
  public key SHA-512Half `79E998DC44384E0C8140C86EB64FDF1C997EF993EDAC1DEB8AFAA62256291D62`,
  address `rPbmLuTvmTJJDPAe3h9kDwaMtdgUTqrSFM`, equal to `fips204`'s from
  the same ξ. A second Rust implementation agrees; no `xrpld` answer for it
  exists that we know of, so it is a value of ours, not a golden.

## Left undone

- **The live drill.** Nothing here was submitted to any network. The
  referee commands above are for it.
- **No network gate.** The spec (§J3) suggests gating the keys to AlphaNet
  (NetworkID 24100). The SDK gates them by feature only, as it does UOV and
  Falcon: `xrpld` refuses them where the amendments are off.
- **ML-DSA-65 has no second published key.** The seed 00..0F's key here is
  checked only against `fips204` (and its key generation against NIST's
  keyGen vectors); no xrpl.js branch has ML-DSA-65 yet (spec §K.5).
- **ML-DSA-65's wire form is length-only** (spec §K.2). If XRPLF adds a
  prefix byte, `is_public_key` and the account ID change.
- **`slh-dsa` 0.2.0** has no `v0.2.0` git tag yet and calls a hidden API;
  a minor release may move it (spec §K.4). It is pinned exactly.
- **The bundled AlphaNet definitions** are behind the live ones (spec §J3,
  §G); these key types need no codec change, so the goldens encode with the
  bundled numbering.
