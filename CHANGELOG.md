# Changelog

Every change that matters to someone using the SDK, newest first. The format
follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/); the crates
follow [Semantic Versioning](https://semver.org/) (before 1.0, a minor release
may break the API, and says so under "Changed (breaking)").

## [Unreleased]

### Added
- **A smart contract's parameters in the codec (AlphaNet).** XRPLF's
  smart-contract code adds two serialized types, which the codec refused
  (`unsupported type code 27`, `28`), so a `ContractCreate` whose functions
  take parameters, and a `ContractCall` that passes any, could be neither
  written nor read:
  - `Data`, a value and the type it is of:
    `"ParameterValue": {"type": "AMOUNT", "value": "5"}`;
  - `DataType`, only the type: `"ParameterType": {"type": "AMOUNT"}`.
  - The types are xrpld's fourteen: `UINT8` to `UINT256`, `VL`, `ACCOUNT`,
    `AMOUNT`, `ISSUE`, `CURRENCY`, `NUMBER`. With `Definitions::alphanet`.
  - What a contract keeps for an account (`ContractJson` of a `ContractData`
    entry, the type `Json`, code 29) reads as its bytes in hex and is written
    from them. xrpld's own JSON of it leaves out each value's type, so an
    entry could not be written again from that.
- **Escrows a key releases (experimental, feature `pq`): `crypto::escrow_key`.**
  XRPLF's `xrplf/escrow-key-condition` branch (`9e1d6a1f12`, 16 December
  2026; amendment `EscrowKeyCondition`, on no public network yet) adds a
  crypto-condition that names a public key: an escrow created with it is
  finished only by a signature of that key, which names the one escrow and
  the one network it is for.
  - `escrow_key::condition(public_key)`: the `Condition` of `EscrowCreate`
    and `EscrowFinish`. `escrow_key::sign(network_id, owner, sequence, key)`:
    the `Fulfillment`, with any `SigningKey`. `escrow_key::verify`: the
    check `xrpld` makes.
  - For every key the build knows: secp256k1 and Ed25519, which that branch
    takes, and ML-DSA-44, Falcon-512, ML-DSA-65, SLH-DSA-SHA2-128s and
    SHRINCS, for the day it meets XRPLF's post-quantum branches. Not for a
    key named by reference (UOV's, an account reference).
  - `pq_referee escrow-key`.
- **AlphaNet's build `c755b98` (2026-12-21): its numbers, its two key moves
  and its balance move.** Three of XRPLF's public branches, whose
  amendments AlphaNet supports and has not enabled:
  - `Definitions::alphanet` is AlphaNet's new `server_definitions` answer,
    `2E6A6538…4065` (it only adds to `5f17c29`'s `42FEACC3…`: the fields
    `PreviousKeyExpiration` UInt32 186 and `PreviousPublicKey` Blob 244,
    the transactions `QuantumRecover` 198, `PaymentChannelRotate` 199 and
    `ConfidentialMPTMigrate` 254, and `tefKEY_RETIRED` -106).
    `ALPHANET_KNOWN_DEFINITIONS` keeps each build's hash; a set with any of
    them is AlphaNet's.
  - `PaymentChannelRotate` and `QuantumRecover`, typed (`Tx`), with
    `validate`: their `preflight`s, `QuantumSunset`'s retirement of
    secp256k1 and Ed25519 signers (`tefKEY_RETIRED`) and `QuantumRecover`'s
    stateless `preclaim` check (Account's own master key signs).
    `KeyShape` tells key types apart as `xrpld`'s `publicKeyType` does.
  - `QuantumRecover` costs one owner reserve (autofill prices it);
    `ConfidentialMPTMigrate` 35 base fees.
  - `transaction::recover`: the seed proof's binding, its program's input
    (form, witness, binding) and constants (image ID, 245,663-byte limit).
    `transaction::migrate`: the migrate binding (`getMigrateBinding`), its
    context and the register proof's (type 254), the program's 28,357-byte
    public input, and `ZKProof`'s split (a 223,290-byte receipt, then the
    register proof).
  - With `lattice`: `LatticeMigrate` (`LatticeTx::Migrate`) and its
    preflight. An issuer's move from an EC key to a lattice one is an
    `MPTokenIssuanceSet` the lattice model already takes.
  - **The `zk-receipts` feature** (off by default; pure Rust): the receipt
    checks of both, as `xrpld` makes them, with RISC Zero's own verifier
    (`risc0-zkvm` 3.2.0, verify only: `std` and `disable-dev-mode`, no
    prover, no environment read, no panic out): `recover::verify`,
    `recover::read_account`, `migrate::verify_receipt`. 98 crates more in
    its build (62 to 160); the default build's tree is unchanged. Tested
    against XRPLF's vectors (`scripts/fetch-zk-vectors.sh` fetches them,
    1.7 MB, each checked by SHA-256).
  - `pq_referee`: `rotate-sign`, `recover-binding`, `recover-input`,
    `recover-sign`, `recover-verify`, `migrate-binding`, `migrate-witness`
    (the migrate program's whole input from the SDK's own Lether
    encryption), `migrate-sign` and `migrate-verify`; seeds and secrets on
    standard input only.
- **Lattice confidential MPT payments, the wire layer (experimental): the
  `lattice` feature** of `halcyon-xrpl-core`, `-client` and `-sdk`. Off by
  default; without it nothing changes. It follows XRPLF's
  `ConfidentialTransferLattice` amendment (`xrpld` `5f17c29`, the build
  AlphaNet runs, and XRPLF/lether `e873392`), which is in no release.
  - A new crate, `halcyon-xrpl-lattice` (`no_std`, no unsafe, no C;
    Apache-2.0 AND MIT, IBM's notice kept): the byte forms (`wire`: 44-bit
    packed polynomials, keys of 8,800 bytes, ciphertexts of 10,208, every
    coefficient below q), the ciphertext arithmetic xrpld's transactors
    apply (`add`, `subtract`, `part_of`, `zero_balance`, `zero_transfer`,
    `trivial`, `amount_message`, `message_value`), the five proof context
    hashes (`context`), and keys, encryption and decryption (`keys`), in
    constant time where they touch a secret, secrets wiped on drop.
    Checked against xrpld's own wire tests (ported) and its 11 vectors, LE's
    Sage demo data (a public key from its s and e, an encryption from its
    randomness: byte for byte) and the C itself (random keys and
    encryptions, when built).
  - `halcyon-xrpl-lattice::verify`: the five proofs (send, refresh,
    convertback, clawback, register), verified in Rust with the verdict
    xrpld gives: LaZer's `lnp-tbox` verifier and Lether's statements in
    exact arithmetic modulo q, from the statement exactly as xrpld's
    wrapper builds it. `Verifier` keeps each relation's tables (about 6 MB
    for Send); the free functions share one with the new `std` feature, and
    build the tables per call without it. `Proof::decode` / `encode` read
    and write the proof's byte form, and decoding then encoding gives the
    same bytes. A verification takes about 45 ms for a Send and 19 ms for a
    register on the build machine (the C: 96 and 21). It was checked
    against:
    - xrpld's own verify tests (ported) on its vectors;
    - the five proofs AlphaNet's ledger accepted in the drill, with 64
      flipped bytes of each refused;
    - the C itself, when built: honest proofs of random statements, and the
      same verdict as the C for every changed proof and statement.
  - `halcyon-xrpl-lattice::prove`: the five proofs made in Rust
    (`Prover`, or the free functions `prove::send` … `prove::register`),
    with what the transaction carries beside each: a Send's encryption of
    the amount to the sender (as −amount), the destination and the issuer
    (`SendProof::sender`, `destination`, `issuer`), a refresh's new
    encryption of the balance to the holder and the issuer, a Clawback's
    message and its `ZKProof` (`ClawbackProof::zk_proof`). The statement is
    the one xrpld's transactors rebuild, and it is checked before any
    proving: an amount above the balance, a balance outside [0, 2³²), a
    decrypted coefficient above 2t or noise past h is refused with an
    `Error`. A proof takes 32 bytes of coins (with `std`, `prove::coins`
    draws them from any `rand_core::CryptoRng`), hashed with the statement
    and the witness into its seed; it runs in constant time on the
    secrets, wipes them on drop, draws fresh signs every round, keeps
    nothing between proofs and bounds every loop. Its bytes are not the
    C's for the same coins (by design); its proofs are judged by the
    verdict: 2,000 proofs of each relation, of random statements and the
    edge ones (amounts 0, 1 and 2³² − 1, the whole balance, 22 and 23
    adds, the zero balance), all verified by this crate's verifier and by
    the C's, with the rejection rounds the scheme predicts. A Send takes
    about 145 ms on the build machine, its own verification included (the
    C's prover: 290 ms), a register about 80 ms (C: 66 ms). New dependency
    of the crate, with `std` only: `rand_core` 0.10.1 (already in the lock,
    no features).
  - `transaction::models::lattice`: the lattice forms of
    `MPTokenIssuanceSet`, `ConfidentialMPTConvert`, `…MergeInbox`,
    `…ConvertBack`, `…Send` and `…Clawback` (`LatticeTx`, strict
    `from_value`), and `validate`, which refuses what xrpld's preflight
    refuses, with its `tem` code (`TemCode`). `…MirrorUpdate` and
    `…HolderKeyUpdate` are refused as `temDISABLED`.
  - `transaction::cost::FeeRules` and `transaction_cost_with_rules`: under
    the amendment a Send, ConvertBack, Clawback and a refresh cost 35 base
    fees, an IssuanceSet with a proof 10. `Client::confidential_fee_rules`
    reads the Amendments entry, and autofill uses it for those
    transactions only.
  - `MPToken::confidential_adds` (`ConfidentialAdds`, UInt8 245).
  - Checked against XRPLF's lattice drill on AlphaNet (2026-12-11): its 13
    transactions re-serialize to their hashes, the 7 confidential ones
    parse and pass, their fees are the rules', the 16 ciphertext updates
    of their metadata are the crate's arithmetic, and its 3 register
    contexts match. Its 5 proofs verify under the crate's contexts,
    which confirms the send and convert-back contexts too.
  - With the core's `lattice` feature, the lattice crate's `std` is on
    too: each relation's verifier and prover tables are built once per
    process and shared, and `lattice::prove::coins` is available. No new
    crate (rand_core 0.10.1 was already in the lock).
  - `pq_referee`'s `lattice-*` drill commands (the example, `--features
    pq,lattice`): `lattice-keygen`, `lattice-issuer-key`,
    `lattice-convert` (with or without the holder's key), `lattice-merge`,
    `lattice-refresh`, `lattice-send`, `lattice-convert-back` and
    `lattice-clawback`. Each reads the ledger entries it is given (the
    holder's, the destination's or the issuer's `MPToken`, the
    `MPTokenIssuance`), builds the statement and the context as xrpld's
    transactor does (the transaction's `Sequence`, or its
    `TicketSequence`; the MPToken's `ConfidentialBalanceVersion`, 0 when
    absent), proves with `lattice::prove`, fills the lattice fields and
    the fee `FeeRules` asks, checks the transaction with
    `LatticeTx::validate`, signs it with the account's key and prints the
    blob, with the proof's relation, context, size, rounds and time.
    The lattice secret key is a 32-byte seed read from standard input or
    from a file only its owner may read (0600, checked); nothing secret
    is printed, nor a Send's amount. A statement the prover cannot prove
    is an error ("the prover refused: …"). For drills, `--context` proves
    under another context and `lattice-send --unproved` gives the parts of
    an amount alone. Tested end to end: each command's blob decodes to a
    lattice transaction xrpld's preflight takes, at the rules' fee, and
    its proof verifies under the context and statement xrpld builds;
    refusals, the 0600 rule and the absence of secrets in every answer
    are tested too. Signing lattice JSON needed no change.

- **Post-quantum keys (experimental): the `pq` feature.** Off by default;
  without it nothing changes. It follows XRPLF's `xrplf/quantum` branch of
  `rippled` (commit `ee54310ad4`), which is in no release, and the XRP
  Ledger takes these keys only where that branch's `Quantum` amendment is
  enabled.
  - `KeyType::Dilithium` (`"dilithium"`): ML-DSA-44 (FIPS 204) keys. A seed
    derives them as `rippled` does: `ML-DSA.KeyGen_internal` of the first 32
    bytes of SHA-512 of the seed. The public key is the raw 1312 bytes, the
    secret key 2560, and the address an ordinary `r…` address.
  - A dilithium seed is an ordinary `s…` seed that does not record its key
    type: read it with `Seed::from_base58_with_type` or
    `Wallet::from_seed_with_type`.
  - `crypto::dilithium`: the key derivation, and the public key of a secret
    key (which refuses a malformed one).
  - `address::encode_key_token` / `decode_key_token` (`KeyToken`): node and
    account public and secret key tokens, for every key type, as `rippled`
    writes them; ML-DSA-44 tokens are 1799 or 3503 characters. Only these
    tokens are read past 128 characters (up to 4096).
  - Checked against all 95 seed vectors and the key tokens in `rippled`'s
    own tests, and against a second ML-DSA implementation (`fips204`).
  - Signing and verifying, as that branch does: FIPS 204 ML-DSA-44, pure,
    with an empty context, 2420-byte signatures. Transactions,
    multi-signatures, `Batch` signatures, payment channel claims and
    `LoanSet` counterparty signatures sign their raw signing data (`STX\0`
    and the fields, not a hash); `dilithium::sign_digest` /
    `verify_digest` sign a validation's or proposal's 32-byte digest.
    Signing is hedged (32 fresh random bytes per signature, as `rippled`),
    so two signatures over one transaction differ, and so do their IDs.
    `verify_signing_data` reads a 1312-byte key as ML-DSA-44 whatever its
    first byte, and refuses a signature that is not 2420 bytes. Without
    `std`, a dilithium key does not sign (no random source).
  - Checked against every ML-DSA-44 test of NIST's ACVP keyGen, sigGen
    and sigVer vectors, against a payment an `xrpld` of that branch signed
    (xrpl.js's fixture), and by flipping each byte of signatures, keys and
    messages.
  - A crate that matches on `KeyType` without
    a wildcard arm does not build once any crate in its build turns on
    `pq`.
- **XRPLF's `xrplf/quantum` at `683bd971f0` (catch-up 2, 2026-12-08).**
  Checked against a standalone `xrpld` of that commit (the referee's checks
  0, a–k). See `docs/post-quantum/catchup-2-2026-12-08.md`.
  - The codec knows `PQKeySet` (96), `SetManifest` (97), the `PQPublicKey`
    and `Manifest` ledger entries, their seven fields and six result codes
    (not behind `pq`: nothing else changes).
  - **WitnessSeparation**: `ledger::verify_ledger_response` verifies a
    ledger that stores its transactions without their signatures, keying
    each such leaf by the `hash` beside it (`LedgerTransaction` gains
    `signatures_omitted`); `transaction_tree_hash_with_ids`,
    `witness_separated_blob`, `signatures_omitted` and `WITNESS_SEPARATION`.
    `verify_transaction` says when a transaction's signatures were omitted.
  - **Signing by account reference** (`pq`): `crypto::pq_key` (the key
    form, key id, `F1` and `F2` references, `AccountReference`, which makes
    any signing function write the 21-byte reference), and
    `crypto::verify_transaction_with_keys` with a `PqKeyLookup`, which
    checks every signature object `xrpld` checks and reports an unresolved
    reference as `SignatureCheck::Unresolved`.
  - `SigningKey` and `AsyncSigningKey` gain `verifying_key()` (default: the
    public key).
  - `transaction::pq_key_set` (`pq`): publish a key with either proof, or
    delete one; `cost::transaction_fee_drops` adds what a publishing
    `PQKeySet` pays beyond whole base fees.
  - `transaction::sponsor`: sign and verify a `SponsorSignature`.
  - `manifest`: sign, revoke, decode and verify validator manifests.
  - `keylet::pq_public_key` and `keylet::manifest`.
  - `xrpl-client`: `pq_public_key` (`pq`), `manifest_entry`,
    `submit_manifest`, `TxResult::signatures_omitted`; `autofill` prices a
    publishing `PQKeySet`.
- **Numbering profiles: `codec::Definitions` (2026-12-08).** The codec's
  numbers are a value now, and a network that numbers its items otherwise
  has its own. See `codec::definitions` and
  `docs/post-quantum/uov-2026-12-08.md`.
  - Bundled: `Definitions::develop()` (the default, unchanged),
    `Definitions::alphanet()` (AlphaNet's `server_definitions`, hash
    `3E5A4A09…`, checked; `NetworkID` 24100) and
    `Definitions::uov_develop()` (XRPLF `xrplf/uov` @`666fc1d9d2`'s names).
  - `Definitions::from_server_definitions` reads any server's answer and
    checks it against the hash it carries; `Client::codec_definitions`
    fetches one.
  - `Definitions::encode`, `decode`, `encode_for_signing`,
    `encode_for_multisigning`; `Definitions::scope` makes every other
    function of the SDK use them (signing, verifying, hashing, keylets,
    `pq_key_set`, `manifest`, the client's `autofill` and
    `submit_and_wait`, the SDK's `sign_and_submit`).
  - **Wrong numbers fail** (`CoreError::WrongDefinitions`): a transaction
    whose `NetworkID` belongs to AlphaNet is refused under any other
    numbering, and one without AlphaNet's `NetworkID` under AlphaNet's.
  - `Profile` names the post-quantum rule set of a numbering: which key a
    `PQKeySet` publishes, under which names, its fee, its ledger key spaces.
- **UOV keys (`pq`): `KeyType::Uov` and `crypto::uov` (2026-12-08).** OV-Ip
  with a compressed public key, as XRPLF's UOV branches of `xrpld` build
  pqov `fac2ec1`: a safe-Rust port (46,591-byte public key, 135-byte
  signature, random 16-byte salt). Checked against pqov's 100-entry NIST
  known-answer file (regenerated whole and hashed, `cf1de4ef…`), `xrpld`'s
  and xrpl.js's vectors, and pqov's reference C as a test-only oracle
  (`uov-oracle/`).
  - A UOV `Keypair`'s public key is its 21-byte account reference
    `F1` ‖ key id, and its new `verifying_key()` the 46,593-byte key form
    `F0 01` ‖ key; its address is the key id's. The key id of a UOV key
    hashes the key form (an ML-DSA-44 key id still hashes the raw key).
  - `pq_key`: `UOV_IP`, `UOV_KEY_FORM_LEN`, `QUANTUM_UOV`, `key_form_type`,
    `key_form_verifying_key`, `PqPublicKeyEntry::uov` and
    `verifying_key_for`; `key_form`, `key_id`, `validator_reference` and
    `PqKeys` take UOV keys.
  - `PQKeySet` on AlphaNet (242, a UOV key form, one drop per byte) and
    `PublicKeySet` on `xrplf/uov`, with both proofs; verification by
    reference; UOV validator manifests (`manifest_key_name`,
    `set_manifest_account`, `set_manifest_fee_drops`,
    `manifest_from_entry`, `MAX_MANIFEST_LEN`); `keylet::pq_public_key_in`
    and `manifest_in`.
- **Falcon-512 keys (experimental): the `falcon` feature.** Off by default;
  without it nothing changes. It follows XRPLF's `xrplf/falcon` branch of
  `xrpld` (`f8b9b53bea`) and the AlphaNet test network (build `3d9b1abff8`),
  whose Falcon bytes are the same; the XRP Ledger takes these keys only where
  the `QuantumFalcon` amendment is enabled (`falcon::QUANTUM_FALCON`). See
  `docs/post-quantum/falcon-2026-12-08.md`.
  - **A new crate, `halcyon-xrpl-falcon`**: the C code `xrpld` compiles —
    PQClean's falcon-padded-512 "clean" implementation from liboqs 0.16.0
    (`5a1a854b0d`), vendored unchanged with its MIT licence and pinned by
    SHA-256 — and a port of `xrpld`'s seeded key generation (ISC), with
    SHAKE256 and the random source supplied from Rust. All `unsafe` code
    lives there; `halcyon-xrpl-core` stays `forbid(unsafe_code)`. The
    feature needs a C compiler and does not build for `wasm32`. It turns on
    `pq` and `std`.
  - `KeyType::Falcon` (`"falcon"`): round-3 Falcon-512 (not FN-DSA). A
    seed derives the key as `xrpld` does: SHAKE256 of `"XRPL Falcon-512
    key"` and the 16 seed bytes gives a 48-byte seed for PQClean's key
    generation. The public key is the raw 897 bytes (first byte `0x09`), the
    secret key 1281 (`0x59`), the address an ordinary `r…` address. A falcon
    seed is an ordinary family seed (`Seed::from_base58_with_type`).
  - Signatures are padded, exactly 666 bytes (`0x39`), randomized (a fresh
    40-byte nonce and 48-byte sampler seed per signature), over the raw
    signing data for transactions, multi-signatures, `Batch`,
    counterparty and sponsor signatures, manifests and payment channel
    claims; `falcon::sign_digest` / `verify_digest` sign a validation's or
    proposal's 32-byte digest. Verification refuses any other length (the
    unpadded form PQClean alone accepts), nonzero padding and a
    non-canonical `s2`, as `xrpld` does. A key is told by its length and
    first byte; Falcon has no key form or reference.
  - Key tokens: `encode_key_token` / `decode_key_token` read and write
    Falcon keys (1232-character `hf…`/`ht…` public tokens, 1756-character
    `L9…`/`ML…` secret tokens).
  - Checked against `xrpld`'s seeded known answer, a standalone `xrpld` of
    `xrplf/alphanet-uov-falcon` (100 seeds' keys, addresses and tokens; node
    tokens with the secret key; signed payments and channel claims; and it
    applied a payment the SDK signed),
    xrpl.js's fixture (with a payment an `xrpld` signed, and PQClean's
    signature regenerated byte for byte), the NIST known-answer entry
    regenerated byte for byte (liboqs's pinned hash), AlphaNet's live
    validator list (fifteen signatures `xrpld` made), a second Falcon
    implementation (`fn-dsa` 0.3.0, test-only), and the malformed
    signatures `xrpld` refuses.
  - A crate that matches on `KeyType` without a wildcard arm does not build
    once any crate in its build turns on `falcon`.
- **All three post-quantum algorithms in one build (2026-12-08).** ML-DSA-44,
  UOV and Falcon-512 together: `--features falcon` (which turns on `pq`)
  gives all five key types, and every surface tells them apart by length
  and first byte (1312; `F0 01` ‖ 46,591; 897 starting `0x09`). Falcon is
  the same under every numbering profile (it adds no transaction type,
  field or entry) and signs under AlphaNet's numbers; a Falcon master key
  may name a UOV signing key, a UOV master may not name a Falcon one, as
  `xrpld`'s `manifestKeysEnabled`. See
  `docs/post-quantum/algorithms-2026-12-08.md`.
  - **A new crate, `halcyon-xrpl-uov`** (library `xrpl_uov`): the UOV
    cryptography alone (OV-Ip key generation, signing with a given salt,
    verification, the sizes, `derive_seed` and `keypair_from_xrpl_seed` for
    XRPL family seeds, and reading a key form), safe Rust, `no_std` +
    `alloc`, `forbid(unsafe_code)`, no codec and no dependency on
    `halcyon-xrpl-core`, so a validator engine can use it alone, as it uses
    `halcyon-xrpl-falcon`. pqov's known-answer test (`tests/kat.rs`) moved
    with it. `halcyon-xrpl-core`'s `crypto::uov` is now built on it, with
    the same public API, errors and documentation as before.
  - The `pq_referee` example gained a Falcon mode (`--features falcon`):
    `falcon-keygen`, `-derive`, `-sign`, `-msign`, `-multisign`, `-batch`,
    `-claim`, `-validator-token`, `-manifest`, `-revoke`, `-verify` and
    `-forge`, under the numbering a transaction's `NetworkID` asks for, with
    `--random <hex>` for reproducible Falcon signatures; and the
    private-network drill commands (`keys-as`, `sign-as`, `sign-raw`,
    `multisign`, `encode`, `batch-signers`, `channel-claim`,
    `validator-token`, `manifest-revoke`) of `pq/dilithium`, which take the
    `uov` and `falcon` key types too.
- **Typed post-quantum models, and the client helpers proven against a
  real `xrpld` (2026-12-09).** See `docs/post-quantum/sdk-quality-2026-12-09.md`.
  - `transaction::models::PQKeySet`, `PublicKeySet` (`xrplf/uov`'s name for
    it) and `SetManifest`, with the manifest it carries as
    `SignedManifest`: typed, with `new`, `with_…`, `publish` / `delete` /
    `publish_key` (`pq`), `publication_fee_drops`, `SetManifest::envelope`
    (the one canonical envelope of a manifest, as `xrpld` builds it) and
    `canonical_fee_drops`; `Tx` has a variant for each, so `Tx::from_value`
    of such a transaction is typed, no longer `Tx::Other`. `validate()`
    checks `xrpld`'s preflight rules that need no ledger, under the active
    numbering (a key form of the type the network publishes and a proof of
    its length; the envelope's canonical shape, `Sequence` 0 on AlphaNet).
    `POST_QUANTUM_NAMES` lists them.
  - `types::ledger_object::PQPublicKey`, `PublishedKey` and `Manifest`
    (every layout: develop, AlphaNet, `xrplf/uov`), with `key_bytes`,
    `key_form`, `key_id` and `to_entry` (`pq`) and `manifest_bytes`;
    `LedgerObject` has a variant for each, so `ledger_entry`,
    `account_objects` and `ledger_data` answers read them typed.
  - `codec::definitions::PqResult`: the post-quantum results by meaning,
    with each numbering's name and code (`terNO_PQ_KEY` is −80 under the
    develop numbers, −1 on AlphaNet, `terNO_PUBLISHED_KEY` on `xrplf/uov`).
  - `transaction::sponsor`: a sponsor that signs through its signer list:
    `sponsor_multisigning_data`, `sign_for_sponsor` (and `_async`),
    `add_sponsor_signers`; the SDK's `Wallet::sign_as_sponsor` and
    `Wallet::sign_for_sponsor`.
  - The SDK's `wallet::collect_signers_with_keys` (`pq`): collect
    multi-signers that sign by account reference (a UOV wallet always does),
    checking each with the key a `PqKeyLookup` gives.
  - `xrpl-client`: `PqPublicKeyRequest::for_entry_id`, `for_address` and
    `for_reference`, and `ManifestEntryRequest::for_entry_id` and
    `for_node_public_key`: every form of `ledger_entry` each branch takes.
  - `crates/xrpl-sdk/tests/pq_xrpld.rs`: the client and SDK helpers end to
    end against a standalone `xrpld` when `XRPL_PQ_XRPLD` names one
    (skipped otherwise), recording every submission with `XRPL_PQ_RECORD`.
- **ML-DSA-65 and SLH-DSA-SHA2-128s keys (experimental): the `mldsa65`
  and `slhdsa` features (2026-12-13).** Off by default; without them
  nothing changes. They follow the AlphaNet test network's build
  (XRPLF/rippled `alphanet` @`a867de5e6`, which composes
  `xrplf/alphanet-ml-dsa-65` @`2aa8752177` and `xrplf/alphanet-slh-dsa`
  @`e81ab6cee5`); the XRP Ledger takes these keys only where the
  `QuantumMLDSA65` or `QuantumSphincs` amendment is enabled
  (`mldsa65::QUANTUM_MLDSA65`, `slhdsa::QUANTUM_SPHINCS`). Both turn on
  `pq`. See `docs/post-quantum/mldsa65-slhdsa-2026-12-13.md`.
  - `KeyType::MlDsa65` (`"ml-dsa-65"`, the `mldsa65` feature): FIPS 204
    ML-DSA-65 with the `ml-dsa` crate the SDK already uses for ML-DSA-44.
    A seed derives the key as `xrpld` does (`KeyGen_internal` of
    SHA-512Half of the 16 seed bytes). The public key is the raw 1952 bytes,
    told by its length alone; the secret key is the 4032-byte expanded
    form; signatures are exactly 3309 bytes, pure, with an empty context,
    hedged. An account key only: an `AccountPublic` token (2673
    characters), no `NodePublic` or secret token, and no manifest names one
    (`sign_manifest` refuses one; `verify_manifest` answers `false`).
  - `KeyType::Sphincs` (`"sphincs"`, the `slhdsa` feature): FIPS 205
    SLH-DSA-SHA2-128s with RustCrypto's `slh-dsa` 0.2.0, a new optional
    dependency (pinned exactly: the key generation uses its hidden
    `slh_keygen_internal`). A seed derives the key as `xrpld` does:
    SHAKE256 of `"XRPL SLH-DSA-SHA2-128s key"` and the 16 seed bytes gives
    the 48 bytes `slh_keygen_internal` takes. The public key is 33 bytes,
    `F5` ‖ PK.seed ‖ PK.root (a 33-byte `F5` key no longer falls through to
    secp256k1); the secret key 64 bytes; signatures exactly 7856 bytes,
    pure, with an empty context, hedged with a fresh 16-byte `addrnd`. All
    four key tokens; manifests may hold one as master or signing key.
  - Without `std`, neither key signs (no random source for the hedging);
    both verify.
  - Both seeds are ordinary family seeds (`0x21`,
    `Seed::from_base58_with_type`). Both sign the raw signing data of
    transactions, multi-signatures, `Batch` signatures and payment channel
    claims (`sign_digest` / `verify_digest` for a 32-byte digest), and the
    address is RIPEMD-160(SHA-256) of the whole key.
  - Checked against XRPLF's two saved AlphaNet payments (one per key type:
    the real signatures verify over the re-encoded signing data, a flipped
    bit does not, the hash and the account match), xrpl.js's
    `xrplf/sphincs` fixture (seed, key, address and tokens; slhdsa-c's
    signature; a payment `xrpld` signed, by hash), `xrpld`'s
    cross-implementation SLH-DSA signature (reproduced byte for byte from
    its `addrnd`), NIST's ACVP vectors (ML-DSA-65 keyGen and sigVer;
    SLH-DSA keyGen, sigGen byte for byte, and sigVer) and a second ML-DSA
    implementation (`fips204`, test-only, now with `ml-dsa-65`).
  - The `pq_referee` example gained `mldsa65-*` and `slhdsa-*` commands
    (`keygen`, `derive`, `sign`, `msign`, `multisign`, `batch`, `claim`,
    `verify`, `forge`), the drill commands of `falcon-*` with the same
    answers, and `--random <hex>` for reproducible signatures; every
    command that takes a key type takes `ml-dsa-65` and `sphincs` too.
  - A crate that matches on `KeyType` without a wildcard arm does not build
    once any crate in its build turns on `mldsa65` or `slhdsa`.
- **SHRINCS keys (experimental): the `shrincs` feature (2026-12-13).** Off
  by default; without it nothing changes. It follows the AlphaNet test
  network's build (XRPLF/rippled `alphanet` @`a867de5e6`, which composes
  `xrplf/alphanet-shrincs` @`c9e7eeeb5e`); the XRP Ledger takes these keys
  only where the `QuantumShrincs` amendment is enabled
  (`shrincs::QUANTUM_SHRINCS`). It turns on `pq`. See
  `docs/post-quantum/shrincs-2026-12-13.md`.
  - **`halcyon-xrpl-shrincs` 0.9.2**, a new crate: AppliedPQC's
    `shrincs-rs` at `4bef57d3b9` (the commit `xrpld` pins; the draft BIP
    SHRINCS at `f6ec72b`), vendored with `no_std`, `forbid(unsafe_code)`
    and the BLAKE3 suite removed; no line of the scheme changed
    (`crates/xrpl-shrincs/UPSTREAM.md`). CC0-1.0 upstream, our changes
    Apache-2.0.
  - `KeyType::Shrincs` (`"shrincs"`): 49-byte keys (`F7` ‖ pk_seed ‖
    sl_root ‖ sf_root, told by length and first byte; a 49-byte `F7` key
    never reaches secp256k1), 82-byte secret keys. A seed derives the key
    of a role as `xrpld` does: SHA-512 of the role tag and the 16 seed
    bytes, the first 48 bytes, with the role's tree (`shrincs::Role`:
    account `00 1F`, validator signing `00 00`, validator master `00 1F`);
    a validator token's 48-byte key is a depth-0 key
    (`validator_token_keypair`). Reading a secret key regenerates it and
    compares all 82 bytes.
  - **Signing is stateless by default**: a `Keypair` signs SHA-512Half of
    the signing data (a 32-byte digest signs as itself), empty context, no
    added randomness, 5,777 bytes, deterministic, with or without `std`.
    Verifying takes both paths after `xrpld`'s length gate (548 to 4,619
    bytes, or exactly 5,777); `signature_path` reads a signature's path and
    leaf.
  - **Stateful signing, one leaf each, never twice**
    (`shrincs::StatefulSigner`, a `SigningKey`): an account key's 32 leaves
    sign in 548 to 1,031 bytes, then the stateless fallback. It signs only
    through a `shrincs::LeafCounter` that reserves each counter value
    durably before the leaf signs; a value past the key's leaves, or handed
    out twice, is refused, and every signature is checked to be its leaf's
    and to verify before it is released. A validator signing key (depth 0)
    is refused. `xrpld`'s stateful vector (counter 0) is signed again byte
    for byte. `shrincs::stateful_counter` reads the counter back from a
    signature (to find, in an account's history, where a new count may
    start). See `docs/post-quantum/shrincs-stateful-2026-12-14.md`.
  - **`shrincs-leaf-file`**, a new feature: `shrincs::LeafFile`, the
    counter in a file. Each reservation is written to a temporary file,
    flushed, renamed into place, the rename flushed and the file read back
    before the value is used; an exclusive lock (`fs4`: flock / LockFileEx)
    on `<file>.lock` lets one signer hold it at a time, across processes; a
    missing, changed, foreign or rewritten-underneath file, or a failed
    write, stops it. Unix and Windows (tested on Linux only). Tested by
    killing signing processes at random moments: 1,000 rounds, 16,214
    stateful signatures, no leaf used twice.
  - Wired wherever the other post-quantum keys are: transactions,
    multi-signatures, `Batch` signatures, payment channel claims, all four
    key tokens (74 / 119 characters), manifests (master or signing key;
    two SHRINCS keys make 11,668 bytes, within the 11,802 `xrpld` allows a
    listed manifest), account IDs over all 49 bytes, the `wasm` exports.
  - Checked against the draft's two vector CSVs (pinned by SHA-256: all
    six key generations, all six signatures, the stateless one signed again
    byte for byte), `xrpld`'s XRPL vectors (account, validator signing and
    validator token keys; a stateful signature at counter 0), xrpl.js's
    `xrplf/shrincs` fixture key, NIST's ACVP SLH-DSA vectors (in the
    vendored crate), and every SHRINCS signature in AlphaNet's live
    validator list (15: 6 stateless, 9 stateful).
  - The `pq_referee` example gained `shrincs-*` commands (`keygen`,
    `derive`, `sign`, `msign`, `multisign`, `batch`, `claim`, `verify`,
    `forge`), with the same answers as the other drill commands, and
    `shrincs-vl` (every signature of a validator list); `shrincs` is a key
    type wherever a command takes one. `--random` is refused (nothing to
    draw). With `shrincs-leaf-file`, `--leaves <file>` makes those
    commands sign statefully with the key a leaf file counts for
    (`--crash-after-reserve` ends the process once a counter is on disk,
    for a drill), and `shrincs-leaves-init` / `shrincs-leaves-show` start
    and read a count. `shrincs-scan` reads a key's signatures and their
    counters out of `account_tx` answers, and reports any leaf used twice.
  - A crate that matches on `KeyType` without a wildcard arm does not build
    once any crate in its build turns on `shrincs`.

### Changed
- **`Definitions::alphanet()` is AlphaNet's 2026-12-14 answer**
  (`42FEACC3…AEA7`, `xrpld` `5f17c29`) in every build: the same numbers,
  with the field `ConfidentialAdds` and the lattice optionality of the
  confidential transactions (their EC fields optional). It was the
  2026-12-08 answer (`3E5A4A09…8E2B`), which AlphaNet no longer serves.
- The `async` signing functions (`sign_transaction_async`,
  `sign_for_multisigning_async`, `add_pq_key_signature_async`,
  `sign_as_sponsor_async`, `sign_as_counterparty_async`,
  `sign_for_counterparty_async`, `sign_batch_async`, `sign_batch_as_async`,
  `sign_batch_for_async`, and the SDK's `sign_async` and `sign_and_submit`)
  are now functions that return a future, so that they encode with the
  definitions active when they are called. `.await` them as before; only
  code that names them as `async fn` items (rare) sees a difference.
- `AccountId::from_public_key` of a 21-byte account reference is the key id
  it carries, as `xrpld`'s `calcAccountID` (with `pq`).
- `KeyType` has a new variant with `pq`, `Uov`.
- `KeyType` has a new variant with `falcon`, `Falcon`; with both, a key type
  that does not parse is refused with a message naming all five.
- `KeyType` has a new variant with `slhdsa`, `Sphincs`, and one with
  `mldsa65`, `MlDsa65`; a key type that does not parse is refused with a
  message naming every key type the build has. With `mldsa65`,
  `KeyToken::AccountPublic.max_len()` is 2673 (1799 otherwise).
- `KeyType` has a new variant with `shrincs`, `Shrincs`. With `shrincs`, a
  signing key whose signature does not verify is refused with a message
  that says a secp256k1 or SHRINCS key signs SHA-512Half of the data.
- `CoreError` has a new variant, `UnknownKeyType` (it is
  `#[non_exhaustive]`).
- A signing key whose signature does not verify against its public key is
  refused with a message that says "an Ed25519 or post-quantum key signs
  the data itself" (it named ML-DSA-44 and Falcon-512).
- `halcyon-xrpl-core`'s `pq` feature takes UOV's AES-128-CTR (`aes`, `ctr`)
  through `halcyon-xrpl-uov` instead of directly; nothing else changes for a
  user of the feature.
- **`halcyon-xrpl-uov` and `halcyon-xrpl-falcon` are 0.9.2** (they were
  0.8.3, then 0.9.1), the version of the crates they ship with, now that
  0.9.2 is merged into this branch (2026-12-09, below); `halcyon-xrpl-core`
  requires them as 0.9.2 for its `pq` and `falcon` features. Neither
  crate's code changed; `halcyon-xrpl-uov` hashes with `sha2` 0.11 now (the
  workspace's), and so do `halcyon-xrpl-falcon`'s tests.
- `Tx` and `LedgerObject` read the post-quantum types typed (above): code
  that matched `Tx::Other` / `LedgerObject::Other` for them must match the
  new variants (both enums are `#[non_exhaustive]`).
- `autofill` fills a `SetManifest` in to its canonical form: the fee at
  the voted base fee, not scaled by load; the master account's `Sequence`
  (0 without an account, and always 0 on AlphaNet); empty `SigningPubKey`
  and `TxnSignature`; and no `LastLedgerSequence`. It used to add a
  `LastLedgerSequence` and an open-ledger fee, which `xrpld` refuses
  (`temMALFORMED`, `telMANIFEST_FEE_MISMATCH`).
- `submit_and_wait` takes a `SetManifest`, which carries no
  `LastLedgerSequence`: it waits `LAST_LEDGER_OFFSET` ledgers and then says
  the outcome is unknown (`OutcomeUnknown`), never expired.
- `hashes::hash_signed_tx` (and `hash_signed_tx_blob`) hash a `SetManifest`,
  whose envelope no key signs, as they hash a pseudo-transaction.
- `wallet::collect_signers` refuses a signer by account reference, whose key
  it cannot check, naming `collect_signers_with_keys` (it failed with an
  invalid key length before).

### Fixed
- **A path step may name an MPT and its issuer.** The codec refused such a step
  (type `0x60`), which rippled reads and writes, so a payment with one could be
  neither read nor signed. Reading takes any issuer there, as rippled's binary
  reader does; writing takes only the MPT's own, as rippled's JSON does.
- **An unknown 33-byte key is `CoreError::UnknownKeyType`**, not "invalid
  key length: expected 33 bytes, got 33". A 33-byte key whose first byte
  names no key type (not `02`, `03`, `ED`, or `F5` with `slhdsa`) used to
  fall to the secp256k1 code, whose length check then failed with that
  message; `verify_signing_data` and `secp256k1::verify` now say which
  byte it was and which first bytes 33-byte keys have, and with `pq` name a
  33-byte `F2` key as a UOV validator reference. Other lengths are still
  `InvalidKeyLength`.
- **`ConfidentialOutstandingAmount` is read and written in base 10, as
  rippled does.** rippled 3.5.0 flags five UInt64 fields `kSmdBaseTen`
  (`sfields.macro:157-165`): its JSON writes them as decimal strings and
  reads them back as decimal. The codec's list had the four MPT amount
  fields (`MaximumAmount`, `OutstandingAmount`, `MPTAmount`,
  `LockedAmount`) but not `ConfidentialOutstandingAmount` (nth 32, new in
  3.5.0 for confidential MPTs), so the codec encoded "100" there as hex
  0x100 (256, not 100), and decoded the field's bytes to a hex string where
  rippled's JSON has a decimal one. Only an `MPTokenIssuance` carries this
  field, and only under the ConfidentialTransfer amendment, which is not
  enabled on mainnet. A new test checks every UInt64 in the definitions
  against the base-10 list both ways, and the list's doc says how to
  re-check it when the definitions move to a new rippled release. Found
  while moving our validator engine onto this codec.
- **Under AlphaNet's numbering, `VoteLockedAmount` is read and written in
  base 10, as AlphaNet's `xrpld` does.** Each `Definitions` now holds its
  own list of UInt64 fields in base 10 (`Definitions::uint64_base_ten`)
  instead of one list for all. AlphaNet's build (the `alphanet` compose
  `f55c277147`, whose tree is `3d9b1abff8`'s) flags `VoteLockedAmount`
  (UInt64 253, ConfidentialVoting) `kSmdBaseTen` besides rippled 3.5.0's
  five (`sfields.macro:501`), so under `Definitions::alphanet()` the codec
  encoded "100" there as 0x100 and decoded the field to hex. AlphaNet's
  other UInt64s of its own (`BallotWeight`, `Strike`, `Shares`, the
  liquidity fields) are hex there and stay hex; `xrplf/alphanet-uov-falcon`
  @`8b755aec22` alone flags just the five (`sfields.macro:155-163`).
  `from_server_definitions` gives an answer of the AlphaNet profile
  AlphaNet's list and any other rippled 3.5.0's five; `for_network` keeps
  the list. The develop and `xrplf/uov` definitions have no such field and
  are unchanged. The base-10 test now checks every UInt64 of each bundled
  set both ways.
- **0.9.2 merged into the post-quantum branch (2026-12-09).** 0.9.2
  released for 0.9.x the `ConfidentialOutstandingAmount` fix above, which
  this branch has with a list of base-10 fields per numbering (its code here
  is this branch's). From 0.9.2 the branch also takes `sha2` 0.11, `hmac`
  0.13, `ripemd` 0.2 and `rand` 0.10 (`halcyon-xrpl-uov` hashes with the
  workspace's `sha2` too, and so do `halcyon-xrpl-falcon`'s tests), core's
  tests without `std`, and the doc examples and docs for every feature set
  (see [v0.9.2] below). What the merge needed besides: two ML-DSA-44 tests
  draw their random bytes through `rand` 0.10's `Rng` (it was `RngCore`);
  the NIST HashML-DSA test hashes SHA-3 through `sha3`'s own `Digest` (`sha3`
  0.10 is on `digest` 0.10, `sha2` 0.11 on 0.11); the `no_std` allowance for
  broken doc links, which this branch and 0.9.2 each added, is there once;
  and four of this branch's test files (`numbering_profiles`,
  `post_quantum_models`, `quantum_definitions`, `witness_separation`) say
  they need `std`, as 0.9.2 marked main's, so core's tests build and pass
  without `std` here too.
- **0.9.1 merged into the post-quantum branch (2026-12-09).** 0.9.1 released
  for 0.9.x the two fixes below that this branch made first (its code here
  is this branch's, which covers the post-quantum keys too), and moved
  `serde_json` to 1.0.157 in the lockfiles (see [v0.9.1] below).
- **0.9.0 merged into the post-quantum branch (2026-12-09).** Everything in
  [v0.9.0] below now holds with the `pq` and `falcon` features too; above
  all, a multi-signed `BatchSigner` carries no `SigningPubKey`, where this
  branch wrote `""`, which `xrpld` refuses with `temBAD_SIGNATURE` once
  `fixCleanup3_5_0` is enabled. Proven against `xrplf/quantum` @`ab285170bf`
  with the amendment on: a `Batch` with a multi-signed `BatchSigner` of
  each key type (secp256k1, Ed25519, ML-DSA-44 by key and by `F1`
  reference; UOV and Falcon-512 on AlphaNet's code) applied, the old form
  refused, and the same for a multi-signed `SponsorSignature`. The develop
  definitions are 3.5.0's with the post-quantum items added. See
  `docs/post-quantum/sdk-090-merge-2026-12-09.md`.
- **`autofill` gives a `Batch`'s inner transactions the `NetworkID`** on a
  network whose ID is above 1024 (AlphaNet's 24100, or any other), as it
  gives the outer one, and none on a network of 1024 or less. `xrpld`
  preflights each inner transaction as a transaction of its own
  (`Batch.cpp:454-463` at `xrplf/quantum` @`ab285170bf`, `:400-409` at
  AlphaNet's `8b755aec22`), and its network rule (`preflight0`,
  `Transactor.cpp:77-99` in both) refuses a batch whose inner transactions
  lack the network's ID (`telREQUIRES_NETWORK_ID` inside), carry another
  network's (`telWRONG_NETWORK`), or carry any on a network of 1024 or less
  (`telNETWORK_ID_MAKES_TX_NON_CANONICAL`): `temINVALID_INNER_BATCH`.
  `autofill` set it on the outer one only, so a batch it filled was refused
  on AlphaNet unless the caller set the inner ones by hand.
  `autofill_batch` does the same from the outer `NetworkID`; an inner
  transaction's own `NetworkID` is kept. The same gap was in 0.9.0's
  `autofill`, for any network above 1024; 0.9.1 fixed it there. Proven
  live, network 1025, 1024 and 24100: see
  `docs/post-quantum/sdk-batch-networkid-2026-12-09.md`.
- **Signing refuses a weak Ed25519 key.** Every signing function (single,
  multi, `Batch`, sponsor, counterparty, payment-channel claim, manifest;
  sync and async) refuses a `SigningKey` whose public key is a weak Ed25519
  key (`ed25519::is_weak_public_key`: a point of small order, or a `y` that
  is not reduced), with `SigningKeyFailed`. Anyone can make a signature
  that verifies for such a key (for the identity point, R = the base point
  and S = 1 verify for every message), and `rippled` 3.5.0 refuses it once
  `fixCleanup3_5_0` is enabled (`temBAD_SIGNATURE`). 0.9.0 refused it when
  verifying, and a key derived from a seed is never weak, but a
  `SigningKey` of one's own that reported one was signed for by the
  synchronous functions. The same gap was in 0.9.0; 0.9.1 fixed it there.
  Proven live with the amendment on and off, with a multi-signed `LoanSet`
  `CounterpartySignature` in the old form beside it: see the same file.
- `ledger::verify_ledger_response` reads API version 1's binary `ledger`
  answer (the metadata in `meta`, as hex), and says, when a transaction has
  no binary metadata, that the ledger was not asked for with `binary`. It
  read version 2's `meta_blob` only.
- `cargo doc` without `std` (`--no-default-features`, with or without `pq`)
  is clean: links from the always-built docs to `std`-only items no longer
  fail it.
- `manifest::manifest_key_name` names a UOV key form by its `F2`
  reference without the `pq` feature too (it only hashes), so
  `set_manifest_account`, `SetManifest::envelope` and its checks give a UOV
  master's account in every build. Without `pq` it returned the key form,
  and the account of that.

## [v0.9.2] (2026-12-09)

One fix, for confidential MPTs; everything else in this release changes
nothing for anyone using the SDK. The codec now reads and writes
`ConfidentialOutstandingAmount` in base 10, as `rippled` 3.5.0 does: 0.9.1
encoded a JSON `"100"` there as 256 (hex 0x100), and decoded the field to a
hex string where `rippled`'s JSON has a decimal one. Only the
`MPTokenIssuance` ledger entry carries the field (no transaction does), and
only under the ConfidentialTransfer amendment, which is not enabled on
mainnet, so this matters only to code that encodes or decodes such an entry
in binary (`ledger_entry` or `ledger_data` with `binary: true`, say);
signing never meets the field.

The rest is inside the crates: `halcyon-xrpl-core` hashes with `sha2` 0.11,
`hmac` 0.13 and `ripemd` 0.2 and takes new seeds' random bytes through
`rand` 0.10, with every hash, key and address byte for byte the same and
every seed still from the operating system's random source; its tests now
build and pass without `std`; every doc example and the docs build with
every feature set, and CI checks each one; and the lockfile takes `zeroize`
1.9.2 and `clap` 4.6.10. One thing gets simpler: a `wasm32` build no longer
needs `--cfg getrandom_backend="wasm_js"` for the SDK. Code that builds
against 0.9.1 builds against 0.9.2 (checked with cargo-semver-checks), and
every feature keeps its name. Update with `cargo update`.

### Changed
- **`halcyon-xrpl-core` hashes with `sha2` 0.11, `hmac` 0.13 and `ripemd`
  0.2** (from 0.10, 0.12 and 0.1), the current RustCrypto releases, all
  three on `digest` 0.11, which `k256` 0.14 and `ed25519-dalek` 3 already
  use: the crate no longer builds two versions of SHA-2, HMAC and `digest`
  side by side. Nothing changes for anyone using the SDK. These crates are
  internal (no type of theirs is part of the API), every hash comes out
  byte for byte the same, and Rust 1.88, which the crates already require,
  is still enough (`sha2` 0.11.3 needs exactly that). They compute every
  hash the SDK makes: address and seed checksums (double SHA-256), account
  IDs (RIPEMD-160 of SHA-256), keys from a seed (SHA-512Half), BIP-39 seeds
  (PBKDF2-HMAC-SHA512), BIP-32 keys (HMAC-SHA512), and transaction IDs,
  signing hashes and ledger hashes (SHA-512Half). Each has a known-answer
  test, and all pass unchanged: `rippled`'s `wallet_propose` keys and
  addresses for 23 seeds of both key types, `rippled`'s signed transactions
  (signed again byte for byte, and verified), xrpl.js's ripple-keypairs
  fixtures, the BIP-39 (Trezor) and BIP-32 reference vectors, the IDs of
  186 real transactions, the hashes of mainnet ledger 107852951 and
  XRPLF's codec fixtures. The lockfiles take `sha2` 0.11.3, the current
  release (0.11.2 is yanked), for `k256` and `ed25519-dalek` too.
  `hmac` 0.13 moved `new_from_slice` to its `KeyInit` trait, the one code
  change.
- **`halcyon-xrpl-core` uses `rand` 0.10** (from 0.9) for the random bytes
  of a new seed or BIP-39 phrase. They still come straight from the
  operating system's random source through `getrandom`, never from a
  user-space generator (`rand` 0.10 renamed `OsRng`, the generator the
  crate uses, to `SysRng`), and from WebCrypto in the browser, as before.
  Nothing changes for anyone using the SDK: `rand` is internal (no type of
  its is part of the API), and every feature keeps its name. One thing gets
  simpler for a `wasm32` build: the `wasm` feature no longer pulls in
  `getrandom` 0.3, whose JavaScript backend needed
  `--cfg getrandom_backend="wasm_js"` in `RUSTFLAGS`. `rand` 0.10 draws on
  `getrandom` 0.4, which the `wasm` feature already set up for `k256` and
  which needs no flag. A project that sets the flag for the SDK's sake can
  drop it (leaving it in is harmless), and this repository's
  `.cargo/config.toml`, which set it here, is gone. `getrandom_03`, the
  feature the old optional dependency made, stays (and `wasm` still turns
  it on), but enables nothing. The lockfiles take `rand` 0.10.5, the
  current release.
- **Each crate requires 0.9.2 of the others** (it was 0.9.1), so a 0.9.2
  crate never pairs with a 0.9.1 one: the base-10 fix and the new hashing
  and random-number crates are in `halcyon-xrpl-core`, and the client, the
  SDK and the CLI get them.
- **The lockfile takes `zeroize` 1.9.2 and `clap` 4.6.10** (from 1.9.1 and
  4.6.7), patch releases: `zeroize` 1.9.2 wipes slices faster, and `clap`
  (which only `hxrpl` uses) parses arguments with less overhead.
  `cargo install halcyon-xrpl-cli --locked` builds with them; a project that
  depends on the SDK resolves both itself.

### Fixed
- **`ConfidentialOutstandingAmount` is read and written in base 10, as
  rippled does.** rippled 3.5.0 flags five UInt64 fields `kSmdBaseTen`
  (`sfields.macro:157-165`): its JSON writes them as decimal strings and
  reads them back as decimal. The codec's list had the four MPT amount
  fields (`MaximumAmount`, `OutstandingAmount`, `MPTAmount`,
  `LockedAmount`) but not `ConfidentialOutstandingAmount` (nth 32, new in
  3.5.0 for confidential MPTs), so the codec encoded "100" there as hex
  0x100 (256, not 100), and decoded the field's bytes to a hex string where
  rippled's JSON has a decimal one. Only an `MPTokenIssuance` carries this
  field, and only under the ConfidentialTransfer amendment, which is not
  enabled on mainnet. A new test checks every UInt64 in the definitions
  against the base-10 list both ways, and the list's doc says how to
  re-check it when the definitions move to a new rippled release. Found
  while moving our validator engine onto this codec.
- **Every doc example compiles with every feature set.** Fourteen examples
  use a transport that exists only with a feature (`XrplHttpClient`, the
  faucet and `BlockingClient` need `http`; `XrplWsClient` needs `ws`)
  without saying so, so `cargo test` with `--no-default-features`,
  `--features http` alone or `--features ws` alone failed to compile them
  (`unresolved import xrpl_client::XrplHttpClient`), although every unit and
  integration test passed. In `halcyon-xrpl-client`: the crate docs' three
  (Clio requests, the order book, WebSocket subscriptions),
  `DEFAULT_MAX_FEE_DROPS`, `Transport::max_fee_drops` and the `Client`
  trait's (which needs both). In `halcyon-xrpl-sdk`: the crate docs' seven
  (the quick start, Batch, lending, querying, simulate, streaming, the
  blocking client) and `sign_and_submit`'s. Each now names its feature on a
  hidden line (`# #[cfg(feature = "http")]`), so it is compiled and run
  exactly as before when the feature is on, and compiles to nothing when it
  is off. With the default features, all 1,094 doc tests pass as before; with
  each smaller feature set, the client's tests (303, 389 and 343) and the
  SDK's (57, 58 and 57) now all pass, where 1 to 8 failed in each.
- **The docs build warning-free with every feature set.**
  `RUSTDOCFLAGS="-D warnings" cargo doc -p halcyon-xrpl-core --no-default-features`
  stopped at 43 links that the crate docs and the `transaction`, `types` and
  `utils` module docs make to what only a `std` build has (`codec`, `hashes`,
  `LedgerObject`, `transaction::models`, `utils::xrp_to_drops`, …); the
  client's and the SDK's docs without `http` or `ws` stopped the same way,
  at 2 to 9 links to the transports left out. A build without those
  features now allows that one lint (`rustdoc::broken_intra_doc_links`), and
  the names show as plain text there, as they should: the items do not
  exist in that build. Nothing goes unchecked: every link is still checked
  with all features on (CI's Docs job, also built as docs.rs builds it), and
  that build has every item a smaller one has. The docs on docs.rs are
  unchanged.
- **`halcyon-xrpl-core`'s tests build and pass without `std`.**
  `cargo test -p halcyon-xrpl-core --no-default-features` did not compile
  (47 errors in the unit tests alone, more in the integration tests), and
  15 doc examples failed: tests and examples that use what only a `std`
  build has (`Seed::generate`, `rand`, the codec, signing a JSON
  transaction, the typed transactions and ledger entries, `std::time`), and
  tests that call `to_string` without the import a `no_std` build needs.
  Each test that needs `std` now has `#[cfg(feature = "std")]` (the five
  integration test files that need it, `#![cfg(feature = "std")]`), each
  such doc example is wrapped in a hidden `# #[cfg(feature = "std")] {` …
  `# }`, and the tests that need only `to_string` import `ToString` from
  `alloc`. Without `std`, 68 unit tests, the 2 key-backup tests and 145 doc
  examples now run and pass, among them the known-answer tests for keys,
  addresses and signatures (`rippled`'s `wallet_propose` keys and
  addresses for 23 seeds, xrpl.js's ripple-keypairs fixtures, the BIP-39
  and BIP-32 reference vectors). With `std` (the default) every test runs
  as before: 222 unit, 22 integration and 683 doc tests. Only test code
  and hidden doc lines change, so nothing changes for anyone using the SDK,
  and the docs read the same. CI's **Feature tests** job now runs core's
  tests without `std` too, and CONTRIBUTING.md says how to mark a test or
  example that needs `std`.

### Docs and project
- **CI tests and documents every feature set**, so neither of the above can
  come back. **Feature tests** runs the client's and the SDK's unit,
  integration and doc tests with no transport, `http` only and `ws` only (the
  feature sets the Features job already lints). **Docs (feature sets)**
  builds core's docs without `std`, and the client's and the SDK's with
  those three feature sets, with `-D warnings`. Both run beside the other
  jobs.
- CONTRIBUTING.md says how a doc example names the feature it needs (a
  hidden `#[cfg(feature = …)]` line), and how to run the two checks locally.

## [v0.9.1] (2026-12-09)

Two fixes for 0.9.0, and `serde_json` 1.0.157 in the lockfiles. On a
network whose ID is above 1024 (a sidechain, a private network), a `Batch`
that `autofill` filled was refused, `temINVALID_INNER_BATCH`, because its
inner transactions lacked the `NetworkID`: they now get it. And every signing
function now refuses a weak Ed25519 key, as `rippled` 3.5.0 does once
`fixCleanup3_5_0` is enabled. Nothing changes on mainnet, Testnet or
Devnet. Code that builds against 0.9.0 builds against 0.9.1 (checked with
cargo-semver-checks). Update with `cargo update`.

### Fixed
- **`autofill` gives a `Batch`'s inner transactions the `NetworkID`** on a
  network whose ID is above 1024, as it gives the outer one, and none on a
  network of 1024 or less (mainnet, Testnet, Devnet). `rippled` preflights
  each inner transaction as a transaction of its own (`Batch.cpp:427-436` at
  3.5.0), and its network rule (`preflight0`, `Transactor.cpp:76-98`)
  refuses a batch whose inner transactions lack the network's ID
  (`telREQUIRES_NETWORK_ID` inside), carry another network's
  (`telWRONG_NETWORK`), or carry any on a network of 1024 or less
  (`telNETWORK_ID_MAKES_TX_NON_CANONICAL`): `temINVALID_INNER_BATCH`.
  0.9.0's `autofill` set it on the outer transaction only, so on any network
  above 1024 a batch it filled was refused unless the caller set the inner
  ones by hand. `autofill_batch` does the same from the outer `NetworkID`;
  an inner transaction's own `NetworkID` is kept. Nothing changes on a
  network of 1024 or less. Proven against a standalone `xrpld` (3.5.0's
  `Batch` and network rules) on 2026-12-09: on network 1025 the batch 0.9.0's
  `autofill` filled was refused, `temINVALID_INNER_BATCH`, and the same kind
  of batch filled by this one was applied, both inner payments with it; on
  network 0 both were applied, with no `NetworkID` anywhere.
- **Signing refuses a weak Ed25519 key.** Every signing function (single,
  multi, `Batch`, counterparty, payment-channel claim; sync and async)
  refuses a `SigningKey` whose public key is a weak Ed25519 key
  (`ed25519::is_weak_public_key`: a point of small order, or a `y` that is
  not reduced), with `SigningKeyFailed`. Anyone can make a signature that
  verifies for such a key (for the identity point, R = the base point and
  S = 1 verify for every message), and `rippled` 3.5.0 refuses it once
  `fixCleanup3_5_0` is enabled (`temBAD_SIGNATURE`). 0.9.0 refused it when
  verifying, and a key derived from a seed is never weak, but a `SigningKey`
  of one's own (a remote signer, a hardware key) that reported one was
  signed for by the synchronous functions.

### Security
- **The lockfiles move `serde_json` to 1.0.157 for three advisories
  published 2026-12-06,
  [RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650.html),
  [RUSTSEC-2026-0649](https://rustsec.org/advisories/RUSTSEC-2026-0649.html)
  and [RUSTSEC-2026-0659](https://rustsec.org/advisories/RUSTSEC-2026-0659.html),
  and `serde` to 1.0.230 (1.0.229 is yanked).** The SDK is not affected
  by itself: two of them need `serde_json`'s `raw_value` feature, which
  nothing in the SDK enables, and the third needs a map with `bool` keys,
  which the SDK does not have. An application where another crate enables
  `raw_value` parses server responses with the vulnerable code, though, so
  update it there too: `cargo update -p serde_json`. SECURITY.md has the
  details. `cargo install halcyon-xrpl-cli --locked` builds with the fixed
  versions.

### Changed
- **Each crate requires 0.9.1 of the others** (it was 0.9.0), so a 0.9.1
  crate is never paired with a 0.9.0 one: the `Batch` fix is in
  `halcyon-xrpl-client`, the weak-key refusal in `halcyon-xrpl-core`, and
  the SDK and the CLI get both.

## [v0.9.0] (2026-12-05)

`rippled` 3.5.0. The codec, the typed transactions and the typed ledger
entries follow 3.5.0's definitions, and the SDK follows the 3.5.0 rules a
client meets: what transactions cost, which keys and signer objects the
`fixCleanup3_5_0` amendment refuses, and paged `account_currencies` and
`noripple_check`. One fix matters now: a multi-signed `BatchSigner` no longer
carries an empty `SigningPubKey`, which `rippled` refuses once
`fixCleanup3_5_0` is enabled (it is on Devnet). Three changes break the API
(below), so update the requirement to `"0.9"`.

### Security
- **[RUSTSEC-2026-0620](https://rustsec.org/advisories/RUSTSEC-2026-0620.html)
  (`curve25519-dalek`):** `ed25519-dalek` 3 on `curve25519-dalek` 5.1.0. The
  advisory's AVX-512 bug reached 0.8.x only when built with a nightly
  compiler on a CPU with AVX-512 IFMA, where Ed25519 verification could
  report a valid signature under an attacker-chosen key as invalid (see
  SECURITY.md). Signatures are unchanged.

### Fixed
- **A multi-signed `BatchSigner` leaves `SigningPubKey` out.**
  `batch::multisigned_batch_signer` wrote it as `""`; under
  `fixCleanup3_5_0`, `rippled` refuses that (`temBAD_SIGNATURE`) for a
  `BatchSigner`, `SponsorSignature` or `CounterpartySignature` with
  `Signers`, and every version accepts the field left out. On Devnet
  (`rippled` 3.5.0-rc6, amendment enabled), on 2026-12-05, a two-account
  `Batch` whose second account approved through its signer list was refused
  with the empty field and applied without it (both inner transactions
  `tesSUCCESS`); on Testnet (3.5.0-rc6, amendment not enabled, as on
  mainnet), the form without it applied too. A `BatchSigner` read with an
  empty one keeps it, so a recorded batch keeps its bytes and ID, and
  `verify_batch_signers` checks the signatures of both forms (it applies no
  amendment rules). The SDK's multi-signed `CounterpartySignature` never had
  the field.
- **A failed `autofill` of a `Batch` leaves it as it was.** An error while
  numbering its inner transactions or pricing it (now also: no gas price
  for an inner `EscrowFinish` with `Gas`) left the outer fields and some
  inner `Sequence`s filled in.
- **An end-of-object marker in a top-level object is refused**, last byte
  included, as `rippled` 3.5.0 refuses it. 3.4.1 read one as the last byte,
  and so did the decoder.

### Added
- **`rippled` 3.5.0's definitions** (hash `E4538EC5…`): the transaction types
  `TransactionProposalCreate` and `TransactionProposalCancel` (the `Cosign`
  amendment), `ConfidentialMPTHolderKeyUpdate` and
  `ConfidentialMPTMirrorUpdate` (`ConfidentialMPTKeyRotation`); the
  `TransactionProposal` ledger entry; 19 fields, among them `Bytecode`, `Gas`,
  `GasLimit`, `GasPrice` and `BytecodeSizeLimit` (`SmartEscrow`),
  `AssetsDeployed` and `YieldUnrealized` on `Vault`, `DomainID` on
  `LoanBrokerSet` and `LoanBroker` (`LendingProtocolV1_2`); the flags
  `tfLoanBrokerPrivate` / `lsfLoanBrokerPrivate`, `tfHolderKeyRotation`,
  `tfHolderKeyRecovery` and `tfCancelRecovery`; and 8 result codes
  (`tecOUT_OF_GAS`, `terTICKET_RESERVED`, …). These amendments are not
  supported by `rippled` 3.5.0, so no network can enable them with it; the
  SDK encodes and signs them as 3.5.0 does. `rippled` 3.5.0 signed an
  example of each of the 83 non-pseudo transaction types (offline `sign`),
  and each encodes to its exact `tx_blob`.
- **`hashes::keylet::transaction_proposal(target, ticket_sequence)`**: the ID
  of a `TransactionProposal`.
- **3.5.0's transaction costs.** An `EscrowCreate` with a `Bytecode` of *n*
  bytes costs 9 more base fees and 5 × *n* drops; an `EscrowFinish` with
  `Gas` (a number or a decimal string) costs its allowance at the ledger's
  gas price (millionths of a drop per unit), rounded up; `ConfidentialMPTHolderKeyUpdate` and
  `ConfidentialMPTMirrorUpdate` cost 9 more base fees, like the other
  Confidential MPT types. `TransactionCost` gains `extra_drops`, `gas` and
  `gas_drops(gas_price)`, and autofill prices both, scaling the drops as it
  scales a base fee and reading the gas price from `server_state`. Without
  a gas price (no network has `SmartEscrow`), autofill refuses to price
  `Gas` instead of underpricing it.
- **`crypto::ed25519::is_weak_public_key`**: the keys `rippled` 3.5.0 refuses
  once `fixCleanup3_5_0` is enabled (`isWeakEd25519Key`: ten small-order
  encodings, and any `y` that is not reduced). Ed25519 verification, and so
  `verify_transaction`, refuses them. Keys derived from a seed are never weak.
- **`account_currencies` and `noripple_check` take `limit` and `marker`**,
  and their results carry them: `rippled` 3.5.0 pages both (at most 10,000
  owner directory entries a page). `Client::account_currencies` follows the
  pages on the first answer's ledger and returns their currencies merged,
  sorted and without repeats; older servers answer in one page, as before.
- **`gas_limit`, `bytecode_size_limit` and `gas_price`** on `server_info`'s
  and `server_state`'s validated ledger, the ledger stream and validations
  (fee votes): what 3.5.0 reports once `SmartEscrow` is enabled.

### Changed (breaking)
- **`TransactionCost` is `#[non_exhaustive]`**, with the new `extra_drops`
  and `gas`: build one with `TransactionCost::new(base_fees, owner_reserves)`
  (and `with_extra_drops`, `with_gas`) instead of a struct literal. `drops()`
  includes `extra_drops`; add `gas_drops(gas_price)` when `gas` is not 0.
- **`BatchSigner.signing_pub_key` is `Option<String>`** (was `String`):
  `None` for a multi-signed one, which leaves the field out (above);
  `BatchSigner::new` sets it.
- **`LoanBroker.flags` is `LoanBrokerFlags`** (was `u32`), and
  `LoanBrokerSet`'s flags type is `LoanBrokerSetFlags` (was
  `UniversalFlags`): 3.5.0 defines the first loan broker flag.
  `u32::from(flags)` gives the number.

### Changed
- `EscrowCreate`'s fields are in 3.5.0's order (`DestinationTag` after
  `Destination`), so its JSON lists them in that order; its bytes are the
  same.
- `rippled` 3.5.0 reads RFC 1751 words containing `YOU` as written, as this
  SDK always has; the key backup test now records both versions' answers.
- `docs/PARITY.md` is now against 3.5.0. Every `simulate` table recorded on
  3.4.1 was re-run on 3.5.0 (same answers, but for the end-of-object marker
  above). Corrected: `rippled` reads a token value of 2^63 to 2^64 - 1
  wrapped to a negative value (XRPLF/rippled#8188), where the parity report
  said it refused it; the SDK writes the value given. New: `rippled`'s
  `sign` and `submit` checks the SDK does not repeat (array element names,
  empty path steps, memo characters), and path steps naming `ACCOUNT_ZERO`.

## [v0.8.3] (2026-11-24)

Lending (XLS-66) and vaults (XLS-65): the counterparty's signature on a
`LoanSet`, and a cookbook recipe for each; and, in the lockfile, `url` 2.5.9
for a new advisory and `crypto-bigint` 0.7.11 in place of a yanked 0.7.6.
Code that builds against 0.8.2 builds against 0.8.3
(checked with cargo-semver-checks); one behaviour changes
(`verify_transaction`, below). Update with `cargo update`.

### Added
- **`transaction::loan`: the counterparty's signature on a `LoanSet`.** A
  loan needs the borrower's and the loan broker owner's signatures in one
  transaction: one sends it, the other approves it with a
  `CounterpartySignature`. `sign_as_counterparty` (and `_async` for a remote
  key) adds a single signature; for a counterparty with a signer list, each
  member signs with `sign_for_counterparty` and `add_counterparty_signers`
  puts their signatures in the order `rippled` requires.
  `verify_counterparty_signature` checks one offline, and
  `counterparty_signing_data` / `counterparty_multisigning_data` give the
  bytes to hand a remote signer. The signing functions refuse a `LoanSet`
  whose `SigningPubKey`, `Fee` or `Sequence` is not set yet, since the
  counterparty signs them, and a `Batch` inner `LoanSet`, whose counterparty
  approves with a `BatchSigner` instead.
  - **Signing rules (`SigningRules`).** Since the `fixCleanup3_4_0`
    amendment the counterparty signs with its own prefixes (`"CPT\0"`,
    `"CPM\0"`), so a signature cannot move between roles; before it, with
    the sender's. `SigningRules::Current` (the default) is right for
    Mainnet, Testnet and Devnet, which all have the amendment.
  - Checked against a sample of 60 `LoanSet`s applied on Devnet, each with a
    counterparty signature (59 single, 1 multi-signed): each verifies, none
    under the old rules.
- **`Wallet::sign_as_counterparty` and `Wallet::sign_for_counterparty`**,
  and `xrpl_sdk::loan`.
- **`Client::counterparty_signing_rules`**: which rules a network follows,
  read from its validated ledger's `Amendments` entry, which every server
  serves (Clio answers `feature` with `badFeature` for an amendment newer
  than its release, even an enabled one: `fixCleanup3_4_0` on Clio 2.8.0).
- **`hashes::amendment_id`**: an amendment's ID from its name, as the
  `Amendments` entry and validators' votes list it.
- **Cookbook: `vault` and `lending`**, on Devnet. `vault`: a deposit for
  shares, a withdrawal by amount, a redemption of every share, the vault
  deleted. `lending`: a closed-ended vault and a loan broker, a `LoanSet` the
  broker's owner co-signs, both installments repaid, and everything wound
  down. Since `LendingProtocolV1_1` a new loan broker can be created only on a
  closed-ended vault (`VaultKind` 1, with a `SubscriptionDate` and a
  `RedemptionDate` at least 180 seconds apart); the recipe explains its three
  phases.

### Changed
- **`verify_transaction` also checks a `LoanSet`'s `CounterpartySignature`**,
  under `SigningRules::Current`, as it checks a `Batch`'s `BatchSigners`:
  `rippled` refuses a transaction whose counterparty signature does not
  verify, so `verify_transaction` no longer says it is signed. On a network
  without `fixCleanup3_4_0`, or for a `LoanSet` from before it was enabled,
  check it with `verify_counterparty_signature` and
  `SigningRules::BeforeFixCleanup3_4_0`. A transaction other than a `LoanSet`
  that carries a `CounterpartySignature` is now an error.
- **Each crate requires 0.8.3 of the others** (it was 0.8.2): the SDK's
  `Wallet` and the client's `counterparty_signing_rules` use
  `halcyon-xrpl-core`'s new `transaction::loan`.

### Security
- **The lockfile moves `url` to 2.5.9 for
  [RUSTSEC-2026-0592](https://rustsec.org/advisories/RUSTSEC-2026-0592.html)**
  (published 2026-11-20: a stack overflow in `Url::origin()` on nested
  `blob:` URLs). `url` reaches the SDK only through `reqwest`, the `http`
  feature's transport; the SDK's own code never calls `Url::origin()`. The
  lockfile matters for `cargo install halcyon-xrpl-cli --locked`; a project
  that depends on the SDK resolves `url` itself, and gets the fix with
  `cargo update -p url`. Neither `reqwest` 0.12.28 nor `tower-http` 0.6.11,
  the two crates that use `url`, calls `Url::origin()` either.
- **The lockfile moves `crypto-bigint` to 0.7.11** (from 0.7.6, and
  `ctutils` 0.4.5 to 0.4.8). RustCrypto yanked 0.7.2 to 0.7.8 because 0.7.9
  removed an API ([#1373](https://github.com/RustCrypto/crypto-bigint/pull/1373)),
  not for a security problem: 0.7.6 has the fixes for RUSTSEC-2026-0387.
  0.7.11 adds constant-time fixes for Thumb-1 (Cortex-M0-class ARM) targets.
  A project that adds the SDK today already gets 0.7.11, since Cargo skips
  yanked versions; the tests, signatures included, pass on it.

## [v0.8.2] (2026-10-24)

A security release: secp256k1 keys are derived and signed on RustCrypto's
constant-time fixes for RUSTSEC-2026-0387. Signatures do not change, and
code that builds against 0.8.1 builds against 0.8.2 (checked with
cargo-semver-checks). `halcyon-xrpl-core` now needs Rust 1.88, like the
other crates. Update with `cargo update`.

### Security
- **secp256k1 runs on RustCrypto's constant-time fixes
  ([RUSTSEC-2026-0387](https://rustsec.org/advisories/RUSTSEC-2026-0387.html)).**
  Before 0.7.6, `crypto-bigint` could, depending on the compiler and CPU,
  branch on secret values in operations meant to be constant-time, which can
  leak them through timing (the advisory names subtraction, zero counting,
  division and Montgomery multiplication). 0.8.1 and older derive secp256k1
  keys and sign with `k256` 0.13, whose scalar addition, subtraction and
  negation are `crypto-bigint` 0.5's. The SDK now uses `k256` 0.14 and
  `ecdsa` 0.17, on `crypto-bigint` 0.7.6, which has the fixes. Ed25519, the
  default key type, never used `crypto-bigint`.
  - Signatures do not change: a new test signs each of the 79 transactions
    `rippled` signed and gets `rippled`'s signature, byte for byte.
  - No `k256` type is part of the SDK's API: code that builds against 0.8.1
    builds against 0.8.2.

### Changed
- **`halcyon-xrpl-core` needs Rust 1.88** (was 1.85), as the other crates
  already did: `crypto-bigint` 0.7.6 needs 1.87, and `sha2` 0.11.1, which
  `k256` 0.14 uses, needs 1.88. A security fix is the one reason a patch
  release raises the MSRV (README, "Minimum supported Rust version"). On an
  older Rust, Cargo's MSRV-aware resolver stays on 0.8.1.
- **secp256k1 is faster** with `k256` 0.14: deriving keys from a seed
  114 µs → 57.60 µs, a signature 44.44 µs → 37.52 µs, signing a transaction
  48.84 µs → 42.24 µs ([benchmarks](https://github.com/ilubxrp589/xrpl-sdk/blob/main/docs/BENCHMARKS.md)).
- **Each crate requires 0.8.2 of the others** (it was `0.8`), so the SDK,
  client and CLI cannot resolve to a `halcyon-xrpl-core` without the fix.
- On `wasm32`, the `wasm` feature also turns on the JavaScript backend of
  `getrandom` 0.4, which `k256` 0.14 brings in. (The SDK does not use its
  random numbers: seeds come from the operating system as before.)

### Docs and project
- The recorded `server_info` and `server_state` answers no longer carry the
  recording server's host name and node key: they are replaced, the file
  says which (`"scrubbed"`), and `record_fixtures.py` does it on every
  recording.
- The README's links to the changelog, roadmap, parity, benchmarks and
  cryptography documents, the examples and the CLI work on crates.io. Core,
  client and SDK ship the repository's README, and crates.io resolved its
  relative links from each crate's own directory, where those files are not
  (`crates/xrpl-core/docs/BENCHMARKS.md`). They are now absolute, and CI
  checks every relative README link both ways (`scripts/check_readme_links.py`).
- `SECURITY.md` lists the advisory under "Known advisories", with the
  versions it affects.

## [v0.8.1] (2026-10-23)

An example on every public item, the bugs writing them found, and faster
encoding. Code that builds against 0.8.0 builds against 0.8.1 (checked
with cargo-semver-checks). One behaviour changes, to match `rippled`:
metadata decoded from binary writes `TransactionResult` by name
(`"tesSUCCESS"`), where 0.8.0 wrote its number (`0`).

### Fixed
- **A `Batch` is checked before it is signed.** `Batch::validate` (run by
  `Wallet::sign` and `sign_and_submit`) now refuses what `rippled` refuses
  without looking at the ledger: other than exactly one mode flag, fewer
  than 2 or more than 8 inner transactions, a Batch inside a Batch, an
  inner transaction with both a `Sequence` and a `TicketSequence`, and an
  inner transaction that fails its own checks. (`MIN_INNER_TRANSACTIONS` and
  `MAX_INNER_TRANSACTIONS` were documented but checked nowhere.) What
  autofill fills in is not checked, so `sign_and_submit` still autofills a
  Batch's inner transactions.
- **`TransactionResult` by name, as `rippled` writes it.** Decoding
  metadata gave the result's number (`0`) where `rippled` writes its name
  (`"tesSUCCESS"`), so decoded metadata (`LedgerTransaction::meta_json`, a
  `meta_blob`) did not read as `TransactionMetadata`. The decoder now writes
  the name, and the encoder takes a name as `rippled` does (a `tes` or
  `tec` result: one that fits the byte). New: `transaction_result_code` and
  `transaction_result_name` in `codec::definitions`.
- **`ManifestEvent` keeps the serialized manifest**: `rippled` sends it with
  every `manifestReceived` message (`manifest`, hex), and the type dropped
  it. It is now checked against a real validator's manifest in the message
  shape `rippled` builds.

### Changed
- **Faster encoding of a Payment that carries `DeliverMax`.** Since 0.6 the
  encoder copied the whole transaction to drop or rename `DeliverMax`; it now
  checks it and writes it in place (encoding a mainnet Payment: 4.64 µs →
  3.85 µs). The rules are unchanged: alone it is the `Amount`, beside an
  equal `Amount` it is left out, otherwise it is an error.
- **Faster address decoding:** one allocation instead of growing a buffer
  (decoding a classic address: 476 ns → 372 ns, as fast as xrpl-rust's).

### Docs and project
- **An example on every public item.** Every public type, trait, function,
  method and constant of the three library crates (1,024 items) has an
  example in its own documentation, compiled and run as a test (about 980
  new; the generated `with_…` setters and flag constants are shown by their
  type's example). The transaction models, ledger entries and flags types
  get theirs from the generators. Examples that need a live server compile
  but do not run; every other one asserts what the item does, with values
  from `rippled` (recorded answers, `rippled`'s own tests and source) or the
  repository's test vectors. Writing them found the bugs listed under
  Fixed, and corrected about ten descriptions that disagreed with `rippled`.
- **A weekly check of `rippled`'s definitions** (`.github/workflows/definitions.yml`):
  every Monday it compares the definitions on Devnet, Testnet and mainnet
  with the SDK's, and when a network's `rippled` knows a new transaction
  type, field, ledger entry, result code or flag, opens an issue that lists
  exactly what and how to catch up
  (`crates/xrpl-core/scripts/check_definitions.py`). CI also checks on every
  change that the codec's definitions are the recorded ones.
- Benchmarks re-run for 0.8 ([docs/BENCHMARKS.md](docs/BENCHMARKS.md)).
- Counts corrected: the 0.8.0 documentation said 44 recorded responses and
  2,587 field paths; with `path_find` they are 45 (42 methods) and 2,605.
  TESTING.md lists every CI job and how to re-record the fixtures.

## [v0.8.0] (2026-10-23)

One consistent API, the 1.0 candidate: 0.8 is the one deliberate set of
breaking changes before 1.0. Each change below says how to update.

### Changed (breaking)
- **`rippled`'s API version 2, and typed metadata.** Every request now
  asks for API version 2 (`xrpl_client::API_VERSION`; a request whose
  parameters name `api_version` keeps it), on every transport
  (`Client::raw_request` adds it, so a `Transport` of your own gets it too),
  subscriptions too, and the
  response types follow version 2 only. Every response type was checked
  again against answers recorded in version 2 from `rippled` 3.4.1, Clio and
  Testnet (`crates/xrpl-client/scripts/record_fixtures.py` re-records them).
  What changes:
  - **A transaction with its metadata is one type, `TxResult`**, whichever
    method returns it: `tx`, `transaction_entry`, and each transaction of
    `account_tx`, `nft_history` and an expanded `ledger`
    (`LedgerInfo::transactions` is a list of `LedgerTx`: an ID, or the
    transaction). The transaction is in `tx_json`, with `hash`,
    `ledger_index`, `ledger_hash`, `close_time_iso`, `ctid` and `validated`
    beside it (`tx_blob` and `meta_blob` with `binary: true`);
    `TxResult::transaction()` reads it typed. *Update:*
    `AccountTxEntry` and `TransactionEntryResult` → `TxResult`;
    `tx.tx_fields["Sequence"]` → `tx.transaction()?.common()` (or
    `tx.tx_json`); an `account_tx` entry's `tx` → `tx_json`; a binary
    answer's `meta` → `meta_blob`. A Payment's amount is `DeliverMax` in
    `tx_json` (version 2 writes no `Amount`); the typed models read either.
  - **Metadata is typed: `TransactionMetadata`** (`transaction_result`,
    `transaction_index`, `affected_nodes` as `CreatedNode` / `ModifiedNode`
    / `DeletedNode`, `delivered_amount`, `nftoken_id`, `offer_id`,
    `mpt_issuance_id`, `parent_batch_id`) in `TxResult`, `SimulateResult`
    and transaction stream events. `utils::get_balance_changes`,
    `utils::delivered_amount` and `utils::get_nftoken_id` take it (they took
    JSON), and `get_nftoken_id` returns an `Option` (it cannot fail on typed
    metadata). *Update:* `meta["TransactionResult"]` →
    `meta.transaction_result`; for JSON you hold,
    `serde_json::from_value::<TransactionMetadata>(json)?`.
  - `WsEvent::PathFind` holds a typed `PathFindResult` (it held JSON).
  - Transaction stream events: `TransactionEvent::transaction` →
    `tx_json`, with `hash` beside it.
  - `AccountInfo::signer_lists` is the only place signer lists are
    (`AccountData` no longer has them); `LedgerInfo::ledger_index` is read
    as a number; `ApiVersions` has `first` and `last` as numbers (no `good`);
    `SubmitResult` has `hash` (where `submit_multisigned` writes it) and
    `hash()` finds it either place.
  - `ledger::verify_ledger_response` reads version 2's `meta_blob`, and
    also checks each transaction against the `hash` written beside it.
- **One `Asset` type.** `xrpl_core::types::Asset` (`Xrp`, `Token { currency,
  issuer }`, `Mpt { issuance_id }`), checked when built
  (`Asset::token("USD", issuer)?`, `Asset::mpt(id)?`), written as
  `rippled`'s JSON, ordered as `rippled` orders assets, and read from and
  written as text (`XRP`, `USD.r…`, `MPT:<id>`); `Amount::asset()` gives an
  amount's. It replaces the transaction models' `Asset` (three optional
  strings; `models::Asset` is now this type), `keylet::Issue` and the raw
  JSON that `book_offers`, `amm_info`, `BookOffersRequest`,
  `AmmInfoRequest` and `subscribe_order_book` took (`AmmInfoRequest::by_account`
  for a pool named by its account).
  - **`Client::book_offers(taker_gets, taker_pays)`** now takes what the
    offers give first, as `BookOffersRequest::new` and `rippled` do (it took
    `taker_pays` first, so the two were easy to swap). *Update:* swap the
    arguments when you change them to `Asset`s.
  - Keylets: `keylet::amm(&a, &b)` and `book_base` / `book_directory` take
    `&Asset` and cannot fail; they compute MPT pools and books as `rippled`
    3.4.1 does (MPT AMM IDs checked against `rippled`'s `ledger_entry`), and
    `book_base` / `book_directory` take an optional permissioned-DEX
    `domain`. The bridge keylets take a `models::XChainBridge`.
- **One type for each other idea, too.**
  - `xrpl_client::types::PathStep` is the transaction models' `PathStep`,
    so a path `ripple_path_find` or `path_find` returns goes into
    `Payment::paths` as it is. The client's `AuthAccount` (an auction slot's
    `{"account": …}`) is renamed `AuctionSlotAccount`, so it is not confused
    with the transaction models' `AuthAccount`.
  - `AccountData::balance` is an `Amount` (`Amount::Xrp`, in drops; it was a
    string of drops). *Update:* `balance_drops()` works as before; where you
    parsed `balance`, match `Amount::Xrp(drops)`.
  - `batch::sign_batch_for(batch, batch_signer, signer, key)` names the
    signer-list member that signs (it took it from the key), so a member
    can sign with its regular key, as `sign_for_multisigning` allows.
    *Update:* add the signer's address (`Wallet::sign_batch_for` is
    unchanged).
  - `Wallet::sign_for_multisigning` returns a typed `models::Signer` and
    `wallet::collect_signers` takes them (they were JSON objects).
  - **`LedgerIndex` is passed by value** (it is `Copy`) to every `Client`
    and `BlockingClient` method: `client.account_info(addr,
    LedgerIndex::Validated)`. *Update:* drop the `&`. `LedgerIndex::as_value`
    is renamed `to_value`.
  - **`Client::account_tx(account)`** takes only the account (one page of up
    to 200, newest first) and `account_tx_all(account)` likewise; the five
    positional options (`None, None, Some(50), None, None`) are gone. For
    bounds, order, page size or a marker, send an `AccountTxRequest`:
    *Update:* `client.account_tx(a, None, None, Some(50), None, Some(true))`
    → `client.request(&AccountTxRequest::new(a).with_limit(50u32).with_forward(true))`;
    `account_tx_all(a, Some(min), None)` →
    `client.request_all(AccountTxRequest::new(a).with_ledger_index_min(min))`.
  - **The encoder has no `bool` argument.** `encode_transaction_json(&tx)`
    encodes every field (it was `encode_transaction_json(&tx, false)`); what
    a single signature covers is `encode_for_signing(&tx)`, which, as
    xrpl.js's `encodeForSigning` and as `encode_for_multisigning` already
    did, starts with its prefix (`"STX\0"`). *Update:* `(&tx, false)` →
    `(&tx)`; `encode_transaction_json(&tx, true)` → `encode_for_signing(&tx)`,
    dropping the first four bytes where you added the prefix yourself. The
    wasm export `encode_transaction_for_signing` is now `encode_for_signing`
    and returns the prefix too.
  - **X-addresses decode to an `XAddress`** (`account_id`, `tag`,
    `test_network`; `classic_address()`, `Display` and `FromStr`) instead of
    a tuple. `x_address_to_classic` is removed: *Update:*
    `let (classic, tag, test) = x_address_to_classic(x)?` →
    `let x = decode_x_address(x)?;` then `x.classic_address()`, `x.tag`,
    `x.test_network`.
- **Typed flags.** Each transaction type has its own flags type
  (`PaymentFlags`, `OfferCreateFlags`, …; `UniversalFlags` for types with
  none of their own, each including `FULLY_CANONICAL_SIG` and
  `INNER_BATCH_TXN`), so a flag of one type cannot be set on another:
  `TxModel::with_flags` takes it and `TxModel::flags()` reads it. Each ledger
  entry type with flags has a typed `flags` field (`AccountRootFlags`,
  `RippleStateFlags`, …). A flags type combines with `|`, has `contains`,
  `ALL` and `unknown_bits` (the `xrpl_core::flags::Flags` trait), shows its
  names in `Debug`, and is written as the `u32` `rippled` writes.
  `AccountSet`'s `SetFlag` / `ClearFlag` values are the `AccountSetFlag`
  enum. *Update:* `Payment::TF_PARTIAL_PAYMENT` →
  `PaymentFlags::PARTIAL_PAYMENT` (`u32::from(…)` where a number is needed);
  `AccountSet::ASF_DEFAULT_RIPPLE` → `AccountSetFlag::DefaultRipple`;
  0.7's `AccountRoot::LSF_DEFAULT_RIPPLE` / `ALL_FLAGS` / `has_flag` →
  `AccountRootFlags::DEFAULT_RIPPLE` / `ALL` / `entry.flags.contains(…)`;
  the module constants `TF_FULLY_CANONICAL_SIG` / `TF_INNER_BATCH_TXN` →
  `UniversalFlags::…`.
- **One way to build a transaction: the typed models.** The 28 hand-written
  builders (`transaction::builders`, re-exported as `xrpl_sdk::transactions`,
  with the `Transaction` trait and `TxCommon`) are removed, and so are the
  deprecated `CommonFields` and `TransactionType`. Their checks moved to the
  models: `TxModel::validate()` (and `Tx::validate()`) runs `rippled`'s
  preflight rules that need no ledger for `AccountSet`, the five AMM types,
  `Clawback`, `DelegateSet`, `SignerListSet`, `TrustSet` and
  `NFTokenAcceptOffer`, and `Wallet::sign` / `ToTxJson` run it before
  signing, so a transaction `rippled` would refuse (`tem…`) is refused here
  first, saying why. With typed fields the checks are stricter: `AMMCreate`
  compares the two assets (it compared JSON), and `TrustSet` and `Clawback`
  check the amount's kind. *Update:*
  `Payment::builder(a).destination(d).amount(json!("1000000")).fee("12").build()?`
  becomes `models::Payment::new(a, d, Amount::xrp(1_000_000)?).with_fee(12)`.
- **Room to grow: protocol types are `#[non_exhaustive]`.** The transaction
  models, their nested types (`Memo`, `Signer`, `SignerEntry`, `PathStep`,
  …), `Common`, `Tx`, the ledger entry types and `LedgerObject`, every
  request and every response. A field or type `rippled` adds later is then
  not a breaking change. Fields stay public to read and change; what changes
  is building one with a struct literal outside the crate. *Update:*
  - Requests: `new(required…)` then `with_…` for each optional parameter
    (98 setters): `AccountLinesRequest::new(addr).with_limit(100u32)`
    instead of `AccountLinesRequest { limit: Some(100), ..AccountLinesRequest::new(addr) }`.
    Requests without parameters have `new()` (`FeeRequest::new()` instead
    of `FeeRequest {}`); `TxRequest::by_ctid` looks one up by its CTID.
  - Transactions: `new(required…)` then `with_…` for each optional field
    (179 setters, generated) and, on every type through `TxModel`,
    `with_fee`, `with_sequence`, `with_ticket_sequence`,
    `with_last_ledger_sequence`, `with_flags`, `with_source_tag`,
    `with_network_id`, `with_memo` and `with_delegate`. Or set the public
    fields after `new`, as before.
  - Nested types have constructors: `Memo::text("…")` / `Memo::new()`,
    `SignerEntry::new(account, weight)`, `Signer::new`, `PriceData::new`,
    `AuthAccount::new`, `Permission::new`, `CredentialSpec::new`,
    `BatchSigner::new`, `XChainBridge::new`, `PathStep::account` /
    `currency` / `mpt`.
  - A `match` on `Tx` or `LedgerObject` needs a `_` arm.
- **`Client` is every method on any `Transport`.** A transport implements
  one method, `Transport::send_raw` (object safe: `Arc<dyn Transport>` and
  `Box<dyn Transport>` are clients), plus `max_fee_drops`; `Client` has every
  typed method for any transport, and on native targets each future it
  returns is `Send`, so generic code (`C: Client`) can `tokio::spawn` it.
  *Update:* callers change nothing (`client.raw_request(...)` and every
  method work as before with `use xrpl_client::Client`). A type of your own
  that implemented `Client` now implements `Transport`:
  `fn send_raw<'a>(&'a self, method: &'a str, params: Value) ->
  TransportFuture<'a> { Box::pin(async move { … }) }`. `max_fee_drops` is on
  `Transport` (bring it into scope to call it). Request types must be
  `Send + Sync` (all of this crate's are).
- **One way to sign, too.** `Wallet::sign` (a typed transaction or JSON →
  signed JSON, blob and ID) and `sign_and_submit` cover what four other
  helpers did, so these are removed: `Wallet::sign_transaction(&json)` →
  `wallet.sign(&json)?.tx_json`; `Wallet::sign_and_encode(&json)` →
  `wallet.sign(&json)?.tx_blob`; `submit_transaction(&client, &mut json,
  &wallet)` → `sign_and_submit(&client, &json, &wallet)` (it autofills a
  copy; call `client.autofill(&mut json)` first if you need the filled
  fields); `autofill_and_sign(&client, &mut json, &wallet)` →
  `client.autofill(&mut json).await?` then `wallet.sign(&json)?.tx_blob`.
  `Keypair::sign` and `Keypair::verify`, deprecated since 0.6.0, are removed:
  use `sign_message` / `verify_message` (careful: for secp256k1 the old
  `sign` took a 32-byte hash, `sign_message` hashes the message itself).
- **Features that do something.** `http` and `ws` (both on by default)
  now decide what is built, in `halcyon-xrpl-client` and
  `halcyon-xrpl-sdk`: `http` is `XrplHttpClient`, the faucet and
  `BlockingClient` (`reqwest`); `ws` is `XrplWsClient` (`tokio-tungstenite`).
  Without either, the client is the `Client` trait with every typed request
  and response, for a transport of your own. The SDK has a `wasm` feature
  (it builds for `wasm32-unknown-unknown` now). tokio is no longer built
  with every feature: only what each part uses, and the SDK needs it only
  for its tests and examples. *Update:* `features = ["full"]` → the
  default (`full` is gone); the WebSocket client is now on by default in
  `halcyon-xrpl-client` too (`default-features = false, features = ["http"]`
  to leave it out). The live Testnet tests are no longer a feature:
  `RUSTFLAGS="--cfg xrpl_live_tests" cargo test` runs them (`live-tests`
  is gone).
- **Client errors.**
  - `ClientError::Http(reqwest::Error)` is gone: reqwest is no longer part
    of the public API, so a reqwest upgrade cannot break your code. A
    connection or exchange that fails is `ClientError::Transport { kind,
    message }` (`TransportErrorKind::Connect`, `Request`, `Body`, …; the
    message never holds the URL), and **a timeout is
    `ClientError::Timeout(duration)` on HTTP as on WebSocket** (it was a
    reqwest error). *Update:* match `Transport { .. }` and `Timeout(_)` where
    you matched `Http(_)`.
  - The caller's own mistakes are `ClientError::InvalidRequest` (a
    transaction with no `Account` or that is not an object, a `Batch` without
    its inner transactions, a header HTTP does not allow); they were
    `UnexpectedResponse`, which now means only a server's answer.
  - `ClientError::Json` holds the `serde_json::Error` and shows its message,
    but no longer returns it as `source()`; `ClientError::Core` shows the
    core error as itself. So a chain printed with its sources (`anyhow`'s
    `{:#}`) no longer repeats each message.

### Added
- **Keys that never leave an HSM, a cloud KMS or a hardware wallet can
  sign.** `xrpl_core::crypto::SigningKey` (a key reached synchronously) and
  `AsyncSigningKey` (a remote one; implement it with `async fn`) say what a
  key is: its public key, and how it signs XRPL signing data. `Keypair` and
  `Wallet` implement both, and every signing function takes any key:
  `sign_transaction`, `sign_payment_channel_claim`, the batch signing
  functions, and `sign_and_submit` (code that passes a `Keypair` or a
  `Wallet` is unchanged). New: `sign_transaction_async`,
  `sign_for_multisigning` / `sign_for_multisigning_async` (for an account
  named, so a regular key can sign for its account),
  `sign_batch_async` / `sign_batch_as_async` / `sign_batch_for_async`,
  `sign_payment_channel_claim_async`, and in the SDK `sign` / `sign_async`,
  which return a `SignedTransaction`. A secp256k1 signature
  with a high S (as AWS KMS returns half the time) is turned into the low-S
  form `rippled` requires, and a remote key's signature is checked against
  its public key before it is used, so a key that signs the wrong thing (the
  data where it should sign the digest) is an error
  (`CoreError::SigningKeyFailed`) before anything is submitted.
  `secp256k1::compressed_public_key` turns a KMS's uncompressed key into the
  form the ledger takes, and `AccountId::from_public_key` gives a key's
  address. Example: `remote_signer` (a stand-in signing service).
- `MaybeSend` / `MaybeSync` are in `xrpl_core` (the client re-exports them).
- **`Client::order_book(base, quote, limit)`**: both sides of a book from
  one validated ledger, asks lowest first and bids highest first, as an
  `OrderBook` with `best_ask`, `best_bid`, `spread` and `midpoint` (prices in
  the quote per base, display units; approximations for display, the offers
  themselves exact). `BlockingClient::order_book` too, and
  `Amount::to_f64` (an approximate value for display).
- **Typed `path_find`**: `XrplWsClient::path_find(&PathFindRequest)`
  returns the first answer and a subscription to the updates;
  `path_find_close` ends the search. Answers and updates are
  `PathFindResult` (checked against a search recorded from `rippled`
  3.4.1).

### Changed
- **Licence: Apache-2.0.** The crates are now licensed under the Apache
  License 2.0 (`license = "Apache-2.0"` on crates.io, a standard SPDX
  identifier that licence scanners accept), with a NOTICE that crediting
  James Turner must travel with any redistribution or derived work (section
  4(d)). Each crate carries LICENSE and NOTICE. Releases up to 0.7.0 keep
  their licence (MIT with an attribution clause).

### Fixed
- **`autofill` of a Batch sent with a Ticket** numbered the outer account's
  inner transactions from 1 (the Ticket's `Sequence` is 0), so they failed
  with `tefPAST_SEQ` while the Batch itself succeeded and was charged. They
  now start at the account's next sequence.
- **`verify_transaction` refuses what `rippled` refuses in a multi-signed
  transaction**: the transaction's own `Account` as a signer ("Invalid
  multisigner") and more than 32 signers (they verified). `collect_signers`
  refuses the transaction's own `Account` too. `MAX_MULTISIGNERS` is in
  `xrpl_core::crypto` (the SDK re-exports it).
- The Cloudflare Worker example (`examples/cloudflare-worker`) did not
  build: Cargo took it for a member of the SDK's workspace. It is now its
  own workspace, and CI checks it and the benchmarks on every change.

## [v0.7.0] (2026-10-23)

Complete and professional, with no breaking changes: code that builds
against 0.6 builds against 0.7 (checked with cargo-semver-checks). Open a
wallet from another wallet's backup, sign typed transactions, check a ledger
against its hash, and configure the clients; `autofill` prices every
transaction type as `rippled` does, and wasm waits work outside a browser
window.

### Fixed
- `KeyType::Ed25519`'s documentation called it `rippled`'s default for new
  keys; `wallet_propose` defaults to secp256k1. (`Wallet::generate` and
  xrpl.js default to Ed25519.)
- `WsEvent::Reconnected`'s documentation now says a restored stream's first
  events can arrive just before it. Two WebSocket tests assumed one order of
  events that only Linux happened to give; they failed on macOS and Windows,
  now in CI.
- docs/PARITY.md said the 6 recorded batches with `BatchSigners` were on
  Testnet; they are on Devnet.
- **`BlockingClient` has every `Client` method**, as its documentation
  said: the 18 it lacked (`account_tx`, `account_objects`, `book_offers`,
  `amm_info`, `ledger_entry`, the `_all` variants, …) are added, and a test
  keeps the two in step.
- **`autofill` prices each transaction type as `rippled` does.** It charged
  every type one base fee (the open-ledger fee), so an `AccountDelete` or
  `AMMCreate`, which cost one owner reserve (0.2 XRP on mainnet), was
  refused (`telCAN_NOT_QUEUE`), and `submit_and_wait` resubmitted it until
  it expired; an `EscrowFinish` with a fulfillment and the Confidential MPT
  types were refused the same way. Now the fee is the type's base cost at the
  open-ledger fee: one owner reserve (scaled when the open ledger escalates)
  for `AccountDelete`, `AMMCreate` and `LedgerStateFix`, 32 + *n*/16 extra
  base fees for an *n*-byte fulfillment, 9 extra for Confidential MPT, and for
  a `LoanSet` one per signature its counterparty will add (its signer list's
  size, or one). A `Batch` is priced from each inner transaction's own cost.
  The boundaries are checked with `rippled`'s `simulate`
  (`scripts/probe_cost.py`). The fee cap still applies.
- **wasm: waiting works outside a browser window.** The wait between
  `submit_and_wait`'s and `fund_and_wait`'s polls, and the browser WebSocket
  client's request timeout, set their timer on `window`, which a Web Worker,
  a Service Worker, Node.js and Cloudflare Workers do not have: there they
  waited forever. The timer is now the JavaScript global's `setTimeout`. A
  CI job runs the client's wasm tests in Node.js to keep it so.

### Added
- **Sign typed transactions.** `Wallet::sign(&tx)` takes a typed model
  (`models::Payment`, …), a `models::Tx`, a builder (its `validate` runs
  first) or JSON, and returns a `SignedTransaction`: the signed JSON, the
  blob and the transaction's ID (`hash`), as xrpl.js's `wallet.sign` does.
  `sign_and_submit(&client, &tx, &wallet)` autofills a copy, signs, submits
  and waits for the final outcome. The forms are one trait,
  `transaction::ToTxJson`. The README's quick start and the
  `testnet_quickstart` example now use a typed `Payment`.
- `verify_transaction(&tx)`: whether a signed transaction's signatures
  verify as `rippled` checks them: the single signature, or each
  multi-signer's (in account order), and a `Batch`'s `BatchSigners`. Every
  signed mainnet transaction in the test corpus (179 single, 2 multi-signed)
  and every one `rippled` signed offline (79) verifies; none does with a
  changed field.
- `Client::balances(account, ledger)`: an account's XRP, trust-line
  balances and MPTs as typed `Amount`s, all read from one ledger.
- **HTTP client settings and polite retries.** `XrplHttpClient::builder(url)`
  sets the timeout, connect timeout, headers (a provider's API key; `Debug`
  shows header names, never values), user agent, fee cap and `RetryPolicy`.
  A request is sent again only when the server says it is busy and did not
  take it (HTTP 429 or 503, `rippled`'s `slowDown` or `tooBusy`), waiting
  what `Retry-After` asks (at most 10 s) or 1 s, 2 s; never after a timeout
  or a dropped connection, so a transaction is never sent twice by a retry.
  `XrplHttpClient::new` uses these defaults (two retries). An HTTP error
  status is now `ClientError::HttpStatus { status, retry_after, excerpt }`
  (it was `UnexpectedResponse` text), from the faucet too.
- **WebSocket client settings.** `XrplWsClient::builder(url)` sets the
  request and connect timeouts, the ping interval, the silence limit after
  which a connection is replaced, the per-subscription event buffer and the
  fee cap (they were fixed). `XrplWsClient::connect` keeps the defaults.
- **Read any number of pages.** `Client::pages(request)` streams the
  pages of a paginated request one at a time with no page limit (an
  account's whole history, a list longer than 50 pages), each from the first
  page's ledger; `BlockingClient::pages` is the same as an iterator.
  `request_all` keeps its 50-page limit, and its error now points to
  `pages`.
- **Check a ledger against its hash.** `xrpl_core::ledger`: `LedgerHeader`
  (from bytes or `rippled`'s JSON) and its `hash`, `transaction_tree_hash`
  and `state_tree_hash` (the SHAMap roots), and `verify_ledger_response`.
  `Client::verified_ledger(ledger)` fetches a ledger with its transactions
  and checks that the header hashes to the ledger hash and the transactions
  rebuild the header's transaction tree, so they are exactly that ledger's.
  Checked on mainnet ledger 107852951 (34 transactions): a transaction
  removed, a metadata byte changed or a wrong ledger hash is caught.
- **Ledger entry flags by name.** Each typed ledger entry with flags has
  its `rippled` 3.4.1 flags as constants (`AccountRoot::LSF_DEFAULT_RIPPLE`,
  `RippleState::LSF_LOW_FREEZE`, `Offer::LSF_SELL`, … 51 in all, from
  `server_definitions`' `LEDGER_ENTRY_FLAGS`), `ALL_FLAGS`, and `has_flag`.
  Every flag on the mainnet entries in the test sample is a named one.
- **Standard traits.** `XrplHttpClient` is `Clone` (clones share one
  connection pool). The HTTP, WebSocket (native and wasm) and blocking
  clients are `Debug`, showing the server's host only, never a URL that may
  carry a token. `Subscription::into_stream` gives the events as a
  `futures::Stream`. `Hash128`/`160`/`192`/`256` are `FromStr` (hex),
  `Ord` and `AsRef<[u8]>`. `AccountId` is `Ord` (by its bytes, the order
  `rippled` sorts multi-signers in) and `AsRef<[u8]>`. `KeyType` is
  `Display`, `FromStr`, `Hash` and serde, written as `rippled` writes
  `key_type`. Every public type is `Debug` (the
  `missing_debug_implementations` lint is on), including the 28 transaction
  builders.
- `transaction::cost::transaction_cost`: a transaction's base cost (base
  fees and owner reserves) as `rippled` 3.4.1's `calculateBaseFee` computes
  it, for pricing a transaction offline.
- **Open a wallet from the backup another wallet gave you.**
  - `Wallet::from_mnemonic(phrase)`: a BIP-39 recovery phrase (12 to 24
    words, as Ledger devices and multi-coin wallets show) at
    `m/44'/144'/0'/0/0`, the first XRP account on Ledger and in xrpl.js.
    `Wallet::from_mnemonic_with(phrase, passphrase, &path)` takes a
    passphrase and another path (`DerivationPath::xrp_account(n)`).
  - `Wallet::from_secret_numbers(numbers)`: Xaman's eight blocks of six
    digits (XLS-12), secp256k1 as Xaman makes them;
    `from_secret_numbers_with_type` for Ed25519. A block above 65535 is
    refused (xrpl.js reads 99999 as 0x869F).
  - `Wallet::from_rfc1751(words, key_type)`: the twelve words `rippled`'s
    `wallet_propose` returns as `master_key`.
- In `xrpl_core::crypto`: `mnemonic::Mnemonic` (parse, generate, from
  entropy, `to_seed` with an NFKD passphrase), `hd::DerivationPath` (BIP-32
  secp256k1 derivation), `secret_numbers` and `rfc1751` encoders,
  `Seed::{from,to}_secret_numbers`, `Seed::{from,to}_rfc1751` and
  `Keypair::from_mnemonic`. Errors name a word's or block's position, never
  the word. New `CoreError::InvalidMnemonic` and
  `CoreError::InvalidDerivationPath`.
- Checked against the 24 BIP-39 reference vectors (with their BIP-32 master
  keys), the 17 private BIP-32 reference vectors, xrpl.js's wallet tests and
  `rippled` 3.4.1's `wallet_propose` for 23 seeds with both key types.
  `rippled` writes some RFC 1751 keys it cannot read back (the word `YOU`;
  about one key in 170); this crate reads them.

### Docs and project
- **Every function that can fail says how.** Each public function or method
  returning `Result` (268) has an `# Errors` section naming the errors it
  returns and when; the `rippled` error codes named (`actNotFound`,
  `actMalformed`, `lgrNotFound`, `entryNotFound`) were checked against
  `rippled` 3.4.1. Clippy's `missing_errors_doc` keeps it so.
- ROADMAP.md: the 0.7 section, and the plan for 0.8 (one consistent API) and
  1.0.
- docs.rs labels each feature- or platform-gated item with what it needs
  (`doc_cfg`); CI builds the docs as docs.rs does (nightly, `--cfg docsrs`).
- CONTRIBUTING.md, issue forms (bug, feature; security reports go to the
  private channel) and a pull-request checklist.
- CI: tests on Linux, macOS and Windows; a SemVer check against the latest
  release (`cargo-semver-checks`); a `cargo package` dry run; the live
  Testnet job can fail again (it was `continue-on-error`).
- The request types' `account` fields, and `Signer`, `SignerEntry`,
  `BatchSigner` and `PathStep`'s, had one pasted description ("the account
  that sends the transaction or owns the entry"); each now says what it is.
- CHANGELOG.md follows Keep a Changelog, with the v0.3.0 and v0.2.0
  headings it had lost (their notes ran on under v0.4.0) and compare links.

## [v0.6.0] (2026-10-23)

Security. A full adversarial review of every crate found ways the SDK could
sign something other than what the caller wrote, report a payment that went
through as failed (inviting a second payment), let a server set any fee, and
leak secrets into logs. All are fixed here, each with a test; most are checked
against `rippled` 3.4.1's own answers. **Upgrade from 0.5 and earlier.** The
API changes this needs are listed under "Changed (breaking)"; most code that
compiles against 0.5 needs only a few edits.

### Security
- **The codec no longer changes the transaction you wrote.**
  - A field name `rippled` does not define is now an error
    (`CoreError::UnknownField`); it was dropped from the signed transaction,
    so `"destination_tag"` or `"DestinationTAg"` sent a payment to an
    exchange without its tag. This holds at the top level, inside inner
    objects and as an array element's name. The keys `rippled` adds to its
    responses (`hash`, `meta`, `ledger_index`, …) are still skipped.
  - A UInt8/16/32 value too large for its field is now an error; it was
    wrapped (`DestinationTag` 4294979641 was signed as 12345, `TransferFee`
    65536 as 0). Decimal strings are read as `rippled` reads them; `"0x…"`
    strings, which `rippled` refuses, are refused.
  - A token value with 19 or more digits could be read with the wrong sign
    and magnitude (`"9999999999999999999"` became negative), `""`, `"-"`,
    `"."` and `"e5"` read as zero, and digits past the sixteenth were cut
    instead of rounded. Token values now take `rippled`'s number syntax and
    round as it does (to nearest, ties to even), checked on 26 values and 16
    refusals against `rippled`'s `simulate`; any number of digits is read
    exactly.
  - The builders' common fields wrote `AccountTxnId` (serde PascalCase)
    instead of `AccountTxnID`, which the old codec dropped silently.
- **`autofill` caps the fee.** It signed whatever `open_ledger_fee` the
  server named, so a dishonest server (or a man in the middle on `http://`)
  could make a transaction burn the account's balance. Above the client's
  cap (2 XRP by default, as in xrpl.js; `with_max_fee_drops` on every
  client) it returns `ClientError::FeeTooHigh` and changes nothing.
- **`submit_and_wait` answers only with final outcomes.** It could report a
  transaction that went through as failed or expired, the usual cue to send
  it again: a preliminary `tec` was taken as final; `terQUEUED` was
  resubmitted and the resubmit's `tef` reported as "never reaches a ledger";
  expiry was decided from the open ledger before the transaction was looked
  up. And a validated `tec` came back as `Ok`. Now the transaction ID is
  computed locally; `Ok` means validated `tesSUCCESS`;
  `TransactionClaimed { result: Some(..) }` a validated `tec`;
  `TransactionExpired` only once the `LastLedgerSequence` is validated and
  the server has searched every ledger up to it; and the new
  `ClientError::OutcomeUnknown { hash, .. }` says "look it up before
  replacing it". A transaction the server dropped is resubmitted as the
  same blob.
- **`hxrpl` asks the server which network it is on** before it submits
  anything; anywhere but Testnet or Devnet needs `--yes`. It checked only
  `--network`, so `--url`/`XRPL_URL` pointing at a mainnet server sent real
  XRP without `--yes`, and `raw submit` had no guard.
- **secp256k1 `sign` / `verify` take exactly a 32-byte hash.** The ECDSA
  primitive used only the first 32 bytes of a longer input, so
  `Keypair::sign` / `verify` on a secp256k1 key accepted a signature over one
  message for any message with the same first 32 bytes. Transaction signing
  was not affected (it hashes first).
- **Secrets stay out of logs and errors.** `Seed` and `Keypair` derived
  `Debug`, so `{:?}` printed the secret bytes; seed decoding errors carried a
  seed character and a checksum of the secret. WebSocket and HTTP logs and
  transport errors named the URL, which can carry an API key; they name the
  host only.
- **The WebSocket client routes each subscription its own events.** Every
  receiver got every subscription's events, so a per-account deposit handler
  could credit the wrong account. `subscribe_account(a)` now hears only
  validated transactions naming `a`.

### Fixed
- **WebSocket client**: dropping it now closes the connection (the
  reconnect task kept the socket, keepalive and resubscriptions alive
  forever); a connection silent for 45 s is replaced (a laptop that slept or
  a NAT that dropped it left the client "connected" with streams quiet);
  resubscriptions after a reconnect are checked and a refusal reported
  (`WsEvent::ResubscribeFailed`); `WsEvent::Disconnected` marks the gap; a
  receiver that falls behind gets `WsEvent::Missed(n)` instead of an error
  that ended the usual `while let Ok(..)` loop; backoff no longer overflows
  after 64 attempts; 15 s connect timeout. In the browser: subscriptions
  deliver their events (they were dropped), requests time out after 30 s,
  a closed connection fails pending requests, dropping the client closes it.
- **Multi-signing**: `sign_for_multisigning` signs an empty `SigningPubKey`
  as `rippled`'s `sign_for` does (a missing one gave signatures that failed);
  `collect_signers` verifies every signature, refuses a repeated signer,
  more than 32, or a `TxnSignature`; `sign_transaction` refuses a
  transaction with `Signers`.
- **Batch**: `Flags`/`Sequence` given as decimal strings were read as 0
  (inner flags lost; every `BatchSigner` signature invalid);
  `verify_batch_signers` said yes with signers missing or empty; the fee
  ignored an outer transaction's own signers. New `required_batch_signers`
  (rippled's rule: inner initiators, counterparties and sponsors, minus the
  outer account) and `sign_batch_as` (sign through a regular key).
- **Transaction IDs**: `hash_signed_tx_blob` hashes `rippled`'s
  re-serialization, so a blob with reordered fields has the ID the ledger
  shows; `hash_signed_tx` of API v2 JSON (`DeliverMax`) hashed a Payment
  with no `Amount`.
- **Typed parsing never hides a failure**: a known transaction or ledger
  entry that does not parse is `Tx::Unparsed` / `LedgerObject::Unparsed`
  (with the error), not `Other`; `Tx::from_value` is strict for Batch inner
  transactions and refuses differing `Amount`/`DeliverMax`;
  `LedgerObject::from_value` refuses fields its type does not have.
- **Codec**: a two-key array element, a token in XRP's currency code, an
  `Issue` with fields its kind lacks, and an over-long VL length (its prefix
  was clamped while the payload was written in full) are refused; field
  headers are read in their shortest form only, as `rippled` reads them;
  inner objects are signed whole, as `STObject::add` writes them; currencies
  are canonical (`"USD"` given as 40 hex digits equals `"USD"`; `"XRP"` is
  the all-zero code; `"1"` is `rippled`'s noCurrency); hand-built amounts out
  of canonical form are refused, not bit-masked.
- **Paginated calls** (`*_all`) read one ledger: every page after the first
  asks for the first page's ledger (markers are only good there).
- **autofill**: `Sequence` 0 with a `TicketSequence`; `NetworkID` on networks
  above 1024; `LastLedgerSequence` current + 20 (was + 4); an X-address for
  the other kind of network (Testnet vs mainnet) is refused.
- **Builders**: AMMDeposit/AMMWithdraw set the mode flag `rippled` requires
  (inferred from the fields given) and `build()` checks what `rippled`'s
  preflight checks for AccountSet, SignerListSet, SetRegularKey,
  DelegateSet, Clawback (now with `Holder` for MPTs) and the AMM types.
- **Utilities**: reserves are computed in exact drops (`1.001` XRP was
  1,000,999 drops; NaN made the whole balance spendable); book liquidity is
  exact, counts funded amounts and documents its units; float helpers
  return `None` instead of inf/NaN.
- **Faucet**: a timeout; the status is checked before the body is parsed;
  `fund_and_wait` waits for the balance to grow (an existing account counted
  as funded); `amount_xrp` is `"100"`, not `"\"100\""`.
- **CLI**: a failed transaction prints its result and exits 1; `send-xrp`
  shows amount, destination, tag and fee first; `--seed-out FILE` (mode
  0600, never overwritten); a world-readable `--seed-file` is warned about;
  `watch --url https://…` is an error instead of a silent switch.
- **Other**: HTTP response bodies are capped (128 MiB); base58 strings over
  128 characters are refused before decoding; seeds come from the OS random
  source (not reseeded-on-fork thread RNG); `BlockingClient` inside an async
  runtime returns `ClientError::InsideAsyncRuntime` instead of panicking;
  `unix_to_ripple_time` does not overflow; an unknown engine-result prefix,
  or a WebSocket reply with neither result nor error, is no longer `Ok`.

### Added
- Keylets for every remaining entry type, each matching `rippled` 3.4.1's
  computed index: `bridge`, `xchain_owned_claim_id`,
  `xchain_owned_create_account_claim_id`, `deposit_preauth_credentials`,
  `sponsorship`, `book_base` / `book_directory`, `nftoken_page_min` / `max`.
- `utils::delivered_amount`, `TxResult::delivered_amount`,
  `TransactionEvent::delivered_amount`: what a payment actually delivered.
- `Client::autofill_for_multisigning(tx, signers)`,
  `Client::validated_ledger_index`, `Client::max_fee_drops`,
  `with_max_fee_drops` on every client; `DEFAULT_MAX_FEE_DROPS`,
  `LAST_LEDGER_OFFSET`.
- `Keypair::sign_message` / `verify_message` / `from_private_key`;
  `crypto::verify_signing_data`; `Seed::from_bytes`.
- `Currency::parse`, `Currency::from_code`, `Currency::no_currency`;
  `utils::reserve::reserve_xrp_to_drops`;
  `transaction::batch::{required_batch_signers, sign_batch_as}`;
  `Wallet::sign_batch_as`; `TxCommon::{network_id, delegate}`.
- `docs/CRYPTO.md` (keys, signing, verification, secret handling), a rewritten
  `SECURITY.md` with a private reporting channel, `scripts/probe_iou.py`.
- Clippy denies narrowing `as` casts in every crate.

### Changed (breaking)
- `Client::submit_and_wait(tx_blob)` takes no `last_ledger_sequence` (it is
  read from the blob, which must carry one) and has the outcomes above;
  `BlockingClient::submit_and_wait` likewise. `ClientError` has new variants
  (`OutcomeUnknown`, `FeeTooHigh`, `InsideAsyncRuntime`), `RpcError` a
  `response` field, `TransactionClaimed` a `result` field, and
  `ClientError` / `CoreError` are `#[non_exhaustive]`.
- `XrplWsClient::subscribe_*` and `events()` return a `Subscription`
  (`recv()` gives `Option<WsEvent>`: `while let Some(event) = sub.recv().await`);
  `WsEvent` has `Unparsed`, `Disconnected`, `ResubscribeFailed` and `Missed`.
- `Seed`, `Keypair` and `Wallet` fields are private: use `as_bytes()`,
  `key_type()`, `public_key()`, `private_key()`, `keypair()`, `account_id()`,
  `classic_address()`. `Seed::to_base58` and `Wallet::seed` return
  `Zeroizing<String>` (`.as_str()` to print); `ed25519::derive_keypair` /
  `secp256k1::derive_keypair` return the secret key as `Zeroizing<Vec<u8>>`.
- The codec refuses unknown fields, out-of-range integers, `"0x"` UInt32
  strings and the other inputs listed above. `encode_vl`, `encode_iou_value`
  and `encode_amount_iou` return `Result`.
- `IouAmount::from_decimal` / `new` round instead of truncating, and give
  zero below 10^-81.
- `Tx` and `LedgerObject` have an `Unparsed` variant.
- `utils::reserve` takes drops (`total_reserve_drops(base_drops, inc_drops,
  owners)`); `dex::liquidity_at_price(offers, max_quality: &str) -> String`;
  `offer_quality_xrp` and `spread_percent` return `Option<f64>`.
- `hxrpl`: `wallet faucet` takes `--seed-out`; `raw` takes `--yes`.

### Deprecated
- `Keypair::sign` / `Keypair::verify` (use `sign_message` / `verify_message`),
  `transaction::CommonFields` and `transaction::TransactionType` (use
  `transaction::models`).

### Docs
- `docs/PARITY.md`: the encoder's refusals, token values, the new keylets and
  two more deliberate differences. The design notes from March 2026 moved
  to `docs/design/` and are marked historical (they described signing that
  `rippled` rejects for Ed25519).

## [v0.5.0] (2026-10-22)

Trust: fuzzing in CI, benchmarks, a minimum Rust version, and a parity report.

### Fixed
- **`Number` (`STNumber`, the decimal type of vaults and loans) now follows `rippled` 3.4.1
  exactly**, checked value by value against `rippled`'s `simulate`:
  - Bytes not in normal form decode to the text `rippled` shows: mantissa 13830756765796644,
    exponent 1 reads `"13830756765796644e1"` (was `"138307567657966440"`), and exponents below
    -32,768 read `0`. Found by the new round-trip fuzz target.
  - Small decimals drop trailing zeros (`"0.0000000123"`), and `"999999999999999999"` no longer
    gains an `e0`.
  - Encoding refuses what `rippled` refuses instead of rounding it: more than 19 significant
    digits, digits beyond 64 bits, forms such as `"00012"`, `".5"` and `"5."`, exponents out of
    range, and JSON integers beyond 32 bits. 32-bit JSON integers are now accepted, as `rippled`
    accepts them.

- **Amounts follow `rippled`'s binary rules** (also checked against `simulate`):
  - A negative XRP amount decodes as `"-100"`; it decoded without its sign. Negative zero is
    refused. `decode_amount_xrp` refuses negative amounts (`Amount::Xrp` holds drops ≥ 0); the
    new `decode_xrp_signed` and `encode_xrp_signed` read and write the sign.
  - A token amount is decoded only in canonical form (mantissa 10^15 to 10^16 - 1, exponent -96
    to 80, zero as `0x8000000000000000`), and never with XRP's currency or issuer. Found by the
    round-trip fuzz target.
  - XRP drops in JSON are read with `rippled`'s number syntax: `"-100"`, `"+100"`, `"1e2"` and
    32-bit JSON integers are accepted; `"0100"` is refused.
  - XRP amounts are limited to 2^61 - 1 drops (bit 61 marks an MPT amount); 2^61 to 2^62 - 1
    were encoded as bytes `rippled` reads as an MPT.
  - MPT amounts: a magnitude above `i64::MAX` is refused when decoding (found by the round-trip
    fuzz target; `rippled` cannot write one as JSON); values are read with `rippled`'s number
    syntax (`"1e3"`, `"-0"`; not `"0100"` or `"1.5"`); `mpt_issuance_id` must be 24 bytes (a
    shorter or longer one produced malformed bytes).
- **`halcyon-xrpl-core` builds without default features again** (`no_std` + `alloc`):
  `crypto::sign_transaction` was re-exported without its `std` gate. CI now builds it.

- **Payment paths follow `rippled`'s binary rules** (checked against `simulate`): an empty path
  or PathSet and unknown path step bits are refused when decoding; an empty step (`{}`), which was
  encoded as the PathSet's end marker and corrupted the rest of the transaction, is refused when
  encoding. Found by the round-trip fuzz target.

- **Objects and arrays follow `rippled`'s reader**: a duplicate field, an end-of-array marker
  inside an object, an end-of-object marker inside an array, an array element that is not an
  object, and bytes after a transaction's end-of-object marker are refused. Each decoded into
  odd JSON (a duplicate silently replaced the first). Found by the round-trip fuzz target.
- `Issue` follows `rippled`'s reader: a token issue with an all-zero issuer is refused, and bytes
  marking an MPT issue without the 4-byte sequence are refused (they decoded as a token issue).
- `Number`: at the top exponent, a mantissa above `kMaxRepUp` (9,223,372,036,854,775,810) is
  refused, as in `rippled`; one at that limit is accepted when encoding.

### Changed (breaking)
- `PathStep` (in `transaction::models` and `xrpl_client::types`) has a new field,
  `mpt_issuance_id`: `rippled` 3.4.1 path steps can convert into an MPT (type 64), and the codec
  now reads and writes them.
- The codec refuses input that `rippled` refuses instead of rounding or guessing: `Number` values
  it cannot hold exactly, non-canonical amounts, empty paths and empty path steps (details
  above). `decode_amount_xrp` refuses a negative amount.

### Changed
- **secp256k1 signing is about twice as fast**: it signs from the secret scalar instead of first
  deriving the public key (which `k256`'s `SigningKey` does on every construction). Signatures
  are unchanged, byte for byte (RFC 6979; checked against `rippled`'s `sign`).

### Added
- **`rust-version`**: `halcyon-xrpl-core` 1.85, the other crates 1.88, checked in CI with the
  locked dependencies.
- **Fuzzing in CI** (`.github/workflows/fuzz.yml`): eight targets, four of them new
  (`fuzz_roundtrip`, `fuzz_models`, `fuzz_hashes`, `fuzz_utils`). They run a minute each on every
  pull request and 15 minutes each weekly, from a corpus seeded with real XRPL data
  (`fuzz/seed_corpus.py`).
- **Benchmarks against xrpl-rust** on the same inputs (`benchmarks/`, results in
  `docs/BENCHMARKS.md`).
- **`docs/PARITY.md`**: every check against `rippled` 3.4.1, with its numbers and how to repeat
  it. `docs/TESTING.md` rewritten to match the tests as they are.
- `crates/xrpl-core/scripts/probe_number.py`: asks a `rippled` node how it reads and writes
  `Number` values.
- The XRPLF codec fixtures are now checked in both directions (bytes → JSON as well as
  JSON → bytes).

## [v0.4.0] (2026-10-22)

Developer experience: a cookbook, the command line, a blocking client, typed streams.

### Added
- **`hxrpl`, the command line** (new crate `halcyon-xrpl-cli`): wallets (new, show, faucet), account
  queries, transactions (get, hash, decode, encode, sign, simulate, submit, send-xrp), ledger
  headers and entries, ledger entry IDs, fee, server, order books, live streams (`watch`),
  conversions, and any method (`raw`). Testnet by default; mainnet sends need `--yes`; seeds only
  from `XRPL_SEED` or `--seed-file`; long currency codes (`RLUSD`) are converted to hex.
- **A cookbook of 12 runnable recipes** (`crates/xrpl-sdk/examples`), each with its own faucet
  wallets, each run on Testnet: issuing a token, an NFT sale with royalty, a DEX order, an AMM,
  escrow, checks, a payment channel, multi-signing, Batch, MPTs, the blocking client, and live
  mainnet streams.
- **Typed WebSocket stream events**: `WsEvent::{Validation, Server, Consensus, BookChanges,
  Manifest, PeerStatus, PathFind, Other}` beside `Ledger` and `Transaction` (whose transaction is
  now a typed `Tx`), checked against messages recorded from mainnet. `XrplWsClient::subscribe` /
  `unsubscribe` for any parameters, and `subscribe_validations`, `subscribe_server`,
  `subscribe_consensus`, `subscribe_book_changes`, `subscribe_manifests`,
  `subscribe_transactions_proposed`, `subscribe_order_book` (with a typed `OrderBookSnapshot`).
- **`BlockingClient`**: every `Client` method as a plain call on its own runtime, plus `run` /
  `block_on` for anything else.
- `Amount::token("10", "USD", issuer)` (long codes become hex) and `Amount::mpt(value, id)`.

### Changed (breaking)
- `WsEvent` is `#[non_exhaustive]` and has new variants; `TransactionEvent::transaction` is a `Tx`.
- Flag constants split acronyms: `TF_MPT_CAN_TRANSFER` (was `TF_MPTCAN_TRANSFER`), `TF_LP_TOKEN`,
  `TF_MPT_LOCK`, …; `NFTOKEN` stays one word (`TF_SELL_NFTOKEN`).
- Transaction models: `Common::date` and `OfferCreate::owner_funds`, which rippled adds in streams
  and the codec ignores.
- The examples `send_payment`, `mint_nft` and `place_offer` (which needed manual funding) are
  replaced by the cookbook.

## [v0.3.0] (2026-10-22)

Every transaction type typed, and Batch.

### Added
- **`transaction::models`: a typed struct for each of the 82 transaction types in `rippled` 3.4.1**,
  generated from its `server_definitions` (`scripts/gen_transactions.py`): the common fields in
  `Common`, then each type's own fields under `rippled`'s names (334 in all), `new` with the
  required ones, and every flag as a constant (`Payment::TF_PARTIAL_PAYMENT`,
  `AccountSet::ASF_DEFAULT_RIPPLE`, `Batch::TF_ALL_OR_NOTHING`: 100 constants). Nested arrays are
  typed (`Memo`, `Signer`, `SignerEntry`, `PriceData`, `Permission`, `CredentialSpec`,
  `BatchSigner`, inner `Tx`s), as are `Asset`, `XChainBridge` and `PathStep`.
- **`Tx`** over all of them: `Tx::from_value` is strict (a field the type does not have is an
  error), deserializing inside a larger value is lenient (`Tx::Other`); `TxModel::to_json` gives
  `rippled`'s JSON. A Payment read from API v2 takes its `Amount` from `DeliverMax`.
- **`transaction::batch` (XLS-56)**: `inner_transaction`, `inner_transaction_ids`,
  `batch_signing_data`, `sign_batch` / `sign_batch_for` / `multisigned_batch_signer`,
  `add_batch_signers` (in the account-ID order `rippled` requires), `verify_batch_signers`,
  `batch_fee`; `Wallet::sign_batch` / `sign_batch_for`.
- `Client::autofill` handles a `Batch`: it marks each inner transaction, numbers those without a
  sequence (the outer account's continue after the outer `Sequence`), and prices the batch.
- Tests: 186 real transactions (51 types, mainnet and Testnet, including the SetFee of the
  December 2024 reserve change) round-trip to the same JSON, bytes and ID; an example of each of
  the other types, signed offline by `rippled` 3.4.1, encodes to its exact `tx_blob` — all 82
  types; batch signatures verify against 6 real batches; the live Testnet test (29 checks) runs a
  one-account and a two-account batch.

## [v0.2.0] (2026-10-22)

The first release on crates.io, as `halcyon-xrpl-core`, `halcyon-xrpl-client` and
`halcyon-xrpl-sdk`. v0.1.0 (below) was released on GitHub only.

### Typed requests

#### Added
- **A typed request and response for every public `rippled` method and the Clio-only ones**: 43
  requests (25 new), grouped as on xrpl.org. New: `noripple_check`, `ledger_closed`, `ledger_data`,
  `simulate`, `submit_multisigned`, `transaction_entry`, `book_changes`, `deposit_authorized`,
  `get_aggregate_price`, `nft_buy_offers`, `nft_sell_offers`, `ripple_path_find`, `channel_verify`,
  `feature`, `manifest`, `server_definitions`, `server_state`, `version`, `ping`, `random`,
  `vault_info`, and Clio's `nft_info`, `nft_history`, `nfts_by_issuer`, `mpt_holders`. Every request
  has a `new` with its required parameters and all of `rippled`'s optional ones as fields; the ones
  that page implement `Paginated`.
- Response types model every field `rippled` sends (`account_flags`, `queue_data`, AMM auction and
  vote slots, the whole of `server_info` / `server_state`, …) and serialize back to its JSON.
- `tests/rippled_responses.rs`: 44 recorded responses (mainnet `rippled` 3.4.1 and Clio, Testnet);
  each must parse, and its typed form must keep all of its fields (2,521 field paths).
- `Client::simulate` and `Client::submit_multisigned`.
- The live Testnet test sends a multi-signed transaction and checks the typed `account_channels`,
  `nft_sell_offers`, `get_aggregate_price` and (Clio) `mpt_holders` answers; with
  `XRPL_RECORD_DIR` it records them.

#### Fixed
- `ledger` failed against `rippled`: API version 1 writes the header's `ledger_index` as a string.

#### Changed
- Response types derive `Serialize` and `PartialEq`; several gained fields (e.g. `AccountInfo`,
  `ServerInfo`, `AmmInfo`). `LedgerEntryResult::node` is an `Option` (absent with `binary: true`);
  `AmmInfoRequest`'s assets are `Option`s (a pool can be named by `amm_account`);
  `AccountTxResult` gained `ledger_index_min` / `ledger_index_max`.
- `LedgerIndex` is `Copy` and defaults to `Validated`.

### Foundations

#### Changed (first crates.io release)
- **The crates are published as `halcyon-xrpl-core`, `halcyon-xrpl-client` and
  `halcyon-xrpl-sdk`** (`xrpl-sdk` is taken on crates.io). The library names stay `xrpl_core`,
  `xrpl_client` and `xrpl_sdk`, so `use` lines do not change; a path dependency needs
  `package = "halcyon-xrpl-core"` (etc.).
- `definitions.json` moved into the crate (`crates/xrpl-core/src/codec/`) so the published crate
  carries it; `codec::definitions::DEFINITIONS_JSON` is public. tests/vectors/definitions.json is a
  symlink to it.
- `submit` sorts `tel` results: they are neither applied nor relayed, so they used to wait for a
  validation that never came. `telINSUF_FEE_P` and `telCAN_NOT_QUEUE*` are retries (resubmitted by
  `submit_and_wait`); the other `tel`s are failures.

#### Added (utilities)
- `hashes`: `hash_signed_tx`, `hash_signed_tx_blob`, `transaction_id`, and `keylet::*`, the ID of
  every ledger entry type in rippled 3.4.1.
- `crypto::{sign_payment_channel_claim, verify_payment_channel_claim}` and
  `Wallet::sign_payment_channel_claim`.
- `utils`: `xrp_to_drops` / `drops_to_xrp`, ledger time ↔ Unix / ISO 8601 / `SystemTime`,
  `str_to_hex` / `hex_to_str`, TransferRate and quality conversions, `parse_nftoken_id`,
  `get_nftoken_id`, `get_balance_changes` — exact decimal arithmetic throughout.
- `faucet` (Testnet / Devnet) and `generate_faucet_wallet`; `Wallet::seed`.
- A live Testnet test (`--features live-tests`) that checks keylets, hashes, NFTokenIDs, balance
  changes and channel claims against what the network records.

#### Fixed (found by the live Testnet test)
- `fee` (and so `autofill` and `submit_transaction`) failed against real rippled servers: rippled
  sends `current_ledger_size`, `current_queue_size`, `expected_ledger_size` and `max_queue_size` as
  strings. Both forms are accepted now; `max_queue_size` and `levels` are added.
- The codec took a UInt64 only as exactly 16 hex digits. It now takes what rippled does: a JSON
  integer, or hex of any length that fits, and base 10 for `MaximumAmount`, `OutstandingAmount`,
  `MPTAmount` and `LockedAmount` (an MPTokenIssuanceCreate's `MaximumAmount` was refused).

#### Removed
- `codec::field::{FieldCode, FIELD_DEFS, lookup_field, lookup_field_by_id}`: an unused, stale copy of
  the field registry. `codec::definitions` (`lookup_field_def`, `lookup_field_def_by_id`) is the one
  the codec uses.

#### Added
- Typed ledger objects: `types::ledger_object` has a struct for each of rippled 3.4.1's 31 ledger entry
  types, generated from its `LEDGER_ENTRY_FORMATS` (`scripts/gen_ledger_objects.py`), and
  `LedgerObject` over them (unknown types → `Other`). 1,207 mainnet entries of 15 types parse typed
  and serialize back to exactly rippled's JSON; a 20-entry sample is a fixture test.
  `account_objects` / `account_objects_all` / `ledger_entry` return them (breaking).
- `Amount::Mpt` and `Hash192`; typed amounts in `AccountOffer`, `BookOffer` (+ `taker_*_funded`) and
  `AmmInfo` (breaking: they were `serde_json::Value`), checked against mainnet responses.
- Int32 fields (LoanScale, RemainingOwnerCountDelta): encode/decode as rippled's STInteger<int32_t>.
- PermissionValue decodes to rippled's names (granular permission, else TxType + 1).
- X-addresses (XLS-5d): `address::{encode_x_address, decode_x_address, classic_to_x_address,
  x_address_to_classic}`, checked against xrpl.js's 22 vectors; the codec takes X-addresses in
  Account/Destination (tag → SourceTag/DestinationTag), as xrpl.js does.
- `TypeCode::{Int32, Int64}` (a breaking change for exhaustive matches on `TypeCode`).

#### Changed
- **xrpl-client: one `Client` trait over HTTP, WebSocket and wasm WebSocket** (breaking: `use
  xrpl_client::Client;` to call the RPC methods). A transport implements `raw_request`; every
  method, `autofill`, `submit_and_wait` and the `_all` paginators are written once. New typed layer:
  `requests::*` (each `Request` names its method and response type), `Client::request`,
  `Client::request_all` for any `Paginated` request. The WS client's `request(command, params)` is
  now `raw_request`; `autofill_and_sign` / `submit_transaction` take any `Client`.
- WebSocket `submit` now sorts engine results like HTTP did (`tem`/`tef` failed, `ter` retry, `tec`
  claimed) and `submit_and_wait` resubmits on `ter`; the wasm client gains every method.
- Paginated requests omit `marker` on the first page instead of sending `"marker": null`.
- `LedgerIndex` serializes as rippled expects (it serialized unit variants as `null`).
- An HTTP error body is cut at 200 characters, not 200 bytes (which could split a UTF-8 character
  and panic).
- The wasm build compiles again (getrandom 0.3's `wasm_js` backend); CI lints it.
- tests/vectors/definitions.json is rippled 3.4.1's `server_definitions`: 44 fields, 7 transaction
  types, 1 ledger entry type and 8 results added; the Hooks-only fields dropped; UInt32 nth 53 is
  `ImmutableFlags` (was `MutableFlags`); type names Hash384/Hash512.
- Decoding a field id the definitions do not know is an error (`CoreError::UnknownField`), as in
  rippled. It used to be skipped, with a guessed length that was wrong for AccountID, PathSet, MPT
  amounts and nested objects, and the field vanished from the JSON.

#### Fixed
- Ed25519 signing: transactions and multisign Signer entries were signed over SHA512Half of the signing
  data; rippled verifies Ed25519 over the data itself, so every Ed25519 signature was rejected.
  New `Keypair::sign_signing_data` signs the way rippled verifies (secp256k1 signing is unchanged).
- `collect_signers` orders Signers by 20-byte AccountID (base58 text order differs, and rippled rejects
  an unsorted Signers array); it now returns `Result`.
- docs/TESTING.md: the two known-address vectors were wrong; replaced by xrpl.js's fixtures.

## [v0.1.0] (2026-03-19)

Initial release.

### xrpl-core
- Binary codec: encode/decode XRPL transactions (33/34 codec fixtures pass)
- Ed25519 and Secp256k1 key derivation and signing
- XRPL primitive types: AccountId, Amount, IouAmount, Currency, Hash128/160/256, Blob
- Base58check address encoding/decoding
- Transaction type enum (24 transaction types)
- Typed transaction builders with validation for all 24 transaction types
- Reserve calculation utilities (base_reserve, owner_reserve, available_balance)
- DEX utilities (amount_to_f64, offer_quality, midpoint_price, spread, liquidity)
- Multi-signing: encode_for_multisigning
- `no_std` support for types and crypto (codec requires std)

### xrpl-client
- HTTP JSON-RPC client with 18+ methods
- WebSocket client with subscriptions and automatic reconnection
- account_info, account_lines, account_offers, account_nfts, account_tx, account_objects, account_currencies, account_channels
- book_offers, amm_info, ledger, ledger_current, ledger_entry, server_info, gateway_balances
- fee, submit, tx
- Autofill (concurrent fetch of Sequence, Fee, LastLedgerSequence)
- submit_and_wait with polling until validated or expired
- Pagination helpers (_all variants) with 50-page safety cap
- TransactionExpired and PaginationLimitReached error variants
- tracing instrumentation on all RPC calls

### xrpl-sdk
- Wallet: generate, from_seed, sign_transaction, sign_and_encode
- Multi-signing: sign_for_multisigning, collect_signers
- autofill_and_sign and submit_transaction convenience functions
- Full re-exports from xrpl-core and xrpl-client
- 5 example programs: send_payment, subscribe_ledger, place_offer, check_balance, decode_blob, mint_nft

[Unreleased]: https://github.com/ilubxrp589/xrpl-sdk/compare/v0.9.2...HEAD
[v0.9.2]: https://github.com/ilubxrp589/xrpl-sdk/compare/v0.9.1...v0.9.2
[v0.9.1]: https://github.com/ilubxrp589/xrpl-sdk/compare/v0.9.0...v0.9.1
[v0.9.0]: https://github.com/ilubxrp589/xrpl-sdk/compare/v0.8.3...v0.9.0
[v0.8.3]: https://github.com/ilubxrp589/xrpl-sdk/compare/v0.8.2...v0.8.3
[v0.8.2]: https://github.com/ilubxrp589/xrpl-sdk/compare/v0.8.1...v0.8.2
[v0.8.1]: https://github.com/ilubxrp589/xrpl-sdk/compare/v0.8.0...v0.8.1
[v0.8.0]: https://github.com/ilubxrp589/xrpl-sdk/compare/v0.7.0...v0.8.0
[v0.7.0]: https://github.com/ilubxrp589/xrpl-sdk/compare/v0.6.0...v0.7.0
[v0.6.0]: https://github.com/ilubxrp589/xrpl-sdk/compare/v0.5.0...v0.6.0
[v0.5.0]: https://github.com/ilubxrp589/xrpl-sdk/compare/v0.4.0...v0.5.0
[v0.4.0]: https://github.com/ilubxrp589/xrpl-sdk/compare/v0.3.0...v0.4.0
[v0.3.0]: https://github.com/ilubxrp589/xrpl-sdk/compare/v0.2.0...v0.3.0
[v0.2.0]: https://github.com/ilubxrp589/xrpl-sdk/compare/v0.1.0...v0.2.0
[v0.1.0]: https://github.com/ilubxrp589/xrpl-sdk/releases/tag/v0.1.0
