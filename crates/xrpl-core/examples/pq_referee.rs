//! The SDK's side of proof P4, "the referee": a standalone `xrpld` built from
//! XRPLF's `xrplf/quantum` branch (with the `Quantum` amendment enabled
//! locally) judges dilithium (ML-DSA-44) keys and signatures made here, and
//! this tool judges the ones `xrpld` makes.
//!
//! It never touches a network. It reads a seed or a transaction on the
//! command line and prints one JSON object; the driver
//! (`post-quantum/referee/referee.py`) carries the JSON to and from `xrpld`.
//!
//! ```text
//! cargo run -p halcyon-xrpl-core --features pq --example pq_referee -- keygen
//! ... -- derive  <seed>
//! ... -- sign    <seed> '<tx json>'      single-sign, hedged ML-DSA-44
//! ... -- msign   <seed> '<tx json>'      one Signers entry for the seed's account
//! ... -- verify  <blob hex>              decode, verify every signature, re-encode
//! ```
//!
//! For XRPLF's `xrplf/quantum` at `683bd971f0` (checks f-k of the referee):
//!
//! ```text
//! ... -- sign-ref    <seed> '<tx json>'      single-sign by account reference (F1 ‖ key id)
//! ... -- msign-ref   <seed> '<tx json>'      a Signers entry by account reference
//! ... -- pqkeyset-a  <seed> '<tx json>'      PQKeySet publishing the seed's key, proof (a)
//! ... -- pqkeyset-b  <pq seed> <sender seed> <sender key type> '<tx json>'
//!                                            PQKeySet from the sender, proof (b) PQKeySignature
//! ... -- pqdelete    <seed> <key type> '<tx json>' <key id hex>   PQKeySet deleting by PQKeyID
//! ... -- verify-entry <blob hex> '<PQPublicKey node json>'
//!                                            verify a reference-signed blob with xrpld's entry
//! ... -- fee         <base fee drops> '<tx json>'   transaction_fee_drops
//! ... -- strip       <blob hex>              the bytes a WitnessSeparation ledger stores
//! ... -- ledger-verify <file>                verify_ledger_response on a binary `ledger` answer
//! ... -- manifest    <master seed> <signing seed> <sequence>   a signed validator manifest
//! ```
//!
//! For the transaction drill on a private network of `xrpld` validators
//! (`post-quantum/privnet/drill.sh`), any key type:
//!
//! ```text
//! ... -- keys-as         <seed> <key type>           address, keys, key id and references
//! ... -- sign-as         <seed> <key type> '<tx json>'   single-sign
//! ... -- sign-raw        <seed> <key type> '<tx json>'   sign the transaction as given, its
//!                                                       SigningPubKey kept (for refusals)
//! ... -- multisign       '<tx json>' <seed>:<key type>:<key|ref> ...   the multi-signed
//!                                                       transaction, Signers in order
//! ... -- encode          '<tx json>'                    its blob and ID
//! ... -- batch-signers   '<batch json>' <seed>:<key type>:<account>:<key|ref> ...
//!                                                       the batch with its BatchSigners
//! ... -- channel-claim   <seed> <key type> <channel id> <drops>   a claim signature
//! ... -- escrow-key      <seed> <key type> <network id> <owner> <sequence>   an escrow's Condition and Fulfillment
//! ... -- validator-token <master seed> <master key type> <signing seed> <sequence>
//!                                                       an xrpld [validator_token] with an
//!                                                       ML-DSA-44 signing key
//! ... -- manifest-revoke <master seed> <master key type>   a revocation manifest
//! ... -- vl-sign         <master seed> <master key type> <signing seed> <signing key type>
//!                        <manifest sequence> '<blob json>' [--unchecked]
//!                                                       a validator list (version 1) its
//!                                                       publisher signed, any key type
//! ```
//!
//! A seed is a family seed (`s…`); the key type travels apart from it, as in
//! `xrpld`'s `key_type`. Commands without a key type read it as a dilithium
//! seed. The keys are throwaway test keys; a validator token holds its
//! signing key's secret.
//!
//! A transaction with AlphaNet's `NetworkID` (24100) is encoded under
//! AlphaNet's numbering ([`Definitions::alphanet`]) by `sign`, `msign` and the
//! drill commands that take one (`sign-as`, `sign-raw`, `multisign`,
//! `encode`), and `verify` decodes such a blob the same way: develop's
//! numbering refuses that `NetworkID`. Every other transaction is encoded
//! under develop's numbering, as before.
//!
//! UOV under AlphaNet's numbers, for the referee's UOV suite against XRPLF's
//! `xrplf/alphanet-uov-falcon` @`8b755aec22` (the post-quantum code AlphaNet
//! runs). Each runs inside [`Definitions::alphanet`]'s scope, so every
//! transaction carries `NetworkID` 24100 and the referee's `xrpld` runs with
//! `[network_id] 24100`. Seeds are 16-byte family seeds (`s…`) read as UOV
//! seeds, as `wallet_propose` and `validation_create` read them with
//! `key_type: uov`; the 32-byte UOV seed is never printed (only its SHA-256):
//!
//! ```text
//! ... -- uov-keygen                          a random seed and its UOV keys (public parts)
//! ... -- uov-derive   <seed>                 the UOV keys of a seed
//! ... -- uov-sign     <seed> '<tx json>'     single-sign by the 21-byte F1 reference
//! ... -- uov-msign    <seed> '<tx json>'     a Signers entry by the F1 reference
//! ... -- uov-pqkeyset-a <seed> '<tx json>'   PQKeySet 242 publishing the seed's key, proof (a)
//! ... -- uov-pqkeyset-b <uov seed> <sender seed> <sender key type> '<tx json>'
//!                                            PQKeySet from the sender, proof (b) PQKeySignature
//! ... -- uov-pqdelete <seed> <key type> '<tx json>' <key id hex>
//! ... -- uov-fee      <base fee drops> '<tx json>'
//! ... -- uov-verify   <blob hex> ['<PQPublicKey node json>' ...]
//!                                            decode, verify (references resolved by the nodes)
//! ... -- uov-forge-ref <blob hex> <seed>     the blob with its SigningPubKey swapped for
//!                                            another key's F1 reference (signature kept)
//! ... -- uov-batch    <seed> <key type> '<batch json>' [<seed>:<key type>:<account> ...]
//!                                            BatchSigners (UOV by reference), then the outer signature
//! ... -- uov-manifest <master seed> <master key type> <signing seed> <sequence>
//!                                            a validator manifest with a UOV signing key
//! ... -- uov-validator-token <master seed> <master key type> <signing seed> <sequence>
//!                                            an xrpld [validator_token] with a UOV signing
//!                                            key ([validator_ephemeral_key_type] uov)
//! ... -- uov-revoke   <master seed> <master key type>
//! ... -- uov-envelope <manifest hex> <fee drops>   the canonical SetManifest envelope
//! ... -- uov-manifest-entry '<Manifest node json>' the manifest rebuilt from a ledger copy
//! ... -- uov-defs     <server_definitions answer>  compared with the bundled AlphaNet set
//! ... -- uov-ledger-verify <file>            verify_ledger_response, AlphaNet numbers
//! ```
//!
//! UOV signing draws a fresh 16-byte salt from the operating system for
//! every signature. For a reproducible signature, put `--salt <hex>` right
//! after `uov-sign`, `uov-msign` or `uov-pqkeyset-a`: each UOV signature the
//! command makes then takes the next 16 bytes of that stream as its salt, and
//! the answer reports `salt_used` and `salt_left` (bytes). The same salt gives
//! the same signature byte for byte (pqov's `ov_sign_core` once `randombytes`
//! has given it the salt), so a signature can be compared with xrpl.js's
//! `signWithSalt` for the same key, message and salt. Never reuse a salt for
//! anything but a test.
//!
//! An argument `@<path>` is read from that file (a manifest of two UOV keys
//! is 186,948 hex digits, more than one command-line argument may hold).
//!
//! Any key type, for a payment channel claim signature another library made:
//!
//! ```text
//! ... -- claim-verify <channel id> <drops> <signature hex> <public key hex>
//!                                            verify_payment_channel_claim
//! ```
//!
//! Any key type, as a transaction's sponsor, as a loan's counterparty (the
//! prefixes with `fixCleanup3_4_0`; on AlphaNet also that of a LoanTransfer, of
//! the Firewall's types, and of a SetRegularKey, SignerListSet or DelegateSet)
//! or for an account of a Batch, before the sender signs:
//!
//! ```text
//! ... -- cosign sponsor|counterparty|batch:<account> '<tx json>' [--multi]
//!               <seed>:<key type>:<key|ref> [...]
//!                                            the transaction with its SponsorSignature, its
//!                                            CounterpartySignature or that account's
//!                                            BatchSigner. One signer signs alone; `--multi`
//!                                            makes them its Signers. For the first two,
//!                                            SigningPubKey must be the sender's already
//! ```
//!
//! Falcon-512 (the `falcon` feature: `--features falcon`), for the Falcon
//! referee and the Falcon transaction drill against XRPLF's
//! `xrplf/alphanet-uov-falcon` @`8b755aec22` or `xrplf/falcon`
//! @`f8b9b53bea` (the same Falcon bytes). Falcon adds no transaction type,
//! field or entry, so a transaction is encoded under the numbering its
//! `NetworkID` asks for: AlphaNet's ([`Definitions::alphanet`]) for 24100,
//! develop's (the default) for anything else, such as a private network's
//! 24199 or none; each answer says which (`"numbering"`). Seeds are 16-byte
//! family seeds (`s…`) read as Falcon seeds, as `wallet_propose` and
//! `validation_create` read them with `key_type: falcon`. Every other key
//! type may join where a command takes `<key type>` (`falcon`, `secp256k1`,
//! `ed25519`, `dilithium`, `uov`), and the drill commands above take
//! `falcon` too.
//!
//! ```text
//! ... -- falcon-keygen                       a random seed and its Falcon keys
//! ... -- falcon-derive  <seed>               the Falcon keys of a seed: address, key, key
//!                                            hash, hf… / ht… tokens, SHA-256 of the L9… token
//! ... -- falcon-sign    <seed> '<tx json>'   single-sign
//! ... -- falcon-msign   <seed> '<tx json>'   a Signers entry for the seed's account
//! ... -- falcon-multisign '<tx json>' <seed>:<key type>[:<key|ref>] ...
//!                                            the multi-signed transaction, Signers in order
//! ... -- falcon-batch   <seed> <key type> '<batch json>' [<seed>:<key type>:<account> ...]
//!                                            the inner BatchSigners, then the outer signature
//! ... -- falcon-claim   <seed> <channel id> <drops>   a payment channel claim signature
//! ... -- falcon-validator-token <master seed> <master key type> <signing seed> <sequence>
//!                                            an xrpld [validator_token] with a Falcon signing
//!                                            key ([validator_key_type] falcon)
//! ... -- falcon-manifest <master seed> <master key type> <signing seed> <sequence> [domain]
//! ... -- falcon-revoke  <master seed> <master key type>
//! ... -- falcon-verify  <blob hex>           decode, verify every signature, re-encode
//! ... -- falcon-forge   <blob hex> flip|unpadded|nonzero-padding|header
//!                                            the blob with its TxnSignature broken that way
//! ```
//!
//! `falcon-validator-token`, `falcon-manifest` and `falcon-revoke` carry no
//! transaction, so nothing tells them the network: they report each
//! `Manifest` entry index (`master_entry_index`, `signing_entry_index`) under
//! develop's numbering (keylet space `'M'`) unless a numbering option below
//! names AlphaNet's, which puts the entries in space `'&'`. Each answer says
//! which (`"numbering"`).
//!
//! **Numbering options** (anywhere on the command line, before or after the
//! command; without them nothing changes):
//!
//! ```text
//! --network-id 24100                 AlphaNet itself: AlphaNet's numbering, bound to 24100
//! --profile alphanet                 the same
//! --profile alphanet --network-id N  a network that runs AlphaNet's code under its own ID
//!                                    (a private network of xrpld built from
//!                                    xrplf/alphanet-uov-falcon, e.g. 24199): AlphaNet's
//!                                    numbering, every transaction carrying NetworkID N
//! --profile develop                  develop's numbering (the default)
//! ```
//!
//! With AlphaNet's numbering chosen, every command runs under it: the
//! `uov-*` commands bound to N instead of 24100, the `falcon-*` commands
//! whatever their transaction's `NetworkID`, and the others too. A
//! `--network-id` other than 24100 needs `--profile alphanet`: an ID alone
//! names no numbering.
//!
//! Falcon signing is randomized: each signature draws a 40-byte nonce and
//! then a 48-byte sampler seed from the operating system. For a reproducible
//! run, put `--random <hex>` right after the command: every Falcon signature
//! the command makes then takes the next 88 bytes of that stream instead, in
//! the order the command signs (each multi-signer or `BatchSigner` in the
//! order given, then the outer signature; a manifest's signing key, then
//! its master key), and the answer reports `random_used` and `random_left`
//! (bytes). The same stream gives the same signatures byte for byte, which
//! is how xrpl.js's PQClean signature is reproduced. Never reuse a stream for
//! anything but a test.
//!
//! For AlphaNet's ML-DSA-65 (`ml-dsa-65`, the `mldsa65` feature) and
//! SLH-DSA-SHA2-128s (`sphincs`, the `slhdsa` feature) keys, the drill
//! commands of `falcon-*`, with the same answers, under the prefixes
//! `mldsa65-` and `slhdsa-` (`<p>` below). Seeds are family seeds read as that
//! key type; `<key type>` may also be `ml-dsa-65` or `sphincs` wherever a
//! command takes one.
//!
//! ```text
//! ... -- <p>-keygen                          a random seed and its keys
//! ... -- <p>-derive    <seed>                the keys of a seed: address, key, key hash,
//!                                            tokens (an ML-DSA-65 key has no node or
//!                                            secret token: null), SHA-256 of the secret
//! ... -- <p>-sign      <seed> '<tx json>'    single-sign
//! ... -- <p>-msign     <seed> '<tx json>'    a Signers entry for the seed's account
//! ... -- <p>-multisign '<tx json>' <seed>:<key type>[:<key|ref>] ...
//!                                            the multi-signed transaction, Signers in order
//! ... -- <p>-batch     <seed> <key type> '<batch json>' [<seed>:<key type>:<account> ...]
//!                                            the inner BatchSigners, then the outer signature
//! ... -- <p>-claim     <seed> <channel id> <drops>   a payment channel claim signature
//! ... -- <p>-verify    <blob hex>            decode, verify every signature, re-encode
//! ... -- <p>-forge     <blob hex> flip|truncate|key-header
//!                                            the blob with one bit of its TxnSignature
//!                                            changed, its TxnSignature one byte short, or
//!                                            (SLH-DSA only) its SigningPubKey's F5 changed
//! ```
//!
//! Both sign hedged, from the operating system: ML-DSA-65 draws a 32-byte
//! `rnd`, SLH-DSA a 16-byte `addrnd`. `--random <hex>` right after the
//! command gives them instead, one draw (32 or 16 bytes) per signature of the
//! command's key type in the order the command signs, and the answer reports
//! `random_used` and `random_left`, as for Falcon.
//!
//! For AlphaNet's SHRINCS keys (`shrincs`, the `shrincs` feature), the same
//! drill commands under the prefix `shrincs-`; `<key type>` may also be
//! `shrincs` wherever a command takes one. A seed's key is its account key
//! (role tag `XRPL SHRINCS account`, structure `00 1F`), and every signature
//! is SHRINCS's stateless one over SHA-512Half of the signing data: 5,777
//! bytes, deterministic, so `--random` is refused (there is nothing to draw)
//! and signing twice gives the same signature. `shrincs-derive` also reports
//! the secret key's structure bytes, `shrincs-verify` the `TxnSignature`'s
//! path (`stateless` or `stateful` with its leaf), and `shrincs-forge
//! key-header` changes the `F7`. One command more, for a validator list, and
//! one to read a key's signatures out of an account's history:
//!
//! ```text
//! ... -- shrincs-vl    <vl.json path>        verify a validator list's every SHRINCS
//!                                            signature: the publisher's manifest, the
//!                                            blob's signature, each validator's manifest;
//!                                            each signature's length, path and result
//! ... -- shrincs-scan  <public key hex> <transactions> [<structure hex, 001F>]
//!                                            every signature of the key in account_tx
//!                                            answers (JSON, @path or path; binary or JSON
//!                                            mode, one page or a list of pages): where,
//!                                            path, counter; counters_used, duplicates
//!                                            (a leaf used twice: must be []), highest,
//!                                            next_safe
//! ```
//!
//! With the `shrincs-leaf-file` feature, a SHRINCS key also signs
//! **statefully**, with a leaf file (`shrincs::LeafFile`): `--leaves <file>`
//! anywhere on a `shrincs-sign`, `-msign`, `-multisign`, `-batch` or
//! `-claim` command line makes the key the file counts for sign through a
//! `shrincs::StatefulSigner` (each signature takes the next leaf: 548 bytes
//! at counter 0, up to 1,031 at 31, then stateless 5,777), and every other
//! key as before. The answer gains `leaves`: `file`, `public_key`, `address`,
//! `used` (one `{counter, signature_len, path}` per signature of that key),
//! `next`, `budget`, `remaining`. A command none of whose signatures is by
//! the file's key is an error. The file is held (locked) while the command
//! runs. `--crash-after-reserve` (with `--leaves`) ends the process with exit
//! status 9 and no output as soon as a counter value is on disk, before
//! anything is signed: the crash a drill makes, which loses that leaf.
//!
//! ```text
//! ... -- shrincs-leaves-init <seed> <file> [<next>]
//!                                            start the count of the seed's account key
//!                                            (refused if the file exists): file,
//!                                            public_key, address, next, budget, remaining
//! ... -- shrincs-leaves-show <file>          what it says, without signing: file,
//!                                            public_key, address, next,
//!                                            remaining_if_account_key, held_by_a_signer
//! ```
//!
//! For XRPLF's `ConfidentialTransferLattice` (the `lattice` feature; `xrpld`
//! `5f17c29`, AlphaNet), confidential MPT transactions with lattice proofs
//! made by the SDK's own prover (`lattice::prove`). Each command reads the
//! ledger entries it is given (`ledger_entry`'s `node`, or the whole
//! answer), builds the statement and the context exactly as `xrpld`'s
//! transactor does (the context takes the transaction's `Sequence`, or its
//! `TicketSequence` when `Sequence` is 0, and the MPToken's
//! `ConfidentialBalanceVersion`, 0 when absent), proves, fills the lattice
//! fields and, when the transaction has no `Fee`, the fee the amendment asks
//! (`cost::FeeRules`, at `--base-fee` drops, 10 by default), checks the
//! result as `xrpld`'s preflight does (`LatticeTx::validate`), signs it with
//! the account's key (`<seed> <key type>`, as `sign-as`) and prints it as
//! `sign-as` does, with `lattice`: `relation`, `context`,
//! `context_is_the_transactions`, `proof_len`, `tables_ms` (building the
//! relation's tables, once per process), `prove_ms` (the proof alone, its
//! own verification included), `rounds` (`tbox`, `quad`) and `fee_drops`.
//! They run under AlphaNet's numbering, or the one the options choose.
//!
//! ```text
//! ... -- lattice-keygen [--new-secret-file <path>]
//!                                            the public key of the lattice secret (or of a
//!                                            new one, written to a new 0600 file)
//! ... -- lattice-issuer-key <seed> <key type> '<tx json>'
//!                                            MPTokenIssuanceSet: IssuerEncryptionKey and its
//!                                            register proof
//! ... -- lattice-convert <seed> <key type> '<tx json>' [--with-key]
//!                                            ConfidentialMPTConvert; with --with-key the
//!                                            holder's key and its register proof
//! ... -- lattice-merge <seed> <key type> '<tx json>'   a plain ConfidentialMPTMergeInbox
//! ... -- lattice-refresh <seed> <key type> '<tx json>' '<MPToken>' '<MPTokenIssuance>'
//!                                            a refresh: spending + inbox encrypted again to
//!                                            the holder and the issuer, with its proof
//! ... -- lattice-send <seed> <key type> '<tx json>' <amount> '<sender's MPToken>'
//!                     '<destination's MPToken>' '<MPTokenIssuance>'
//!                                            ConfidentialMPTSend: the amount encrypted to the
//!                                            sender (as -amount), the destination and the
//!                                            issuer, with its proof
//! ... -- lattice-convert-back <seed> <key type> '<tx json>' '<MPToken>'
//!                                            ConfidentialMPTConvertBack of its MPTAmount
//! ... -- lattice-clawback <seed> <key type> '<tx json>' '<holder's MPToken>'
//!                                            ConfidentialMPTClawback: MPTAmount is the value of
//!                                            the message the holder's mirror decrypts to (left
//!                                            out, it is filled in); ZKProof is the proof and
//!                                            the message's 64 bytes
//! ```
//!
//! The lattice secret key (the prover's: the issuer's for `lattice-issuer-key`
//! and `lattice-clawback`, the holder's otherwise) is a 32-byte seed,
//! `SecretKey::from_seed`: 64 hex digits on standard input, or in a file
//! given by `--lattice-secret-file <path>` that only its owner may read
//! (0600, checked). Nothing secret is printed, nor a Send's amount; the
//! coins of each proof and encryption come from the operating system. A
//! statement the prover cannot prove (an amount above the balance, a
//! ciphertext the key does not decrypt) is an error that begins "the prover
//! refused". For a drill's forgeries: `--context <64 hex>` proves under that
//! context instead of the transaction's (the answer says
//! `context_is_the_transactions: false`), and `lattice-send --unproved`
//! prints only the three parts of the amount, with no proof, no signature
//! and no secret needed (the parts of an amount the prover would refuse).
//!
//! P-256 keys and passkey signatures (the `passkey` feature: `--features
//! pq,passkey`), as xrpld 5f17c29 takes them behind its `Passkey`
//! amendment. `<key type>` may be `p256` wherever a command takes one
//! (`keys-as`, `sign-as`, `multisign`, `batch-signers`, `channel-claim`): a
//! family seed read as xrpld's `generateKeyPair(KeyType::P256, seed)` reads
//! it, signing in the plain form (a DER `TxnSignature`, S low). The passkey
//! form, a WebAuthn assertion in a `PasskeySignature`, under AlphaNet's
//! numbering (the options' or AlphaNet's own):
//!
//! ```text
//! ... -- passkey-sign <seed> '<tx json>' [<rp id> <origin> <credential id hex>]
//!                                            the SDK as a software authenticator: the
//!                                            transaction with its PasskeySignature
//!                                            (defaults wallet.example, its https origin,
//!                                            and the first 16 bytes of SHA-256 of the key)
//! ... -- passkey-challenge <public key hex> '<tx json>'
//!                                            for an outside authenticator: the transaction
//!                                            with that SigningPubKey, its signing data and
//!                                            the challenge (base64url, no padding)
//! ... -- passkey-assemble '<tx json>' <credential id hex> <authenticator data hex>
//!                         <client data json hex> <signature hex>
//!                                            the transaction (as passkey-challenge gave it)
//!                                            with that authenticator's assertion, S made
//!                                            low (`s_was_high`), checked as xrpld checks it
//! ```
//!
//! Each answers `tx_json`, `tx_blob`, `hash` and `verify` (the SDK's
//! `verify_transaction`), except `passkey-challenge`.
//!
//! For load runs (GAP D, the performance runs), many transactions signed in
//! one process, each seed's keys made once:
//!
//! ```text
//! ... -- bulk-sign <key type> [--threads N] [--verify]
//!                                            standard input: one {"seed", "tx"} a line (key
//!                                            type uov: also {"seed", "op": "uov-pqkeyset-a",
//!                                            "tx"}); standard output: {"i", "tx_blob", "hash"}
//!                                            a line, in input order ("verify" too with
//!                                            --verify), then a summary line
//! ```
//!
//! The seeds come only on standard input; no line written, and no error,
//! holds one.
//!
//! AlphaNet's `c755b98` (XRPLF's `xrplf/paychan-key-move`,
//! `xrplf/quantum-sunset` and `xrplf/confidential-balance-move`), under
//! AlphaNet's numbering (the options' or AlphaNet's own). Every seed and
//! secret comes on standard input only, and none is printed; a file of a
//! program's input (secret) is written new, 0600:
//!
//! ```text
//! ... -- rotate-sign <key type> '<tx json>'  PaymentChannelRotate, checked and signed;
//!                                            stdin: the channel source's seed
//! ... -- recover-binding '<tx json>' [--server-network-id N]
//!                                            QuantumRecover's binding (the network ID: the
//!                                            option, else NetworkID, else --network-id's, else 0)
//! ... -- recover-input <secp256k1|ed25519|ed25519-secret> '<tx json>' --out <path>
//!                      [--server-network-id N]
//!                                            the seed proof program's input (form, witness,
//!                                            binding: 49 or 65 bytes); stdin: the old key's
//!                                            family seed (or 64 hex digits of an Ed25519
//!                                            secret); answers the account it proves
//! ... -- recover-sign <key type> '<tx json>' --proof <receipt file> [--owner-reserve drops]
//!                     [--server-network-id N]
//!                                            QuantumRecover with that ZKProof, priced at one
//!                                            owner reserve, checked and signed by Account's
//!                                            master key; stdin: Account's seed; with
//!                                            zk-receipts, proof_check is the receipt's check
//! ... -- recover-verify <binding hex> --proof <receipt file>     (zk-receipts)
//! ... -- migrate-binding '<tx json>' '<MPToken>' '<MPTokenIssuance>'
//! ... -- migrate-witness '<tx json>' '<MPToken>' '<MPTokenIssuance>' --out <path>
//!                                            (lattice) a new lattice key, the whole EC balance
//!                                            encrypted to it and to the issuer, the key's
//!                                            register proof (context 254), and the migrate
//!                                            program's input: 28,357 public bytes, then 3,568
//!                                            secret ones; stdin: {"lattice_secret": <64 hex>,
//!                                            "ec_secret": <64 hex>, "spending": n, "inbox": n}
//! ... -- migrate-sign <key type> '<tx json>' --receipt <file> --register-proof <hex|@file>
//!                     [--base-fee drops] [--mptoken '<MPToken>' --issuance '<Issuance>']
//!                                            ConfidentialMPTMigrate: ZKProof = the receipt
//!                                            and the register proof, 35 base fees, checked
//!                                            (lattice) and signed; stdin: Account's seed
//! ... -- migrate-verify <binding hex> --receipt <file>           (zk-receipts)
//! ```

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use xrpl_core::address::{encode_key_token, KeyToken};
use xrpl_core::codec::definitions::{Definitions, ALPHANET_DEFINITIONS_JSON, ALPHANET_NETWORK_ID};
use xrpl_core::codec::{decode_transaction_binary, encode_for_signing, encode_transaction_json};
use xrpl_core::crypto::pq_key::{self, AccountReference, PqKeys, PqPublicKeyEntry};
use xrpl_core::crypto::signing::public_key_to_account_id;
use xrpl_core::crypto::{
    dilithium, sign_for_multisigning, sign_payment_channel_claim, sign_transaction, uov,
    verify_payment_channel_claim, verify_transaction, verify_transaction_with_keys, KeyType,
    Keypair, Seed, SignatureCheck, SigningKey,
};
use xrpl_core::hashes::{keylet, transaction_id};
use xrpl_core::ledger::{transaction_tree_hash, verify_ledger_response, witness_separated_blob};
use xrpl_core::manifest;
use xrpl_core::transaction::loan::{self, SigningRules};
use xrpl_core::transaction::{batch, cost, pq_key_set, sponsor};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

thread_local! {
    /// The numbering the options chose for this run (None: each command's
    /// own default). Per thread, so the tests can run side by side.
    static CHOSEN: std::cell::RefCell<Option<Definitions>> = const { std::cell::RefCell::new(None) };
}

/// The AlphaNet numbering the options chose (`--profile alphanet`,
/// `--network-id 24100`), bound to its network; None without them.
fn chosen() -> Option<Definitions> {
    CHOSEN.with(|c| c.borrow().clone())
}

/// `args` without the numbering options, and the numbering they choose.
fn numbering_options(args: &[String]) -> Result<(Vec<String>, Option<Definitions>)> {
    let (mut rest, mut profile, mut network) = (Vec::new(), None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--profile" => {
                profile = Some(
                    it.next()
                        .ok_or("--profile needs alphanet or develop")?
                        .clone(),
                )
            }
            "--network-id" => {
                let id: u32 = it.next().ok_or("--network-id needs a number")?.parse()?;
                network = Some(id);
            }
            _ => rest.push(a.clone()),
        }
    }
    let alphanet = match profile.as_deref() {
        Some("alphanet") => true,
        Some("develop") => false,
        Some(other) => return Err(format!("--profile is alphanet or develop, got {other}").into()),
        None => network == Some(ALPHANET_NETWORK_ID),
    };
    let chosen = match (alphanet, network) {
        (false, Some(id)) if id != ALPHANET_NETWORK_ID && profile.is_none() => {
            return Err(format!(
                "--network-id {id} names no numbering: add --profile alphanet for a network that \
                 runs AlphaNet's code (or --profile develop)"
            )
            .into())
        }
        (false, Some(ALPHANET_NETWORK_ID)) => {
            return Err("--profile develop with AlphaNet's --network-id 24100".into())
        }
        (false, _) => None,
        (true, None | Some(ALPHANET_NETWORK_ID)) => Some(Definitions::alphanet().clone()),
        (true, Some(id)) => Some(Definitions::alphanet().clone().for_network(id)),
    };
    Ok((rest, chosen))
}

fn keys_json(seed: &Seed) -> Result<Value> {
    let keys = Keypair::from_seed(seed)?;
    Ok(json!({
        "seed": seed.to_base58().as_str(),
        "seed_hex": hex::encode_upper(seed.as_bytes()),
        "key_type": "dilithium",
        "address": keys.classic_address(),
        "public_key": hex::encode_upper(keys.public_key()),
        "public_key_len": keys.public_key().len(),
    }))
}

/// The length in bytes of a hex field of `tx`, 0 when it is absent.
fn hex_len(tx: &Value, field: &str) -> usize {
    tx.get(field)
        .and_then(Value::as_str)
        .map_or(0, |s| s.len() / 2)
}

fn seed(s: &str) -> Result<Seed> {
    Ok(Seed::from_base58_with_type(s, KeyType::Dilithium)?)
}

/// The keys of a seed of the named type (`secp256k1`, `ed25519`, `dilithium`,
/// `uov`, with the `falcon` feature `falcon`, with `mldsa65` `ml-dsa-65`, with
/// `slhdsa` `sphincs`, with `passkey` `p256`).
fn typed_keys(seed: &str, key_type: &str) -> Result<Keypair> {
    let key_type = match key_type {
        "secp256k1" => KeyType::Secp256k1,
        "ed25519" => KeyType::Ed25519,
        "dilithium" => KeyType::Dilithium,
        "uov" => KeyType::Uov,
        #[cfg(feature = "falcon")]
        "falcon" => KeyType::Falcon,
        #[cfg(not(feature = "falcon"))]
        "falcon" => return Err("key type falcon: build with --features falcon".into()),
        #[cfg(feature = "mldsa65")]
        "ml-dsa-65" => KeyType::MlDsa65,
        #[cfg(not(feature = "mldsa65"))]
        "ml-dsa-65" => return Err("key type ml-dsa-65: build with --features mldsa65".into()),
        #[cfg(feature = "slhdsa")]
        "sphincs" => KeyType::Sphincs,
        #[cfg(not(feature = "slhdsa"))]
        "sphincs" => return Err("key type sphincs: build with --features slhdsa".into()),
        #[cfg(feature = "shrincs")]
        "shrincs" => KeyType::Shrincs,
        #[cfg(not(feature = "shrincs"))]
        "shrincs" => return Err("key type shrincs: build with --features shrincs".into()),
        #[cfg(feature = "passkey")]
        "p256" => KeyType::P256,
        #[cfg(not(feature = "passkey"))]
        "p256" => return Err("key type p256: build with --features passkey".into()),
        other => return Err(format!("unknown key type {other}").into()),
    };
    Ok(Keypair::from_seed(&Seed::from_base58_with_type(
        seed, key_type,
    )?)?)
}

/// Argument `i`; `@<path>` is read from that file.
fn arg(args: &[String], i: usize, what: &str) -> Result<String> {
    let a = args
        .get(i)
        .cloned()
        .ok_or_else(|| format!("missing argument: {what}"))?;
    match a.strip_prefix('@') {
        Some(path) => Ok(std::fs::read_to_string(path)?),
        None => Ok(a),
    }
}

fn check_name(check: &SignatureCheck) -> String {
    match check {
        SignatureCheck::Valid => "Valid".into(),
        SignatureCheck::Invalid => "Invalid".into(),
        SignatureCheck::Unresolved { key_ids } => format!(
            "Unresolved({})",
            key_ids
                .iter()
                .map(hex::encode_upper)
                .collect::<Vec<_>>()
                .join(",")
        ),
        _ => "unknown".into(),
    }
}

/// A signed transaction, with what the referee compares. The library knows a `LoanSet`'s
/// `CounterpartySignature` only: on another type that takes one ([`COUNTERSIGNED`]) the checks are
/// of the other signatures, none of which covers it.
fn signed_json(signed: &Value, own_keys: &[Vec<u8>]) -> Result<Value> {
    let blob = encode_transaction_json(signed)?;
    let mut checked = signed.clone();
    if countersigned(signed) {
        if let Some(fields) = checked.as_object_mut() {
            fields.remove("CounterpartySignature");
        }
    }
    let with_keys = verify_transaction_with_keys(&checked, &PqKeys::new(own_keys.to_vec()))?;
    let without_keys = verify_transaction_with_keys(&checked, &PqKeys::default())?;
    Ok(json!({
        "tx_json": signed,
        "tx_blob": hex::encode_upper(&blob),
        "hash": transaction_id(&blob).to_string(),
        "signing_pub_key": signed.get("SigningPubKey").cloned().unwrap_or(Value::Null),
        "check_with_own_key": check_name(&with_keys),
        "check_without_keys": check_name(&without_keys),
        "stored_blob": hex::encode_upper(witness_separated_blob(&blob)?),
    }))
}

/// `tx` with the fields of `extra` added.
fn merged(mut tx: Value, extra: &Value) -> Value {
    if let (Some(obj), Some(more)) = (tx.as_object_mut(), extra.as_object()) {
        for (k, v) in more {
            obj.insert(k.clone(), v.clone());
        }
    }
    tx
}

fn pq_extra(keys: &Keypair) -> Result<Value> {
    let id = pq_key::key_id(keys.public_key())?;
    Ok(json!({
        "key_id": hex::encode_upper(id),
        "reference": hex::encode_upper(pq_key::account_reference(&id)),
        "pq_entry_index": keylet::pq_public_key(&id).to_string(),
        "key_form_len": pq_key::KEY_FORM_LEN,
    }))
}

/// Seconds between the Unix epoch and the XRP Ledger's (2000-01-01).
const RIPPLE_EPOCH_UNIX: u64 = 946_684_800;

/// `vl-sign <master seed> <master key type> <signing seed> <signing key type> <manifest
/// sequence> '<blob json>' [--unchecked]`: a validator list signed by a publisher whose
/// manifest names the two keys, in the shape `validator-keys sign_list` writes (version 1):
/// `public_key` (the master key as `xrpld` names it: a UOV key form by its `F2` reference),
/// `manifest` (base64), `blob` (base64 of the list's JSON) and `signature` (hex: the signing
/// key's signature over the raw blob bytes, as `ValidatorList::verify` checks it,
/// `ValidatorList.cpp:1620-1717` of xrpld 5f17c29). The blob must hold what `xrpld` reads: a
/// `sequence`, an `expiration` (unsigned, Ripple-epoch seconds) and a `validators` array. An
/// expired list is signed all the same, and `expired` says so.
///
/// `--unchecked` makes the document even when the SDK refuses the manifest (an ML-DSA-65
/// key, which no manifest names, `Manifest.cpp:74-86`): the fields are signed by hand, and
/// `sdk_refused` carries the SDK's reason. Only for a drill's refusals.
fn vl_sign(args: &[String]) -> Result<Value> {
    let master = typed_keys(
        &arg(args, 2, "master seed")?,
        &arg(args, 3, "master key type")?,
    )?;
    let signing = typed_keys(
        &arg(args, 4, "signing seed")?,
        &arg(args, 5, "signing key type")?,
    )?;
    let sequence: u32 = arg(args, 6, "manifest sequence")?.parse()?;
    let list: Value = serde_json::from_str(&arg(args, 7, "blob json")?)?;
    let unchecked = args
        .get(8..)
        .unwrap_or_default()
        .iter()
        .any(|a| a == "--unchecked");
    let number = |field: &str| {
        list.get(field)
            .and_then(Value::as_u64)
            .ok_or_else(|| format!("the blob needs an unsigned {field}"))
    };
    number("sequence")?;
    let expiration = number("expiration")?;
    if !list.get("validators").is_some_and(Value::is_array) {
        return Err("the blob needs a validators array".into());
    }
    let (manifest_bytes, sdk_refused) =
        match manifest::sign_manifest(&master, &signing, sequence, None) {
            Ok(bytes) => (bytes, None),
            Err(e) if unchecked => {
                let mut fields = Map::new();
                fields.insert(
                    "PublicKey".into(),
                    json!(hex::encode_upper(SigningKey::verifying_key(&master))),
                );
                fields.insert(
                    "SigningPubKey".into(),
                    json!(hex::encode_upper(SigningKey::verifying_key(&signing))),
                );
                fields.insert("Sequence".into(), json!(sequence));
                let data = manifest::manifest_signing_data(&Value::Object(fields.clone()))?;
                let signature = SigningKey::sign_signing_data(&signing, &data)?;
                let master_signature = SigningKey::sign_signing_data(&master, &data)?;
                fields.insert("Signature".into(), json!(hex::encode_upper(signature)));
                fields.insert(
                    "MasterSignature".into(),
                    json!(hex::encode_upper(master_signature)),
                );
                (
                    encode_transaction_json(&Value::Object(fields))?,
                    Some(e.to_string()),
                )
            }
            Err(e) => return Err(e.into()),
        };
    let master_key = hex::decode(
        manifest::decode_manifest(&manifest_bytes)?
            .get("PublicKey")
            .and_then(Value::as_str)
            .ok_or("the manifest has no PublicKey")?,
    )?;
    let publisher_key = manifest::manifest_key_name(&master_key);
    let blob = serde_json::to_vec(&list)?;
    let signature = SigningKey::sign_signing_data(&signing, &blob)?;
    let signature_verifies = xrpl_core::crypto::verify_signing_data(
        SigningKey::verifying_key(&signing),
        &blob,
        &signature,
    )?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_secs()
        .saturating_sub(RIPPLE_EPOCH_UNIX);
    // The keys in sorted order, so the document reads the same with or without serde_json's
    // preserve_order.
    let mut vl = Map::new();
    vl.insert("blob".into(), json!(base64(&blob)));
    vl.insert("manifest".into(), json!(base64(&manifest_bytes)));
    vl.insert(
        "public_key".into(),
        json!(hex::encode_upper(&publisher_key)),
    );
    vl.insert("signature".into(), json!(hex::encode_upper(&signature)));
    vl.insert("version".into(), json!(1));
    Ok(json!({
        "vl": vl,
        "publisher_key": hex::encode_upper(&publisher_key),
        "publisher_key_len": publisher_key.len(),
        "manifest_len": manifest_bytes.len(),
        "blob_len": blob.len(),
        "signature_len": signature.len(),
        "verify": manifest::verify_manifest(&manifest_bytes)? && signature_verifies,
        "expired": expiration <= now,
        "unchecked": unchecked,
        "sdk_refused": sdk_refused,
    }))
}

/// Standard base64 with padding (RFC 4648 §4), as `xrpld`'s `base64Decode`
/// reads a validator token and the manifest inside it.
fn base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let digit = |sextet: u32| {
        let at = usize::try_from(sextet & 63).unwrap_or(0);
        char::from(ALPHABET.get(at).copied().unwrap_or(b'A'))
    };
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let n = (b(0) << 16) | (b(1) << 8) | b(2);
        out.push(digit(n >> 18));
        out.push(digit(n >> 12));
        out.push(if chunk.len() > 1 { digit(n >> 6) } else { '=' });
        out.push(if chunk.len() > 2 { digit(n) } else { '=' });
    }
    out
}

/// A key's public parts: hex, its node-public token (as `[validators]` lists
/// it; `null` for a UOV key, which has no token), and for an ML-DSA-44 key its
/// key id and both references.
fn public_json(keys: &Keypair) -> Result<Value> {
    let public_key = keys.public_key();
    let mut out = Map::new();
    out.insert("address".into(), json!(keys.classic_address()));
    out.insert("public_key".into(), json!(hex::encode_upper(public_key)));
    out.insert("public_key_len".into(), json!(public_key.len()));
    out.insert(
        "node_public".into(),
        json!(encode_key_token(KeyToken::NodePublic, public_key)
            .ok()
            .map(|t| t.as_str().to_owned())),
    );
    if public_key.len() == dilithium::PUBLIC_KEY_LEN {
        let id = pq_key::key_id(public_key)?;
        out.insert("key_id".into(), json!(hex::encode_upper(id)));
        out.insert(
            "account_reference".into(),
            json!(hex::encode_upper(pq_key::account_reference(&id))),
        );
        out.insert(
            "validator_reference".into(),
            json!(hex::encode_upper(pq_key::validator_reference(public_key)?)),
        );
        out.insert(
            "pq_entry_index".into(),
            json!(keylet::pq_public_key(&id).to_string()),
        );
    }
    Ok(Value::Object(out))
}

/// One `<seed>:<key type>:<account>:<key|ref>` of `batch-signers`.
fn batch_signer(
    batch_tx: &Value,
    spec: &str,
) -> Result<xrpl_core::transaction::models::BatchSigner> {
    let parts: Vec<&str> = spec.split(':').collect();
    let [seed, key_type, account, mode] = parts.as_slice() else {
        return Err(
            format!("a signer is <seed>:<key type>:<account>:<key|ref>, got {spec}").into(),
        );
    };
    let keys = typed_keys(seed, key_type)?;
    Ok(match *mode {
        "key" => batch::sign_batch_as(batch_tx, account, &keys)?,
        "ref" => batch::sign_batch_as(batch_tx, account, &AccountReference::new(keys)?)?,
        other => return Err(format!("signer mode is key or ref, got {other}").into()),
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode_upper(Sha256::digest(bytes))
}

/// A UOV seed: a family seed (`s…`), as `xrpld` reads one with `key_type: uov`.
fn uov_keys(seed: &str) -> Result<Keypair> {
    typed_keys(seed, "uov")
}

/// An injected stream of UOV salts (`--salt <hex>`): each UOV signature takes
/// the next [`uov::SALT_LEN`] bytes.
struct SaltStream {
    bytes: Vec<u8>,
    used: std::cell::Cell<usize>,
}

impl SaltStream {
    fn new(text: &str) -> Result<Self> {
        let bytes = hex::decode(text.trim())?;
        if bytes.is_empty() || bytes.len() % uov::SALT_LEN != 0 {
            return Err(format!(
                "--salt takes whole salts of {} bytes, got {} bytes",
                uov::SALT_LEN,
                bytes.len()
            )
            .into());
        }
        Ok(Self {
            bytes,
            used: std::cell::Cell::new(0),
        })
    }

    /// The next salt.
    fn next_salt(&self) -> std::result::Result<[u8; uov::SALT_LEN], xrpl_core::CoreError> {
        let used = self.used.get();
        let salt = self
            .bytes
            .get(used..used + uov::SALT_LEN)
            .and_then(|s| <[u8; uov::SALT_LEN]>::try_from(s).ok())
            .ok_or_else(|| {
                xrpl_core::CoreError::SigningFailed(format!(
                    "the --salt stream ran out after {} signatures",
                    used / uov::SALT_LEN
                ))
            })?;
        self.used.set(used + uov::SALT_LEN);
        Ok(salt)
    }

    fn report(&self) -> Value {
        let used = self.used.get();
        json!({"salt_used": used, "salt_left": self.bytes.len() - used})
    }
}

/// A UOV key pair that signs as it always does, except that it takes its salt
/// from the injected stream when there is one.
struct SaltSigner<'a> {
    keys: &'a Keypair,
    salts: Option<&'a SaltStream>,
}

impl SigningKey for SaltSigner<'_> {
    fn public_key(&self) -> &[u8] {
        self.keys.public_key()
    }

    fn verifying_key(&self) -> &[u8] {
        self.keys.verifying_key()
    }

    fn sign_signing_data(&self, data: &[u8]) -> std::result::Result<Vec<u8>, xrpl_core::CoreError> {
        match self.salts {
            // A UOV key's private key is its 32-byte seed.
            Some(salts) => uov::sign_with_salt(self.keys.private_key(), data, &salts.next_salt()?),
            None => self.keys.sign_signing_data(data),
        }
    }
}

/// `args` without `--salt <hex>` after the command, and the stream.
fn take_salts(args: &[String]) -> Result<(Vec<String>, Option<SaltStream>)> {
    if args.get(2).map(String::as_str) != Some("--salt") {
        return Ok((args.to_vec(), None));
    }
    let salts = SaltStream::new(&arg(args, 3, "salt hex")?)?;
    let rest = args
        .iter()
        .take(2)
        .chain(args.iter().skip(4))
        .cloned()
        .collect();
    Ok((rest, Some(salts)))
}

/// The public parts of a seed's UOV keys, and where they sit on AlphaNet's
/// ledger. The 32-byte UOV seed (SHA-512Half of the family seed's 16 bytes)
/// is a secret: only its SHA-256 is printed.
fn uov_keys_json(seed: &Seed) -> Result<Value> {
    let keys = Keypair::from_seed(seed)?;
    let form = keys.verifying_key();
    let id = pq_key::key_id(form)?;
    let validator = pq_key::validator_reference(form)?;
    Ok(json!({
        "seed": seed.to_base58().as_str(),
        "key_type": "uov",
        "address": keys.classic_address(),
        "public_key": hex::encode_upper(keys.public_key()),
        "public_key_len": keys.public_key().len(),
        "key_id": hex::encode_upper(id),
        "reference": hex::encode_upper(pq_key::account_reference(&id)),
        "validator_reference": hex::encode_upper(validator),
        "node_id": hex::encode_upper(public_key_to_account_id(&validator)),
        "key_form": hex::encode_upper(form),
        "key_form_len": form.len(),
        "key_form_sha256": sha256_hex(form),
        "private_key_sha256": sha256_hex(keys.private_key()),
        "private_key_len": keys.private_key().len(),
        "pq_entry_index": keylet::pq_public_key(&id).to_string(),
        "manifest_entry_index": keylet::manifest(&validator).to_string(),
    }))
}

/// Where a UOV key sits: its key id, F1 reference and `PQPublicKey` entry.
fn uov_extra(keys: &Keypair) -> Result<Value> {
    let id = pq_key::key_id(keys.verifying_key())?;
    Ok(json!({
        "key_id": hex::encode_upper(id),
        "reference": hex::encode_upper(pq_key::account_reference(&id)),
        "pq_entry_index": keylet::pq_public_key(&id).to_string(),
        "key_form_len": keys.verifying_key().len(),
    }))
}

/// A lookup that answers from `xrpld`'s own `PQPublicKey` entries.
fn entries_lookup(nodes: &[Value]) -> Result<impl Fn(&[u8; 20]) -> Option<PqPublicKeyEntry>> {
    let entries = nodes
        .iter()
        .map(PqPublicKeyEntry::from_json)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(move |id: &[u8; 20]| {
        entries
            .iter()
            .find(|e| e.verifying_key_for(id).is_some())
            .cloned()
    })
}

/// A manifest and what the referee compares about it.
fn manifest_json(bytes: &[u8]) -> Result<Value> {
    let decoded = manifest::decode_manifest(bytes)?;
    let key = |field: &str| -> Result<Option<Vec<u8>>> {
        Ok(match decoded.get(field).and_then(Value::as_str) {
            Some(h) => Some(hex::decode(h)?),
            None => None,
        })
    };
    let master = key("PublicKey")?.ok_or("a manifest without PublicKey")?;
    let master_name = manifest::manifest_key_name(&master);
    let signing = key("SigningPubKey")?;
    let signing_name = signing.as_deref().map(manifest::manifest_key_name);
    Ok(json!({
        "manifest": hex::encode_upper(bytes),
        "manifest_len": bytes.len(),
        "manifest_sha256": sha256_hex(bytes),
        "verify": manifest::verify_manifest(bytes)?,
        "sequence": decoded.get("Sequence").cloned().unwrap_or(Value::Null),
        "master_public_key": hex::encode_upper(&master),
        "master_public_key_len": master.len(),
        "master_key_name": hex::encode_upper(&master_name),
        "signing_public_key": signing.as_deref().map(hex::encode_upper),
        "signing_public_key_len": signing.as_deref().map(<[u8]>::len),
        "signing_key_name": signing_name.as_deref().map(hex::encode_upper),
        "master_account": manifest::set_manifest_account(bytes)?.to_string(),
        "fee_at_base_10": manifest::set_manifest_fee_drops(10, bytes.len()),
        "master_entry_index": keylet::manifest(&master_name).to_string(),
        "signing_entry_index": signing_name.as_deref().map(|n| keylet::manifest(n).to_string()),
    }))
}

/// The entries of `server` that are absent from, or differ in, `bundled`
/// (one section of `server_definitions`), and the count of equal ones.
fn compare_section(server: &Value, bundled: &Value) -> Value {
    let (mut same, mut differ, mut only_server) = (0usize, Vec::new(), Vec::new());
    let mut only_bundled = 0usize;
    match (server, bundled) {
        (Value::Object(s), Value::Object(b)) => {
            for (name, v) in s {
                match b.get(name) {
                    Some(w) if w == v => same += 1,
                    Some(w) => differ.push(json!({"name": name, "server": v, "alphanet": w})),
                    None => only_server.push(json!({"name": name, "server": v})),
                }
            }
            only_bundled = b.keys().filter(|k| !s.contains_key(*k)).count();
        }
        (Value::Array(s), Value::Array(b)) => {
            // FIELDS: [name, {nth, type, isSigningField, isSerialized, isVLEncoded}]
            let named = |a: &Vec<Value>| -> Map<String, Value> {
                a.iter()
                    .filter_map(|e| Some((e.get(0)?.as_str()?.to_owned(), e.get(1)?.clone())))
                    .collect()
            };
            return compare_section(&Value::Object(named(s)), &Value::Object(named(b)));
        }
        _ => {}
    }
    json!({"same": same, "differ": differ, "only_server": only_server, "only_alphanet": only_bundled})
}

/// The post-quantum items of AlphaNet's numbering.
const PQ_ITEMS: [(&str, &[&str]); 4] = [
    ("TRANSACTION_TYPES", &["PQKeySet", "SetManifest"]),
    ("LEDGER_ENTRY_TYPES", &["PQPublicKey", "Manifest"]),
    (
        "TRANSACTION_RESULTS",
        &[
            "terNO_PQ_KEY",
            "telMANIFEST_FEE_MISMATCH",
            "tefPAST_MANIFEST_SEQ",
            "tefREVOKED_MANIFEST",
            "tefMANIFEST_KEY_IN_USE",
        ],
    ),
    (
        "FIELDS",
        &[
            "PQPublicKeyType",
            "PQKeyID",
            "PQPublicKeyData",
            "PQPublicKey",
            "PQKeySignature",
            "ManifestID",
            "Manifest",
        ],
    ),
];

/// A section of a `server_definitions` answer (`null` when it has none).
fn section_of<'a>(answer: &'a Value, name: &str) -> &'a Value {
    answer.get(name).unwrap_or(&Value::Null)
}

/// One item of a `server_definitions` section, by name.
fn section_item(section: &Value, name: &str) -> Value {
    match section {
        Value::Object(m) => m.get(name).cloned().unwrap_or(Value::Null),
        Value::Array(a) => a
            .iter()
            .find(|e| e.get(0).and_then(Value::as_str) == Some(name))
            .and_then(|e| e.get(1).cloned())
            .unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

/// The UOV commands, run inside AlphaNet's definitions; `--salt <hex>` right
/// after `uov-sign`, `uov-msign` or `uov-pqkeyset-a` gives their salts.
fn run_uov(cmd: &str, args: &[String]) -> Result<Value> {
    let (args, salts) = take_salts(args)?;
    if salts.is_some() && !matches!(cmd, "uov-sign" | "uov-msign" | "uov-pqkeyset-a") {
        return Err(format!("{cmd} takes no --salt").into());
    }
    let out = run_uov_command(cmd, &args, salts.as_ref())?;
    Ok(match salts {
        Some(salts) => merged(out, &salts.report()),
        None => out,
    })
}

fn run_uov_command(cmd: &str, args: &[String], salts: Option<&SaltStream>) -> Result<Value> {
    match cmd {
        "uov-keygen" => uov_keys_json(&Seed::generate_with_type(KeyType::Uov)),
        "uov-derive" => uov_keys_json(&Seed::from_base58_with_type(
            &arg(args, 2, "seed")?,
            KeyType::Uov,
        )?),
        "uov-sign" => {
            let keys = uov_keys(&arg(args, 2, "seed")?)?;
            let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
            // A UOV key signs by its reference: SigningPubKey = F1 ‖ key id.
            let signed = sign_transaction(&tx, &SaltSigner { keys: &keys, salts })?;
            let out = merged(
                signed_json(&signed, &[keys.verifying_key().to_vec()])?,
                &json!({"signature_len": hex_len(&signed, "TxnSignature")}),
            );
            Ok(merged(out, &uov_extra(&keys)?))
        }
        "uov-msign" => {
            let keys = uov_keys(&arg(args, 2, "seed")?)?;
            let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
            let entry = sign_for_multisigning(
                &tx,
                &keys.classic_address(),
                &SaltSigner { keys: &keys, salts },
            )?;
            Ok(json!({ "Signer": entry }))
        }
        "uov-pqkeyset-a" => {
            let keys = uov_keys(&arg(args, 2, "seed")?)?;
            let fields: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
            let account = fields
                .get("Account")
                .and_then(Value::as_str)
                .ok_or("no Account")?;
            let tx = merged(
                pq_key_set::publish_key(account, keys.verifying_key())?,
                &fields,
            );
            let signed =
                pq_key_set::sign_with_published_key(&tx, &SaltSigner { keys: &keys, salts })?;
            pq_key_set::check_pq_key_set(&signed)?;
            Ok(merged(signed_json(&signed, &[])?, &uov_extra(&keys)?))
        }
        "uov-pqkeyset-b" => {
            let pq = uov_keys(&arg(args, 2, "uov seed")?)?;
            let sender = typed_keys(
                &arg(args, 3, "sender seed")?,
                &arg(args, 4, "sender key type")?,
            )?;
            let fields: Value = serde_json::from_str(&arg(args, 5, "tx json")?)?;
            let account = fields
                .get("Account")
                .and_then(Value::as_str)
                .ok_or("no Account")?;
            let tx = merged(
                merged(
                    pq_key_set::publish_key(account, pq.verifying_key())?,
                    &fields,
                ),
                &json!({"SigningPubKey": hex::encode_upper(sender.public_key())}),
            );
            let proven = pq_key_set::add_pq_key_signature(&tx, &pq)?;
            let signed = sign_transaction(&proven, &sender)?;
            pq_key_set::check_pq_key_set(&signed)?;
            let checks = json!({
                "verify": verify_transaction(&signed)?,
                "pq_key_signature_verifies": pq_key_set::verify_pq_key_signature(&signed)?,
                "pq_key_signature_len": hex_len(&signed, "PQKeySignature"),
            });
            Ok(merged(
                merged(signed_json(&signed, &[])?, &uov_extra(&pq)?),
                &checks,
            ))
        }
        "uov-pqdelete" => {
            let keys = typed_keys(&arg(args, 2, "seed")?, &arg(args, 3, "key type")?)?;
            let fields: Value = serde_json::from_str(&arg(args, 4, "tx json")?)?;
            let account = fields
                .get("Account")
                .and_then(Value::as_str)
                .ok_or("no Account")?;
            let key_id: [u8; 20] = hex::decode(arg(args, 5, "key id hex")?.trim())?
                .try_into()
                .map_err(|_| "a key id is 20 bytes")?;
            let tx = merged(pq_key_set::delete_key(account, &key_id)?, &fields);
            pq_key_set::check_pq_key_set(&tx)?;
            let own = if keys.key_type() == KeyType::Uov {
                vec![keys.verifying_key().to_vec()]
            } else {
                Vec::new()
            };
            signed_json(&sign_transaction(&tx, &keys)?, &own)
        }
        "uov-fee" => {
            let base: u64 = arg(args, 2, "base fee")?.parse()?;
            let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
            Ok(json!({ "fee_drops": cost::transaction_fee_drops(&tx, 0, base, 0)? }))
        }
        "uov-verify" => {
            let text = arg(args, 2, "blob hex")?;
            let blob = hex::decode(text.trim())?;
            let nodes = (3..args.len())
                .map(|i| -> Result<Value> {
                    Ok(serde_json::from_str::<Value>(&arg(args, i, "node json")?)?)
                })
                .collect::<Result<Vec<_>>>()?;
            let tx = decode_transaction_binary(&blob)?;
            let check = verify_transaction_with_keys(&tx, &entries_lookup(&nodes)?)?;
            Ok(json!({
                "tx_json": tx,
                "tx_blob": hex::encode_upper(&blob),
                "check": check_name(&check),
                "entries": nodes.len(),
                "signing_pub_key_len": hex_len(&tx, "SigningPubKey"),
                "reencodes_to_same_blob": encode_transaction_json(&tx)? == blob,
                "hash": transaction_id(&blob).to_string(),
            }))
        }
        "uov-forge-ref" => {
            // The signature stays; only the reference changes, to another published key.
            let blob = hex::decode(arg(args, 2, "blob hex")?.trim())?;
            let other = uov_keys(&arg(args, 3, "seed")?)?;
            let tx = merged(
                decode_transaction_binary(&blob)?,
                &json!({"SigningPubKey": hex::encode_upper(other.public_key())}),
            );
            let forged = encode_transaction_json(&tx)?;
            Ok(json!({
                "tx_json": tx,
                "tx_blob": hex::encode_upper(&forged),
                "hash": transaction_id(&forged).to_string(),
                "reference": hex::encode_upper(other.public_key()),
            }))
        }
        "uov-batch" => {
            let outer = typed_keys(&arg(args, 2, "seed")?, &arg(args, 3, "key type")?)?;
            let mut tx: Value = serde_json::from_str(&arg(args, 4, "batch json")?)?;
            let mut own = Vec::new();
            let mut signers = Vec::new();
            for i in 5..args.len() {
                let spec = arg(args, i, "signer")?;
                let parts: Vec<&str> = spec.split(':').collect();
                let [seed, key_type, account] = parts.as_slice() else {
                    return Err(
                        format!("a signer is <seed>:<key type>:<account>, got {spec}").into(),
                    );
                };
                let keys = typed_keys(seed, key_type)?;
                if keys.key_type() == KeyType::Uov {
                    own.push(keys.verifying_key().to_vec());
                }
                signers.push(batch::sign_batch_as(&tx, account, &keys)?);
            }
            if !signers.is_empty() {
                batch::add_batch_signers(&mut tx, signers)?;
            }
            if outer.key_type() == KeyType::Uov {
                own.push(outer.verifying_key().to_vec());
            }
            let signed = sign_transaction(&tx, &outer)?;
            let inner: Vec<Value> = batch::inner_transactions(&signed)?
                .into_iter()
                .map(|t| -> Result<Value> {
                    let b = encode_transaction_json(t)?;
                    Ok(json!({"hash": transaction_id(&b).to_string(), "tx_blob": hex::encode_upper(&b)}))
                })
                .collect::<Result<_>>()?;
            let ids: Vec<String> = batch::inner_transaction_ids(&signed)?
                .iter()
                .map(ToString::to_string)
                .collect();
            Ok(merged(
                signed_json(&signed, &own)?,
                &json!({"inner_transactions": inner, "inner_transaction_ids": ids}),
            ))
        }
        "uov-manifest" => {
            let master = typed_keys(
                &arg(args, 2, "master seed")?,
                &arg(args, 3, "master key type")?,
            )?;
            let signing = uov_keys(&arg(args, 4, "signing seed")?)?;
            let sequence: u32 = arg(args, 5, "sequence")?.parse()?;
            manifest_json(&manifest::sign_manifest(&master, &signing, sequence, None)?)
        }
        "uov-validator-token" => {
            // xrpld reads [validator_token] as base64 of {"manifest": base64,
            // "validation_secret_key": hex} (Manifest.cpp:398-438 at 8b755aec22). With
            // [validator_ephemeral_key_type] uov the secret is the 32-byte UOV seed,
            // SHA-512Half of the family seed's 16 bytes (seedFromFamilySeed,
            // PQPublicKey.cpp:609-613), and xrpld checks that it makes the manifest's
            // signing key (ValidatorKeys.cpp:109-158). The lab built these tokens by
            // hand from `uov-manifest` on 8 December (privnet/uov_keys.py); xrpld took them.
            let master = typed_keys(
                &arg(args, 2, "master seed")?,
                &arg(args, 3, "master key type")?,
            )?;
            let signing = uov_keys(&arg(args, 4, "signing seed")?)?;
            let sequence: u32 = arg(args, 5, "sequence")?.parse()?;
            let bytes = manifest::sign_manifest(&master, &signing, sequence, None)?;
            let token = json!({
                "manifest": base64(&bytes),
                "validation_secret_key": hex::encode_upper(signing.private_key()),
            });
            // How [validators] names the master: a UOV master by its 66-hex F2 reference
            // (UOV has no base58 form), any other by its node-public token.
            let validators_entry = if master.key_type() == KeyType::Uov {
                json!(hex::encode_upper(manifest::manifest_key_name(
                    master.verifying_key()
                )))
            } else {
                json!(encode_key_token(KeyToken::NodePublic, master.public_key())?.as_str())
            };
            Ok(merged(
                manifest_json(&bytes)?,
                &json!({
                    "validator_token": base64(token.to_string().as_bytes()),
                    "validator_ephemeral_key_type": "uov",
                    "validators_entry": validators_entry,
                    "master_key_type": format!("{:?}", master.key_type()).to_lowercase(),
                    "signing_validator_reference": hex::encode_upper(
                        pq_key::validator_reference(signing.verifying_key())?
                    ),
                    "validation_secret_key_len": signing.private_key().len(),
                    "validation_secret_key_sha256": sha256_hex(signing.private_key()),
                }),
            ))
        }
        "uov-revoke" => {
            let master = typed_keys(
                &arg(args, 2, "master seed")?,
                &arg(args, 3, "master key type")?,
            )?;
            manifest_json(&manifest::revoke_master_key(&master)?)
        }
        "uov-envelope" => {
            // canonicalSetManifest (SetManifest.cpp:69-101 at 8b755aec22): Account =
            // calcAccountID(master's name), Sequence 0, Fee, empty SigningPubKey and
            // TxnSignature, NetworkID above 1024, the manifest; nothing else.
            let bytes = hex::decode(arg(args, 2, "manifest hex")?.trim())?;
            let fee: u64 = arg(args, 3, "fee drops")?.parse()?;
            let tx = json!({
                "TransactionType": "SetManifest",
                "Account": manifest::set_manifest_account(&bytes)?.to_string(),
                "Sequence": 0,
                "Fee": fee.to_string(),
                "SigningPubKey": "",
                "TxnSignature": "",
                // AlphaNet's, or the network the numbering options name.
                "NetworkID": chosen()
                    .and_then(|d| d.network_id())
                    .unwrap_or(xrpl_core::codec::definitions::ALPHANET_NETWORK_ID),
                "Manifest": manifest::decode_manifest(&bytes)?,
            });
            let blob = encode_transaction_json(&tx)?;
            Ok(json!({
                "tx_json": tx,
                "tx_blob": hex::encode_upper(&blob),
                "hash": transaction_id(&blob).to_string(),
            }))
        }
        "uov-manifest-entry" => {
            let node: Value = serde_json::from_str(&arg(args, 2, "node json")?)?;
            let bytes = manifest::manifest_from_entry(&node)?;
            manifest_json(&bytes)
        }
        "uov-defs" => {
            let answer: Value = serde_json::from_str(&arg(args, 2, "server_definitions answer")?)?;
            let server = answer.get("result").unwrap_or(&answer).clone();
            let bundled: Value = serde_json::from_str(ALPHANET_DEFINITIONS_JSON)?;
            let alphanet = Definitions::alphanet();
            // Refused unless the answer hashes to the hash it carries.
            let read = Definitions::from_server_definitions(&server);
            let mut sections = Map::new();
            for name in [
                "TYPES",
                "LEDGER_ENTRY_TYPES",
                "TRANSACTION_TYPES",
                "TRANSACTION_RESULTS",
                "FIELDS",
            ] {
                sections.insert(
                    name.into(),
                    compare_section(section_of(&server, name), section_of(&bundled, name)),
                );
            }
            let mut pq = Vec::new();
            for (section, names) in PQ_ITEMS {
                for name in names {
                    let s = section_item(section_of(&server, section), name);
                    let b = section_item(section_of(&bundled, section), name);
                    pq.push(json!({"section": section, "name": name, "server": s,
                                   "alphanet": b, "equal": s == b && !s.is_null()}));
                }
            }
            Ok(json!({
                "sdk_reads_it": read.is_ok(),
                "sdk_error": read.as_ref().err().map(ToString::to_string),
                "server_hash": server.get("hash"),
                "sdk_hash": read.as_ref().ok().and_then(|d| d.hash().map(str::to_owned)),
                "sdk_profile": read.as_ref().ok().and_then(Definitions::profile).map(|p| format!("{p:?}")),
                "alphanet_hash": alphanet.hash(),
                "whole_hash_equal": read.as_ref().ok().and_then(Definitions::hash) == alphanet.hash(),
                "post_quantum": pq,
                "post_quantum_equal": pq.iter().all(|p| p.get("equal") == Some(&Value::Bool(true))),
                "sections": sections,
            }))
        }
        "uov-ledger-verify" => {
            let text = std::fs::read_to_string(arg(args, 2, "ledger json file")?)?;
            let answer: Value = serde_json::from_str(&text)?;
            let answer = answer.get("result").unwrap_or(&answer);
            let ledger = verify_ledger_response(answer)?;
            let txs: Vec<Value> = ledger
                .transactions
                .iter()
                .map(|t| {
                    let json = t.tx_json().unwrap_or(Value::Null);
                    json!({
                        "id": t.id.to_string(),
                        "type": json.get("TransactionType").cloned().unwrap_or(Value::Null),
                        "blob_hashes_to_id": transaction_id(&t.tx_blob) == t.id,
                    })
                })
                .collect();
            Ok(json!({
                "verified": true,
                "ledger_hash": ledger.hash.to_string(),
                "ledger_index": ledger.header.ledger_index,
                "transaction_hash": ledger.header.transaction_hash.to_string(),
                "transactions": txs,
            }))
        }
        other => Err(format!(
            "unknown command {other}: uov-keygen | uov-derive | uov-sign | uov-msign | \
             uov-pqkeyset-a | uov-pqkeyset-b | uov-pqdelete | uov-fee | uov-verify | \
             uov-forge-ref | uov-batch | uov-manifest | uov-validator-token | uov-revoke | uov-envelope | \
             uov-manifest-entry | uov-defs | uov-ledger-verify"
        )
        .into()),
    }
}

/// What the `falcon-*`, `mldsa65-*`, `slhdsa-*` and `shrincs-*` drill
/// commands share: the numbering a transaction asks for, and a signed
/// transaction's report.
#[cfg(any(
    feature = "falcon",
    feature = "mldsa65",
    feature = "slhdsa",
    feature = "shrincs"
))]
mod drill {
    use super::{hex_len, merged, signed_json, Result};
    use serde_json::{json, Value};
    use xrpl_core::codec::definitions::{Definitions, ALPHANET_NETWORK_ID};
    use xrpl_core::crypto::{verify_transaction, KeyType, Keypair};

    /// The numbering a transaction's `NetworkID` asks for: the one the
    /// numbering options chose, else AlphaNet's for 24100 and develop's
    /// otherwise. A command without a transaction passes `{}`.
    pub(super) fn numbering(tx: &Value) -> (Definitions, &'static str) {
        if let Some(chosen) = super::chosen() {
            return (chosen, "alphanet");
        }
        let id = tx.get("NetworkID").and_then(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        });
        if id == Some(u64::from(ALPHANET_NETWORK_ID)) {
            (Definitions::alphanet().clone(), "alphanet")
        } else {
            (Definitions::develop().clone(), "develop")
        }
    }

    /// A blob decoded under the chosen numbering, else develop's, then AlphaNet's
    /// (a blob for AlphaNet, NetworkID 24100, decodes only under its numbering).
    pub(super) fn decode_any(blob: &[u8]) -> Result<Value> {
        if let Some(chosen) = super::chosen() {
            return Ok(chosen.decode(blob)?);
        }
        Ok(Definitions::develop()
            .decode(blob)
            .or_else(|_| Definitions::alphanet().decode(blob))?)
    }

    /// Run `f` under the numbering `tx` asks for, and say which.
    pub(super) fn in_numbering(tx: &Value, f: impl FnOnce() -> Result<Value>) -> Result<Value> {
        let (definitions, name) = numbering(tx);
        Ok(merged(definitions.scope(f)?, &json!({ "numbering": name })))
    }

    /// A signed transaction, with what the referee compares, the SDK's own
    /// verdicts and the signature's length. `own_keys` are the verifying keys
    /// of the signers that sign by reference (a UOV key always, an ML-DSA-44
    /// key by `F1`), with which `check_with_own_key` resolves them; `verify`
    /// is `verify_transaction`'s answer, or its error when a reference has no
    /// key to resolve it.
    pub(super) fn signed(tx: &Value, own_keys: &[Vec<u8>]) -> Result<Value> {
        let verify = match verify_transaction(tx) {
            Ok(valid) => json!(valid),
            Err(e) => json!(format!("error: {e}")),
        };
        let checks = json!({
            "verify": verify,
            "signature_len": hex_len(tx, "TxnSignature"),
        });
        Ok(merged(signed_json(tx, own_keys)?, &checks))
    }

    /// The key that resolves `keys`' signatures by reference: its verifying
    /// key when it signs by reference (`by_reference`, or a UOV key, which
    /// always does).
    pub(super) fn own_key(keys: &Keypair, by_reference: bool) -> Option<Vec<u8>> {
        (by_reference || keys.key_type() == KeyType::Uov).then(|| keys.verifying_key().to_vec())
    }
}

/// The `falcon-*` commands (the `falcon` feature).
#[cfg(feature = "falcon")]
mod falcon_mode {
    use super::drill::{decode_any, in_numbering, own_key, signed};
    use super::{
        arg, base64, hex_len, manifest_json, merged, public_json, sha256_hex, typed_keys, Result,
    };
    use serde_json::{json, Value};
    use std::cell::RefCell;
    use xrpl_core::address::{encode_key_token, KeyToken};
    use xrpl_core::codec::encode_transaction_json;
    use xrpl_core::crypto::pq_key::{AccountReference, PqKeys};
    use xrpl_core::crypto::{
        falcon, sha512_half, sign_for_multisigning, sign_payment_channel_claim, sign_transaction,
        verify_payment_channel_claim, verify_transaction, verify_transaction_with_keys, KeyType,
        Keypair, Seed, SigningKey,
    };
    use xrpl_core::hashes::{keylet, transaction_id};
    use xrpl_core::manifest;
    use xrpl_core::transaction::batch;
    use xrpl_core::CoreError;

    /// The bytes one Falcon signature draws: a 40-byte nonce, then a 48-byte
    /// sampler seed (`pqclean.c:176, 191`).
    const DRAW: usize = 40 + 48;

    /// An injected random stream (`--random <hex>`): each Falcon signature
    /// takes the next [`DRAW`] bytes.
    struct RandomStream {
        bytes: Vec<u8>,
        used: RefCell<usize>,
    }

    impl RandomStream {
        fn new(text: &str) -> Result<Self> {
            let bytes = hex::decode(text.trim())?;
            if bytes.is_empty() || bytes.len() % DRAW != 0 {
                return Err(format!(
                    "--random takes whole draws of {DRAW} bytes (40 nonce + 48 sampler seed), \
                     got {} bytes",
                    bytes.len()
                )
                .into());
            }
            Ok(Self {
                bytes,
                used: RefCell::new(0),
            })
        }

        /// The next nonce and sampler seed.
        fn draw(&self) -> std::result::Result<([u8; 40], [u8; 48]), CoreError> {
            let mut used = self.used.borrow_mut();
            let next = self.bytes.get(*used..*used + DRAW).ok_or_else(|| {
                CoreError::SigningFailed(format!(
                    "the --random stream ran out after {} signatures",
                    *used / DRAW
                ))
            })?;
            let (nonce, seed) = next.split_at(40);
            *used += DRAW;
            Ok((
                nonce.try_into().unwrap_or([0; 40]),
                seed.try_into().unwrap_or([0; 48]),
            ))
        }

        fn report(&self) -> Value {
            let used = *self.used.borrow();
            json!({"random_used": used, "random_left": self.bytes.len() - used})
        }
    }

    /// A key pair that signs as it always does, except that a Falcon key
    /// takes its random bytes from the injected stream when there is one.
    struct Signer<'a> {
        keys: &'a Keypair,
        stream: Option<&'a RandomStream>,
    }

    impl<'a> Signer<'a> {
        fn new(keys: &'a Keypair, stream: Option<&'a RandomStream>) -> Self {
            Self { keys, stream }
        }
    }

    impl SigningKey for Signer<'_> {
        fn public_key(&self) -> &[u8] {
            self.keys.public_key()
        }

        fn verifying_key(&self) -> &[u8] {
            self.keys.verifying_key()
        }

        fn sign_signing_data(&self, data: &[u8]) -> std::result::Result<Vec<u8>, CoreError> {
            match self.stream {
                Some(stream) if self.keys.key_type() == KeyType::Falcon => {
                    let (nonce, sampler_seed) = stream.draw()?;
                    falcon::test_vectors::sign_with_randomness(
                        self.keys.private_key(),
                        data,
                        &nonce,
                        &sampler_seed,
                    )
                }
                _ => self.keys.sign_signing_data(data),
            }
        }
    }

    /// A Falcon seed's keys.
    fn falcon_keys(seed: &str) -> Result<Keypair> {
        typed_keys(seed, "falcon")
    }

    /// The public parts of a seed's Falcon keys, and SHA-256 digests of the
    /// secret ones (the 1281-byte key, and the `L9…` token `validation_create`
    /// answers with), so that a referee compares them without seeing them.
    fn keys_json(seed: &Seed) -> Result<Value> {
        let keys = Keypair::from_seed(seed)?;
        let public_key = keys.public_key();
        let node_private = encode_key_token(KeyToken::NodePrivate, keys.private_key())?;
        Ok(json!({
            "seed": seed.to_base58().as_str(),
            "seed_hex": hex::encode_upper(seed.as_bytes()),
            "key_type": "falcon",
            "address": keys.classic_address(),
            "public_key": hex::encode_upper(public_key),
            "public_key_len": public_key.len(),
            "public_key_hash": hex::encode_upper(sha512_half(public_key)),
            "node_public": encode_key_token(KeyToken::NodePublic, public_key)?.as_str(),
            "account_public": encode_key_token(KeyToken::AccountPublic, public_key)?.as_str(),
            "node_private_sha256": sha256_hex(node_private.as_str().as_bytes()),
            "private_key_sha256": sha256_hex(keys.private_key()),
            "private_key_len": keys.private_key().len(),
            "manifest_entry_index": keylet::manifest(public_key).to_string(),
        }))
    }

    /// `args` without `--random <hex>` after the command, and the stream.
    fn take_stream(args: &[String]) -> Result<(Vec<String>, Option<RandomStream>)> {
        if args.get(2).map(String::as_str) != Some("--random") {
            return Ok((args.to_vec(), None));
        }
        let stream = RandomStream::new(&arg(args, 3, "random stream hex")?)?;
        let rest = args
            .iter()
            .take(2)
            .chain(args.iter().skip(4))
            .cloned()
            .collect();
        Ok((rest, Some(stream)))
    }

    /// One `<seed>:<key type>[:<key|ref>]` of `falcon-multisign`: the
    /// signer's account ID, its `Signer` object, and the key that resolves
    /// it when it signs by reference.
    fn multisigner(
        tx: &Value,
        spec: &str,
        stream: Option<&RandomStream>,
    ) -> Result<([u8; 20], Value, Option<Vec<u8>>)> {
        let parts: Vec<&str> = spec.split(':').collect();
        let (seed, key_type, mode) = match parts.as_slice() {
            [seed, key_type] => (*seed, *key_type, "key"),
            [seed, key_type, mode] => (*seed, *key_type, *mode),
            _ => {
                return Err(format!("a signer is <seed>:<key type>[:<key|ref>], got {spec}").into())
            }
        };
        let keys = typed_keys(seed, key_type)?;
        let account = keys.classic_address();
        let entry = match mode {
            "key" => sign_for_multisigning(tx, &account, &Signer::new(&keys, stream))?,
            "ref" => sign_for_multisigning(tx, &account, &AccountReference::new(keys.clone())?)?,
            other => return Err(format!("signer mode is key or ref, got {other}").into()),
        };
        Ok((
            xrpl_core::address::decode_account_id(&account)?,
            json!({ "Signer": entry }),
            own_key(&keys, mode == "ref"),
        ))
    }

    /// The blob with its `TxnSignature` broken in one of the ways `xrpld`
    /// must refuse (`FalconAlgorithm.cpp:51-61`; `pqclean.c:254-260`).
    fn forged(mut tx: Value, kind: &str) -> Result<Value> {
        let mut signature = hex::decode(
            tx.get("TxnSignature")
                .and_then(Value::as_str)
                .ok_or("no TxnSignature")?,
        )?;
        let zeros = signature.iter().rev().take_while(|b| **b == 0).count();
        match kind {
            // One bit in the middle of the signature.
            "flip" => {
                let middle = signature.len() / 2;
                let byte = signature.get_mut(middle).ok_or("an empty signature")?;
                *byte ^= 0x01;
            }
            // The unpadded compressed form, which PQClean alone takes.
            "unpadded" if zeros > 0 => signature.truncate(signature.len() - zeros),
            // A padding byte that is not zero.
            "nonzero-padding" if zeros > 0 => {
                let last = signature.last_mut().ok_or("an empty signature")?;
                *last = 0x01;
            }
            // Another header byte (0x39 is Falcon-512's).
            "header" => {
                let first = signature.first_mut().ok_or("an empty signature")?;
                *first ^= 0x01;
            }
            "unpadded" | "nonzero-padding" => {
                return Err("this signature has no padding byte to change".into())
            }
            other => {
                return Err(format!(
                    "forgery is flip, unpadded, nonzero-padding or header, got {other}"
                )
                .into())
            }
        }
        if let Some(obj) = tx.as_object_mut() {
            obj.insert("TxnSignature".into(), json!(hex::encode_upper(&signature)));
        }
        let blob = encode_transaction_json(&tx)?;
        Ok(json!({
            "kind": kind,
            "tx_json": tx,
            "tx_blob": hex::encode_upper(&blob),
            "hash": transaction_id(&blob).to_string(),
            "signature_len": signature.len(),
            "sdk_verify": match verify_transaction(&tx) {
                Ok(valid) => json!(valid),
                Err(e) => json!(format!("refused: {e}")),
            },
        }))
    }

    /// The `falcon-*` commands.
    pub(super) fn run(cmd: &str, args: &[String]) -> Result<Value> {
        let (args, stream) = take_stream(args)?;
        let args = args.as_slice();
        let stream = stream.as_ref();
        let out = match cmd {
            "falcon-keygen" => keys_json(&Seed::generate_with_type(KeyType::Falcon)),
            "falcon-derive" => keys_json(&Seed::from_base58_with_type(
                &arg(args, 2, "seed")?,
                KeyType::Falcon,
            )?),
            "falcon-sign" => {
                let keys = falcon_keys(&arg(args, 2, "seed")?)?;
                let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
                in_numbering(&tx, || {
                    signed(&sign_transaction(&tx, &Signer::new(&keys, stream))?, &[])
                })
            }
            "falcon-msign" => {
                let keys = falcon_keys(&arg(args, 2, "seed")?)?;
                let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
                in_numbering(&tx, || {
                    let entry = sign_for_multisigning(
                        &tx,
                        &keys.classic_address(),
                        &Signer::new(&keys, stream),
                    )?;
                    Ok(json!({ "Signer": entry }))
                })
            }
            "falcon-multisign" => {
                // Every signer signs with an empty SigningPubKey; the Signers go in
                // ascending account-ID order, as xrpld requires.
                let tx = merged(
                    serde_json::from_str(&arg(args, 2, "tx json")?)?,
                    &json!({"SigningPubKey": ""}),
                );
                in_numbering(&tx, || {
                    let mut entries = args
                        .get(3..)
                        .unwrap_or_default()
                        .iter()
                        .map(|spec| multisigner(&tx, spec, stream))
                        .collect::<Result<Vec<_>>>()?;
                    entries.sort_by_key(|(id, _, _)| *id);
                    let own: Vec<Vec<u8>> = entries
                        .iter()
                        .filter_map(|(_, _, key)| key.clone())
                        .collect();
                    let signers: Vec<Value> = entries.into_iter().map(|(_, e, _)| e).collect();
                    signed(&merged(tx.clone(), &json!({ "Signers": signers })), &own)
                })
            }
            "falcon-batch" => {
                let outer = typed_keys(&arg(args, 2, "seed")?, &arg(args, 3, "key type")?)?;
                let mut tx: Value = serde_json::from_str(&arg(args, 4, "batch json")?)?;
                let specs = (5..args.len())
                    .map(|i| arg(args, i, "signer"))
                    .collect::<Result<Vec<_>>>()?;
                in_numbering(&tx.clone(), || {
                    let mut signers = Vec::new();
                    let mut own: Vec<Vec<u8>> = own_key(&outer, false).into_iter().collect();
                    for spec in &specs {
                        let parts: Vec<&str> = spec.split(':').collect();
                        let [seed, key_type, account] = parts.as_slice() else {
                            return Err(format!(
                                "a signer is <seed>:<key type>:<account>, got {spec}"
                            )
                            .into());
                        };
                        let keys = typed_keys(seed, key_type)?;
                        signers.push(batch::sign_batch_as(
                            &tx,
                            account,
                            &Signer::new(&keys, stream),
                        )?);
                        own.extend(own_key(&keys, false));
                    }
                    if !signers.is_empty() {
                        batch::add_batch_signers(&mut tx, signers)?;
                    }
                    let outer_signed = sign_transaction(&tx, &Signer::new(&outer, stream))?;
                    let inner: Vec<Value> = batch::inner_transactions(&outer_signed)?
                        .into_iter()
                        .map(|t| -> Result<Value> {
                            let b = encode_transaction_json(t)?;
                            Ok(json!({
                                "hash": transaction_id(&b).to_string(),
                                "tx_blob": hex::encode_upper(&b),
                            }))
                        })
                        .collect::<Result<_>>()?;
                    let ids: Vec<String> = batch::inner_transaction_ids(&outer_signed)?
                        .iter()
                        .map(ToString::to_string)
                        .collect();
                    let batch_signers_verify = match batch::verify_batch_signers(&outer_signed) {
                        Ok(valid) => json!(valid),
                        Err(e) => json!(format!("error: {e}")),
                    };
                    let checks = json!({
                        "batch_signers_verify": batch_signers_verify,
                        "inner_transactions": inner,
                        "inner_transaction_ids": ids,
                    });
                    Ok(merged(signed(&outer_signed, &own)?, &checks))
                })
            }
            "falcon-claim" => {
                let keys = falcon_keys(&arg(args, 2, "seed")?)?;
                let channel = arg(args, 3, "channel id")?;
                let drops: u64 = arg(args, 4, "drops")?.parse()?;
                let signature =
                    sign_payment_channel_claim(&channel, drops, &Signer::new(&keys, stream))?;
                let public_key = hex::encode_upper(keys.public_key());
                Ok(json!({
                    "verify": verify_payment_channel_claim(&channel, drops, &signature, &public_key)?,
                    "signature_len": signature.len() / 2,
                    "signature": signature,
                    "public_key": public_key,
                    "address": keys.classic_address(),
                }))
            }
            "falcon-validator-token" => {
                // xrpld reads [validator_token] as base64 of {"manifest": base64,
                // "validation_secret_key": hex}; with [validator_key_type] falcon the secret
                // is 1281 bytes and must give the manifest's signing key
                // (ValidatorKeys.cpp:140-175, Manifest.cpp:398-440 at 8b755aec22).
                let master = typed_keys(
                    &arg(args, 2, "master seed")?,
                    &arg(args, 3, "master key type")?,
                )?;
                let signing = falcon_keys(&arg(args, 4, "signing seed")?)?;
                let sequence: u32 = arg(args, 5, "sequence")?.parse()?;
                let bytes = manifest::sign_manifest(
                    &Signer::new(&master, stream),
                    &Signer::new(&signing, stream),
                    sequence,
                    None,
                )?;
                let token = json!({
                    "manifest": base64(&bytes),
                    "validation_secret_key": hex::encode_upper(signing.private_key()),
                });
                let master_name = manifest::manifest_key_name(master.verifying_key());
                // The entry indexes under the numbering chosen (no transaction names a
                // network here): 'M' on develop's, '&' on AlphaNet's.
                in_numbering(&json!({}), || {
                    Ok(json!({
                        "validator_token": base64(token.to_string().as_bytes()),
                        "validator_key_type": "falcon",
                        "manifest": hex::encode_upper(&bytes),
                        "manifest_len": bytes.len(),
                        "verify": manifest::verify_manifest(&bytes)?,
                        "sequence": sequence,
                        "master": public_json(&master)?,
                        "signing": public_json(&signing)?,
                        "master_entry_index": keylet::manifest(&master_name).to_string(),
                        "signing_entry_index": keylet::manifest(signing.public_key()).to_string(),
                    }))
                })
            }
            "falcon-manifest" => {
                let master = typed_keys(
                    &arg(args, 2, "master seed")?,
                    &arg(args, 3, "master key type")?,
                )?;
                let signing = falcon_keys(&arg(args, 4, "signing seed")?)?;
                let sequence: u32 = arg(args, 5, "sequence")?.parse()?;
                let domain = args.get(6).map(|_| arg(args, 6, "domain")).transpose()?;
                let bytes = manifest::sign_manifest(
                    &Signer::new(&master, stream),
                    &Signer::new(&signing, stream),
                    sequence,
                    domain.as_deref(),
                )?;
                in_numbering(&json!({}), || manifest_json(&bytes))
            }
            "falcon-revoke" => {
                let master = typed_keys(
                    &arg(args, 2, "master seed")?,
                    &arg(args, 3, "master key type")?,
                )?;
                let bytes = manifest::revoke_master_key(&Signer::new(&master, stream))?;
                in_numbering(&json!({}), || manifest_json(&bytes))
            }
            "falcon-verify" => {
                let blob = hex::decode(arg(args, 2, "blob hex")?.trim())?;
                let tx = decode_any(&blob)?;
                in_numbering(&tx, || {
                    let key_len = hex_len(&tx, "SigningPubKey");
                    let check = verify_transaction_with_keys(&tx, &PqKeys::default())?;
                    Ok(json!({
                        "tx_json": tx,
                        "verify": verify_transaction(&tx)?,
                        "check": super::check_name(&check),
                        "signing_pub_key_len": key_len,
                        "is_falcon_key": tx
                            .get("SigningPubKey")
                            .and_then(Value::as_str)
                            .and_then(|k| hex::decode(k).ok())
                            .is_some_and(|k| falcon::is_public_key(&k)),
                        "signature_len": hex_len(&tx, "TxnSignature"),
                        "reencodes_to_same_blob": encode_transaction_json(&tx)? == blob,
                        "hash": transaction_id(&blob).to_string(),
                    }))
                })
            }
            "falcon-forge" => {
                let blob = hex::decode(arg(args, 2, "blob hex")?.trim())?;
                let kind = arg(args, 3, "forgery")?;
                let tx = decode_any(&blob)?;
                in_numbering(&tx.clone(), || forged(tx, &kind))
            }
            other => Err(format!(
                "unknown command {other}: falcon-keygen | falcon-derive | falcon-sign | \
                 falcon-msign | falcon-multisign | falcon-batch | falcon-claim | \
                 falcon-validator-token | falcon-manifest | falcon-revoke | falcon-verify | \
                 falcon-forge"
            )
            .into()),
        }?;
        Ok(match stream {
            Some(stream) => merged(out, &stream.report()),
            None => out,
        })
    }
}

/// The `mldsa65-*` (the `mldsa65` feature), `slhdsa-*` (the `slhdsa`
/// feature) and `shrincs-*` (the `shrincs` feature) commands: the drill
/// commands of `falcon-*` for an ML-DSA-65, an SLH-DSA-SHA2-128s or a SHRINCS
/// key, with the same answers.
#[cfg(any(feature = "mldsa65", feature = "slhdsa", feature = "shrincs"))]
mod scheme_mode {
    use super::drill::{decode_any, in_numbering, own_key, signed};
    use super::{arg, hex_len, merged, sha256_hex, typed_keys, Result};
    use serde_json::{json, Value};
    use std::cell::RefCell;
    use xrpl_core::address::{encode_key_token, KeyToken};
    use xrpl_core::codec::encode_transaction_json;
    use xrpl_core::crypto::pq_key::{AccountReference, PqKeys};
    use xrpl_core::crypto::{
        sha512_half, sign_for_multisigning, sign_payment_channel_claim, sign_transaction,
        verify_payment_channel_claim, verify_transaction, verify_transaction_with_keys, KeyType,
        Keypair, Seed, SigningKey,
    };
    use xrpl_core::hashes::{keylet, transaction_id};
    use xrpl_core::transaction::batch;
    use xrpl_core::CoreError;

    /// The key type a command prefix names.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Scheme {
        /// `mldsa65-*`: ML-DSA-65, an account key only.
        #[cfg(feature = "mldsa65")]
        MlDsa65,
        /// `slhdsa-*`: SLH-DSA-SHA2-128s.
        #[cfg(feature = "slhdsa")]
        Sphincs,
        /// `shrincs-*`: SHRINCS: stateless, or stateful with `--leaves`.
        #[cfg(feature = "shrincs")]
        Shrincs,
    }

    /// One draw of the random stream as the array a scheme's signing takes.
    #[cfg(any(feature = "mldsa65", feature = "slhdsa"))]
    fn draw<const N: usize>(random: &[u8]) -> std::result::Result<[u8; N], CoreError> {
        random.try_into().map_err(|_| {
            CoreError::SigningFailed(format!("a draw is {N} bytes, got {}", random.len()))
        })
    }

    impl Scheme {
        /// The scheme of a command (`mldsa65-sign`, `slhdsa-forge`, …).
        fn of(cmd: &str) -> Result<Self> {
            if cmd.starts_with("mldsa65-") {
                #[cfg(feature = "mldsa65")]
                return Ok(Scheme::MlDsa65);
                #[cfg(not(feature = "mldsa65"))]
                return Err(
                    format!("{cmd}: the ML-DSA-65 commands need --features mldsa65").into(),
                );
            }
            if cmd.starts_with("slhdsa-") {
                #[cfg(feature = "slhdsa")]
                return Ok(Scheme::Sphincs);
                #[cfg(not(feature = "slhdsa"))]
                return Err(format!("{cmd}: the SLH-DSA commands need --features slhdsa").into());
            }
            if cmd.starts_with("shrincs-") {
                #[cfg(feature = "shrincs")]
                return Ok(Scheme::Shrincs);
                #[cfg(not(feature = "shrincs"))]
                return Err(format!("{cmd}: the SHRINCS commands need --features shrincs").into());
            }
            Err(format!("{cmd}: not an mldsa65-*, slhdsa-* or shrincs-* command").into())
        }

        /// The command prefix, without its dash.
        fn prefix(self) -> &'static str {
            match self {
                #[cfg(feature = "mldsa65")]
                Scheme::MlDsa65 => "mldsa65",
                #[cfg(feature = "slhdsa")]
                Scheme::Sphincs => "slhdsa",
                #[cfg(feature = "shrincs")]
                Scheme::Shrincs => "shrincs",
            }
        }

        fn key_type(self) -> KeyType {
            match self {
                #[cfg(feature = "mldsa65")]
                Scheme::MlDsa65 => KeyType::MlDsa65,
                #[cfg(feature = "slhdsa")]
                Scheme::Sphincs => KeyType::Sphincs,
                #[cfg(feature = "shrincs")]
                Scheme::Shrincs => KeyType::Shrincs,
            }
        }

        /// The bytes one signature draws, and what they are; none for
        /// SHRINCS, which signs deterministically.
        fn draw(self) -> (usize, &'static str) {
            match self {
                #[cfg(feature = "mldsa65")]
                Scheme::MlDsa65 => (32, "ML-DSA-65's rnd"),
                #[cfg(feature = "slhdsa")]
                Scheme::Sphincs => (16, "SLH-DSA's addrnd"),
                #[cfg(feature = "shrincs")]
                Scheme::Shrincs => (0, "none: SHRINCS signs deterministically"),
            }
        }

        /// A signature over `data` with `random` (one draw) in place of the
        /// operating system's bytes: the SDK's own signing code.
        fn sign_with(
            self,
            private_key: &[u8],
            data: &[u8],
            random: &[u8],
        ) -> std::result::Result<Vec<u8>, CoreError> {
            #[cfg(not(any(feature = "mldsa65", feature = "slhdsa")))]
            let _ = random;
            match self {
                #[cfg(feature = "mldsa65")]
                Scheme::MlDsa65 => xrpl_core::crypto::mldsa65::test_vectors::sign_with_rnd(
                    private_key,
                    data,
                    &draw::<32>(random)?,
                ),
                #[cfg(feature = "slhdsa")]
                Scheme::Sphincs => xrpl_core::crypto::slhdsa::test_vectors::sign_with_addrnd(
                    private_key,
                    data,
                    &draw::<16>(random)?,
                ),
                // Never reached: a SHRINCS command takes no stream.
                #[cfg(feature = "shrincs")]
                Scheme::Shrincs => xrpl_core::crypto::shrincs::sign(private_key, data),
            }
        }

        fn is_key(self, key: &[u8]) -> bool {
            match self {
                #[cfg(feature = "mldsa65")]
                Scheme::MlDsa65 => xrpl_core::crypto::mldsa65::is_public_key(key),
                #[cfg(feature = "slhdsa")]
                Scheme::Sphincs => xrpl_core::crypto::slhdsa::is_public_key(key),
                #[cfg(feature = "shrincs")]
                Scheme::Shrincs => xrpl_core::crypto::shrincs::is_public_key(key),
            }
        }

        /// Whether the key may name a node or sit in a manifest (SLH-DSA and
        /// SHRINCS may; an ML-DSA-65 key is an account key only).
        fn node_key(self) -> bool {
            match self {
                #[cfg(feature = "mldsa65")]
                Scheme::MlDsa65 => false,
                #[cfg(feature = "slhdsa")]
                Scheme::Sphincs => true,
                #[cfg(feature = "shrincs")]
                Scheme::Shrincs => true,
            }
        }
    }

    /// An injected random stream (`--random <hex>`): each signature of the
    /// command's key type takes the next draw.
    struct RandomStream {
        bytes: Vec<u8>,
        used: RefCell<usize>,
        draw: usize,
    }

    impl RandomStream {
        fn new(scheme: Scheme, text: &str) -> Result<Self> {
            let (draw, what) = scheme.draw();
            if draw == 0 {
                return Err(
                    format!("{}-* takes no --random: it draws {what}", scheme.prefix()).into(),
                );
            }
            let bytes = hex::decode(text.trim())?;
            if bytes.is_empty() || bytes.len() % draw != 0 {
                return Err(format!(
                    "--random takes whole draws of {draw} bytes ({what}), got {} bytes",
                    bytes.len()
                )
                .into());
            }
            Ok(Self {
                bytes,
                used: RefCell::new(0),
                draw,
            })
        }

        /// The next draw.
        fn take(&self) -> std::result::Result<Vec<u8>, CoreError> {
            let mut used = self.used.borrow_mut();
            let next = self
                .bytes
                .get(*used..*used + self.draw)
                .ok_or_else(|| {
                    CoreError::SigningFailed(format!(
                        "the --random stream ran out after {} signatures",
                        *used / self.draw
                    ))
                })?
                .to_vec();
            *used += self.draw;
            Ok(next)
        }

        fn report(&self) -> Value {
            let used = *self.used.borrow();
            json!({"random_used": used, "random_left": self.bytes.len() - used})
        }
    }

    /// A key pair that signs as it always does, except that a key of the
    /// command's type takes its random bytes from the injected stream when
    /// there is one.
    struct Signer<'a> {
        keys: &'a Keypair,
        scheme: Scheme,
        stream: Option<&'a RandomStream>,
        leaves: Option<&'a Leaves>,
    }

    impl<'a> Signer<'a> {
        fn new(keys: &'a Keypair, scheme: Scheme, ctx: Ctx<'a>) -> Self {
            Self {
                keys,
                scheme,
                stream: ctx.stream,
                leaves: ctx.leaves,
            }
        }
    }

    /// What a command's signatures draw on: the injected random stream
    /// (`--random`), and the SHRINCS leaf file (`--leaves`).
    #[derive(Clone, Copy)]
    struct Ctx<'a> {
        stream: Option<&'a RandomStream>,
        leaves: Option<&'a Leaves>,
    }

    impl SigningKey for Signer<'_> {
        fn public_key(&self) -> &[u8] {
            self.keys.public_key()
        }

        fn verifying_key(&self) -> &[u8] {
            self.keys.verifying_key()
        }

        fn sign_signing_data(&self, data: &[u8]) -> std::result::Result<Vec<u8>, CoreError> {
            if let Some(leaves) = self.leaves {
                if let Some(signature) = leaves.sign(self.keys, data)? {
                    return Ok(signature);
                }
            }
            match self.stream {
                Some(stream) if self.keys.key_type() == self.scheme.key_type() => {
                    let random = zeroize::Zeroizing::new(stream.take()?);
                    self.scheme
                        .sign_with(self.keys.private_key(), data, &random)
                }
                _ => self.keys.sign_signing_data(data),
            }
        }
    }

    /// The command's key type's keys of a family seed.
    fn scheme_keys(scheme: Scheme, seed: &str) -> Result<Keypair> {
        Ok(Keypair::from_seed(&Seed::from_base58_with_type(
            seed,
            scheme.key_type(),
        )?)?)
    }

    /// The public parts of a seed's keys, and SHA-256 digests of the secret
    /// ones, so that a referee compares them without seeing them. An
    /// ML-DSA-65 key has no node token, no secret token and no manifest
    /// entry: those are `null`.
    fn keys_json(scheme: Scheme, seed: &Seed) -> Result<Value> {
        let keys = Keypair::from_seed(seed)?;
        let public_key = keys.public_key();
        let node = scheme.node_key();
        let node_public = node
            .then(|| encode_key_token(KeyToken::NodePublic, public_key))
            .transpose()?;
        let node_private = node
            .then(|| encode_key_token(KeyToken::NodePrivate, keys.private_key()))
            .transpose()?;
        Ok(json!({
            "seed": seed.to_base58().as_str(),
            "seed_hex": hex::encode_upper(seed.as_bytes()),
            "key_type": scheme.key_type().to_string(),
            "address": keys.classic_address(),
            "public_key": hex::encode_upper(public_key),
            "public_key_len": public_key.len(),
            "public_key_hash": hex::encode_upper(sha512_half(public_key)),
            "node_public": node_public.as_ref().map(|t| t.as_str()),
            "account_public": encode_key_token(KeyToken::AccountPublic, public_key)?.as_str(),
            "node_private_sha256": node_private.as_ref().map(|t| sha256_hex(t.as_bytes())),
            "private_key_sha256": sha256_hex(keys.private_key()),
            "private_key_len": keys.private_key().len(),
            "manifest_entry_index": node.then(|| keylet::manifest(public_key).to_string()),
            "structure": structure(scheme, keys.private_key()),
        }))
    }

    /// A SHRINCS secret key's two structure bytes (shape, depth) in hex;
    /// `null` for another key type.
    fn structure(scheme: Scheme, private_key: &[u8]) -> Value {
        match scheme {
            #[cfg(feature = "shrincs")]
            Scheme::Shrincs => private_key
                .get(64..66)
                .map_or(Value::Null, |s| json!(hex::encode_upper(s))),
            #[allow(unreachable_patterns)]
            _ => {
                let _ = private_key;
                Value::Null
            }
        }
    }

    /// The path of a SHRINCS signature (`stateless`, or `stateful` with its
    /// leaf), `null` for another key type or a signature of no SHRINCS length.
    fn signature_path(scheme: Scheme, signature: &[u8]) -> Value {
        match scheme {
            #[cfg(feature = "shrincs")]
            Scheme::Shrincs => path_json(signature),
            #[allow(unreachable_patterns)]
            _ => {
                let _ = signature;
                Value::Null
            }
        }
    }

    /// A SHRINCS signature's path as JSON.
    #[cfg(feature = "shrincs")]
    fn path_json(signature: &[u8]) -> Value {
        use xrpl_core::crypto::shrincs::{signature_path, SignaturePath};
        match signature_path(signature) {
            Some(SignaturePath::Stateless) => json!({"path": "stateless"}),
            Some(SignaturePath::Stateful {
                leaf_height,
                leaf_index,
            }) => json!({"path": "stateful", "leaf_height": leaf_height, "leaf_index": leaf_index}),
            Some(_) | None => Value::Null,
        }
    }

    /// `args` without `--random <hex>` after the command, and the stream.
    fn take_stream(scheme: Scheme, args: &[String]) -> Result<(Vec<String>, Option<RandomStream>)> {
        if args.get(2).map(String::as_str) != Some("--random") {
            return Ok((args.to_vec(), None));
        }
        let stream = RandomStream::new(scheme, &arg(args, 3, "random stream hex")?)?;
        let rest = args
            .iter()
            .take(2)
            .chain(args.iter().skip(4))
            .cloned()
            .collect();
        Ok((rest, Some(stream)))
    }

    /// One `<seed>:<key type>[:<key|ref>]` of `<prefix>-multisign`: the
    /// signer's account ID, its `Signer` object, and the key that resolves
    /// it when it signs by reference.
    fn multisigner(
        tx: &Value,
        spec: &str,
        scheme: Scheme,
        ctx: Ctx<'_>,
    ) -> Result<([u8; 20], Value, Option<Vec<u8>>)> {
        let parts: Vec<&str> = spec.split(':').collect();
        let (seed, key_type, mode) = match parts.as_slice() {
            [seed, key_type] => (*seed, *key_type, "key"),
            [seed, key_type, mode] => (*seed, *key_type, *mode),
            _ => {
                return Err(format!("a signer is <seed>:<key type>[:<key|ref>], got {spec}").into())
            }
        };
        let keys = typed_keys(seed, key_type)?;
        let account = keys.classic_address();
        let entry = match mode {
            "key" => sign_for_multisigning(tx, &account, &Signer::new(&keys, scheme, ctx))?,
            "ref" => sign_for_multisigning(tx, &account, &AccountReference::new(keys.clone())?)?,
            other => return Err(format!("signer mode is key or ref, got {other}").into()),
        };
        Ok((
            xrpl_core::address::decode_account_id(&account)?,
            json!({ "Signer": entry }),
            own_key(&keys, mode == "ref"),
        ))
    }

    /// The blob broken in one of the ways `xrpld` must refuse: its
    /// `TxnSignature` with one bit changed (`flip`, the middle byte) or one
    /// byte short (`truncate`; `xrpld` checks the length before anything
    /// else), or, for an SLH-DSA or SHRINCS key, its `SigningPubKey` with
    /// another first byte than `F5` or `F7` (`key-header`; no key type reads
    /// it).
    fn forged(scheme: Scheme, mut tx: Value, kind: &str) -> Result<Value> {
        let mut signature = hex::decode(
            tx.get("TxnSignature")
                .and_then(Value::as_str)
                .ok_or("no TxnSignature")?,
        )?;
        match kind {
            "flip" => {
                let middle = signature.len() / 2;
                let byte = signature.get_mut(middle).ok_or("an empty signature")?;
                *byte ^= 0x01;
            }
            "truncate" => {
                signature.pop().ok_or("an empty signature")?;
            }
            "key-header" if scheme.node_key() => {
                let mut key = hex::decode(
                    tx.get("SigningPubKey")
                        .and_then(Value::as_str)
                        .ok_or("no SigningPubKey")?,
                )?;
                let first = key.first_mut().ok_or("an empty SigningPubKey")?;
                *first ^= 0x01;
                if let Some(obj) = tx.as_object_mut() {
                    obj.insert("SigningPubKey".into(), json!(hex::encode_upper(&key)));
                }
            }
            "key-header" => {
                return Err(
                    "key-header is for SLH-DSA and SHRINCS keys: an ML-DSA-65 key has no header \
                     byte"
                        .into(),
                )
            }
            other => {
                return Err(format!("forgery is flip, truncate or key-header, got {other}").into())
            }
        }
        if let Some(obj) = tx.as_object_mut() {
            obj.insert("TxnSignature".into(), json!(hex::encode_upper(&signature)));
        }
        let blob = encode_transaction_json(&tx)?;
        Ok(json!({
            "kind": kind,
            "tx_json": tx,
            "tx_blob": hex::encode_upper(&blob),
            "hash": transaction_id(&blob).to_string(),
            "signature_len": signature.len(),
            "signing_pub_key_len": hex_len(&tx, "SigningPubKey"),
            "sdk_verify": match verify_transaction(&tx) {
                Ok(valid) => json!(valid),
                Err(e) => json!(format!("refused: {e}")),
            },
        }))
    }

    /// The `mldsa65-*` and `slhdsa-*` commands.
    pub(super) fn run(cmd: &str, args: &[String]) -> Result<Value> {
        let scheme = Scheme::of(cmd)?;
        let (args, leaves) = take_leaves(scheme, args)?;
        let (args, stream) = take_stream(scheme, &args)?;
        let args = args.as_slice();
        let stream = stream.as_ref();
        let ctx = Ctx {
            stream,
            leaves: leaves.as_ref(),
        };
        let verb = cmd.split_once('-').map_or("", |(_, verb)| verb);
        let out = match verb {
            "keygen" => keys_json(scheme, &Seed::generate_with_type(scheme.key_type())),
            "derive" => keys_json(
                scheme,
                &Seed::from_base58_with_type(&arg(args, 2, "seed")?, scheme.key_type())?,
            ),
            "sign" => {
                let keys = scheme_keys(scheme, &arg(args, 2, "seed")?)?;
                let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
                in_numbering(&tx, || {
                    signed(
                        &sign_transaction(&tx, &Signer::new(&keys, scheme, ctx))?,
                        &[],
                    )
                })
            }
            "msign" => {
                let keys = scheme_keys(scheme, &arg(args, 2, "seed")?)?;
                let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
                in_numbering(&tx, || {
                    let entry = sign_for_multisigning(
                        &tx,
                        &keys.classic_address(),
                        &Signer::new(&keys, scheme, ctx),
                    )?;
                    Ok(json!({ "Signer": entry }))
                })
            }
            "multisign" => {
                // Every signer signs with an empty SigningPubKey; the Signers go in
                // ascending account-ID order, as xrpld requires.
                let tx = merged(
                    serde_json::from_str(&arg(args, 2, "tx json")?)?,
                    &json!({"SigningPubKey": ""}),
                );
                in_numbering(&tx, || {
                    let mut entries = args
                        .get(3..)
                        .unwrap_or_default()
                        .iter()
                        .map(|spec| multisigner(&tx, spec, scheme, ctx))
                        .collect::<Result<Vec<_>>>()?;
                    entries.sort_by_key(|(id, _, _)| *id);
                    let own: Vec<Vec<u8>> = entries
                        .iter()
                        .filter_map(|(_, _, key)| key.clone())
                        .collect();
                    let signers: Vec<Value> = entries.into_iter().map(|(_, e, _)| e).collect();
                    signed(&merged(tx.clone(), &json!({ "Signers": signers })), &own)
                })
            }
            "batch" => {
                let outer = typed_keys(&arg(args, 2, "seed")?, &arg(args, 3, "key type")?)?;
                let mut tx: Value = serde_json::from_str(&arg(args, 4, "batch json")?)?;
                let specs = (5..args.len())
                    .map(|i| arg(args, i, "signer"))
                    .collect::<Result<Vec<_>>>()?;
                in_numbering(&tx.clone(), || {
                    let mut signers = Vec::new();
                    let mut own: Vec<Vec<u8>> = own_key(&outer, false).into_iter().collect();
                    for spec in &specs {
                        let parts: Vec<&str> = spec.split(':').collect();
                        let [seed, key_type, account] = parts.as_slice() else {
                            return Err(format!(
                                "a signer is <seed>:<key type>:<account>, got {spec}"
                            )
                            .into());
                        };
                        let keys = typed_keys(seed, key_type)?;
                        signers.push(batch::sign_batch_as(
                            &tx,
                            account,
                            &Signer::new(&keys, scheme, ctx),
                        )?);
                        own.extend(own_key(&keys, false));
                    }
                    if !signers.is_empty() {
                        batch::add_batch_signers(&mut tx, signers)?;
                    }
                    let outer_signed = sign_transaction(&tx, &Signer::new(&outer, scheme, ctx))?;
                    let inner: Vec<Value> = batch::inner_transactions(&outer_signed)?
                        .into_iter()
                        .map(|t| -> Result<Value> {
                            let b = encode_transaction_json(t)?;
                            Ok(json!({
                                "hash": transaction_id(&b).to_string(),
                                "tx_blob": hex::encode_upper(&b),
                            }))
                        })
                        .collect::<Result<_>>()?;
                    let ids: Vec<String> = batch::inner_transaction_ids(&outer_signed)?
                        .iter()
                        .map(ToString::to_string)
                        .collect();
                    let batch_signers_verify = match batch::verify_batch_signers(&outer_signed) {
                        Ok(valid) => json!(valid),
                        Err(e) => json!(format!("error: {e}")),
                    };
                    let checks = json!({
                        "batch_signers_verify": batch_signers_verify,
                        "inner_transactions": inner,
                        "inner_transaction_ids": ids,
                    });
                    Ok(merged(signed(&outer_signed, &own)?, &checks))
                })
            }
            "claim" => {
                let keys = scheme_keys(scheme, &arg(args, 2, "seed")?)?;
                let channel = arg(args, 3, "channel id")?;
                let drops: u64 = arg(args, 4, "drops")?.parse()?;
                let signature =
                    sign_payment_channel_claim(&channel, drops, &Signer::new(&keys, scheme, ctx))?;
                let public_key = hex::encode_upper(keys.public_key());
                Ok(json!({
                    "verify": verify_payment_channel_claim(&channel, drops, &signature, &public_key)?,
                    "signature_len": signature.len() / 2,
                    "signature": signature,
                    "public_key": public_key,
                    "address": keys.classic_address(),
                }))
            }
            "verify" => {
                let blob = hex::decode(arg(args, 2, "blob hex")?.trim())?;
                let tx = decode_any(&blob)?;
                in_numbering(&tx, || {
                    let check = verify_transaction_with_keys(&tx, &PqKeys::default())?;
                    let is_key = tx
                        .get("SigningPubKey")
                        .and_then(Value::as_str)
                        .and_then(|k| hex::decode(k).ok())
                        .is_some_and(|k| scheme.is_key(&k));
                    Ok(json!({
                        "tx_json": tx,
                        "verify": verify_transaction(&tx)?,
                        "check": super::check_name(&check),
                        "signing_pub_key_len": hex_len(&tx, "SigningPubKey"),
                        (format!("is_{}_key", scheme.prefix())): is_key,
                        "signature_len": hex_len(&tx, "TxnSignature"),
                        "signature_path": signature_path(
                            scheme,
                            &tx.get("TxnSignature")
                                .and_then(Value::as_str)
                                .and_then(|s| hex::decode(s).ok())
                                .unwrap_or_default(),
                        ),
                        "reencodes_to_same_blob": encode_transaction_json(&tx)? == blob,
                        "hash": transaction_id(&blob).to_string(),
                    }))
                })
            }
            "forge" => {
                let blob = hex::decode(arg(args, 2, "blob hex")?.trim())?;
                let kind = arg(args, 3, "forgery")?;
                let tx = decode_any(&blob)?;
                in_numbering(&tx.clone(), || forged(scheme, tx, &kind))
            }
            #[cfg(feature = "shrincs-leaf-file")]
            "leaves-init" if scheme == Scheme::Shrincs => leaves::init(args),
            #[cfg(feature = "shrincs-leaf-file")]
            "leaves-show" if scheme == Scheme::Shrincs => leaves::show(args),
            #[cfg(feature = "shrincs")]
            "scan" if scheme == Scheme::Shrincs => super::shrincs_scan::run(args),
            #[cfg(feature = "shrincs")]
            "vl" if scheme == Scheme::Shrincs => {
                let given = args.get(2).ok_or("missing argument: vl.json path")?;
                let bytes = if given.trim_start().starts_with('{') {
                    given.as_bytes().to_vec()
                } else {
                    std::fs::read(given.trim_start_matches('@'))?
                };
                super::shrincs_vl::run(&bytes)
            }
            _ => {
                let p = scheme.prefix();
                let vl = if p == "shrincs" {
                    " | shrincs-vl | shrincs-scan | shrincs-leaves-init | shrincs-leaves-show"
                } else {
                    ""
                };
                Err(format!(
                    "unknown command {cmd}: {p}-keygen | {p}-derive | {p}-sign | {p}-msign | \
                     {p}-multisign | {p}-batch | {p}-claim | {p}-verify | {p}-forge{vl}"
                )
                .into())
            }
        }?;
        let out = match stream {
            Some(stream) => merged(out, &stream.report()),
            None => out,
        };
        Ok(match &leaves {
            Some(leaves) => merged(out, &json!({ "leaves": leaves.report()? })),
            None => out,
        })
    }

    /// `args` without `--leaves <file>` and `--crash-after-reserve`, and the
    /// leaf file they open (SHRINCS only, the `shrincs-leaf-file` feature).
    fn take_leaves(scheme: Scheme, args: &[String]) -> Result<(Vec<String>, Option<Leaves>)> {
        let (mut rest, mut path, mut crash) = (Vec::new(), None, false);
        let mut it = args.iter().cloned();
        while let Some(a) = it.next() {
            match a.as_str() {
                "--leaves" => path = Some(it.next().ok_or("--leaves takes a leaf file")?),
                "--crash-after-reserve" => crash = true,
                _ => rest.push(a),
            }
        }
        if path.is_none() && !crash {
            return Ok((rest, None));
        }
        #[cfg(feature = "shrincs-leaf-file")]
        {
            if scheme != Scheme::Shrincs {
                return Err("--leaves is for the shrincs-* commands".into());
            }
            let path = path.ok_or("--crash-after-reserve needs --leaves <file>")?;
            Ok((rest, Some(Leaves::open(&path, crash)?)))
        }
        #[cfg(not(feature = "shrincs-leaf-file"))]
        {
            let _ = scheme;
            Err("--leaves needs --features shrincs-leaf-file".into())
        }
    }

    /// No leaf file without the `shrincs-leaf-file` feature.
    #[cfg(not(feature = "shrincs-leaf-file"))]
    enum Leaves {}

    #[cfg(not(feature = "shrincs-leaf-file"))]
    impl Leaves {
        fn sign(&self, _: &Keypair, _: &[u8]) -> std::result::Result<Option<Vec<u8>>, CoreError> {
            match *self {}
        }

        fn report(&self) -> Result<Value> {
            match *self {}
        }
    }

    #[cfg(feature = "shrincs-leaf-file")]
    use leaves::Leaves;

    /// `--leaves <file>`: the SHRINCS key whose count the file holds signs
    /// statefully (`StatefulSigner` over the `LeafFile`), every other key as
    /// before; `shrincs-leaves-init` and `shrincs-leaves-show`.
    #[cfg(feature = "shrincs-leaf-file")]
    mod leaves {
        use super::super::{arg, Result};
        use super::{path_json, scheme_keys, Scheme};
        use serde_json::{json, Value};
        use std::cell::{Cell, RefCell};
        use xrpl_core::address::encode_account_id;
        use xrpl_core::crypto::shrincs::{stateful_counter, LeafCounter, LeafFile, StatefulSigner};
        use xrpl_core::crypto::signing::public_key_to_account_id;
        use xrpl_core::crypto::{Keypair, SigningKey};
        use xrpl_core::CoreError;

        pub(super) struct Leaves {
            path: String,
            file: LeafFile,
            crash_after_reserve: bool,
            budget: Cell<Option<u64>>,
            used: RefCell<Vec<Value>>,
        }

        /// The leaf file, except that with `--crash-after-reserve` the
        /// process ends (exit status 9, no output) as soon as a counter value
        /// is on disk, before anything is signed: the crash a drill makes.
        impl LeafCounter for Leaves {
            fn public_key(&self) -> &[u8] {
                LeafCounter::public_key(&self.file)
            }

            fn reserve(&self, budget: u64) -> std::result::Result<Option<u64>, CoreError> {
                let reserved = self.file.reserve(budget)?;
                if let (true, Some(counter)) = (self.crash_after_reserve, reserved) {
                    eprintln!(
                        "--crash-after-reserve: counter {counter} is on disk, nothing signed; \
                         exiting 9"
                    );
                    std::process::exit(9);
                }
                Ok(reserved)
            }

            fn next(&self) -> std::result::Result<u64, CoreError> {
                self.file.next()
            }
        }

        fn address(public_key: &[u8]) -> String {
            encode_account_id(&public_key_to_account_id(public_key))
        }

        impl Leaves {
            /// Open the file (and hold it) for the key it names.
            pub(super) fn open(path: &str, crash_after_reserve: bool) -> Result<Self> {
                let state = LeafFile::inspect(path)?;
                Ok(Self {
                    path: path.to_owned(),
                    file: LeafFile::open(path, &state.public_key)?,
                    crash_after_reserve,
                    budget: Cell::new(None),
                    used: RefCell::new(Vec::new()),
                })
            }

            /// A stateful signature over `data` when `keys` is the file's key;
            /// `None` for any other key.
            pub(super) fn sign(
                &self,
                keys: &Keypair,
                data: &[u8],
            ) -> std::result::Result<Option<Vec<u8>>, CoreError> {
                if keys.public_key() != LeafCounter::public_key(&self.file) {
                    return Ok(None);
                }
                let signer = StatefulSigner::new(keys.clone(), self)?;
                self.budget.set(Some(signer.budget()));
                let signature = signer.sign_signing_data(data)?;
                let structure = keys
                    .private_key()
                    .get(64..66)
                    .and_then(|s| <[u8; 2]>::try_from(s).ok())
                    .unwrap_or_default();
                self.used.borrow_mut().push(json!({
                    "counter": stateful_counter(structure, &signature),
                    "signature_len": signature.len(),
                    "path": path_json(&signature).get("path").cloned(),
                }));
                Ok(Some(signature))
            }

            /// What the command's signatures took from the file.
            pub(super) fn report(&self) -> Result<Value> {
                let used = self.used.borrow();
                if used.is_empty() {
                    return Err(format!(
                        "--leaves {}: no signature of this command was made by the key it \
                         counts for ({})",
                        self.path,
                        address(LeafCounter::public_key(&self.file))
                    )
                    .into());
                }
                let next = self.file.next()?;
                let budget = self.budget.get().unwrap_or(0);
                Ok(json!({
                    "file": self.path,
                    "public_key": hex::encode_upper(LeafCounter::public_key(&self.file)),
                    "address": address(LeafCounter::public_key(&self.file)),
                    "used": *used,
                    "next": next,
                    "budget": budget,
                    "remaining": budget.saturating_sub(next),
                }))
            }
        }

        /// `shrincs-leaves-init <seed> <file> [<next>]`: start the count of a
        /// seed's account key (0, or `next` for a key whose earlier counters
        /// the ledger shows used; see `shrincs-scan`).
        pub(super) fn init(args: &[String]) -> Result<Value> {
            let keys = scheme_keys(Scheme::Shrincs, &arg(args, 2, "seed")?)?;
            let path = arg(args, 3, "leaf file")?;
            let next: u64 = match args.get(4) {
                Some(n) => n.parse()?,
                None => 0,
            };
            let file = LeafFile::create_at(&path, keys.public_key(), next)?;
            let budget = StatefulSigner::new(keys.clone(), &file)?.budget();
            Ok(json!({
                "file": path,
                "public_key": hex::encode_upper(keys.public_key()),
                "address": keys.classic_address(),
                "next": next,
                "budget": budget,
                "remaining": budget.saturating_sub(next),
            }))
        }

        /// `shrincs-leaves-show <file>`: what the file says, and whether a
        /// signer holds it now.
        pub(super) fn show(args: &[String]) -> Result<Value> {
            let path = arg(args, 2, "leaf file")?;
            let state = LeafFile::inspect(&path)?;
            let held = match LeafFile::open(&path, &state.public_key) {
                Ok(file) => {
                    drop(file);
                    false
                }
                Err(e) if e.to_string().contains("another signer holds it") => true,
                Err(e) => return Err(e.into()),
            };
            Ok(json!({
                "file": path,
                "public_key": hex::encode_upper(&state.public_key),
                "address": address(&state.public_key),
                "next": state.next,
                "remaining_if_account_key": 32u64.saturating_sub(state.next),
                "held_by_a_signer": held,
            }))
        }
    }
}

/// `shrincs-scan <public key hex> <transactions> [<structure hex>]`: every
/// signature a SHRINCS key made in a set of ledger transactions (an
/// account's history, as `account_tx` returns it), with the counter each
/// stateful one used. `<transactions>` is JSON text, `@<path>` or a path:
/// one `account_tx` answer, a list of them (its pages), or a list of
/// transactions, each with `tx_blob` (binary mode), `tx_json` (API v2) or
/// `tx` (API v1). It finds the key's signature as the account's
/// (`TxnSignature`), as a multi-signer (`Signers`), as a `Batch` signer
/// (`BatchSigners`, and their `Signers`) and on a payment channel claim
/// (`Signature`, with `PublicKey`). `duplicates` lists a counter seen in
/// two transactions: a leaf used twice, which must never be. `next_safe` is
/// one past the highest counter: where a new count may start.
#[cfg(feature = "shrincs")]
mod shrincs_scan {
    use super::drill::decode_any;
    use super::{arg, Result};
    use serde_json::{json, Value};
    use std::collections::{BTreeMap, BTreeSet};
    use xrpl_core::codec::definitions::Definitions;
    use xrpl_core::codec::encode_transaction_json;
    use xrpl_core::crypto::shrincs::{self, stateful_counter, SignaturePath};
    use xrpl_core::hashes::transaction_id;

    /// Every transaction entry in `doc`, however it is wrapped.
    fn entries(doc: &Value, out: &mut Vec<Value>) {
        match doc {
            Value::Array(items) => items.iter().for_each(|i| entries(i, out)),
            Value::Object(map) => {
                if let Some(result) = map.get("result") {
                    entries(result, out);
                } else if let Some(Value::Array(txs)) = map.get("transactions") {
                    out.extend(txs.iter().cloned());
                } else {
                    out.push(doc.clone());
                }
            }
            _ => {}
        }
    }

    /// The transaction of an entry, and its hash. A blob's ID is hashed from
    /// its own bytes (`account_tx` in binary mode gives no hash in API
    /// version 1), never from a decoding encoded again; a blob carrying
    /// AlphaNet's `NetworkID` is read in AlphaNet's numbering unless
    /// `--profile` chose one.
    fn transaction(entry: &Value) -> Result<Option<(Value, String)>> {
        let mut blob_id = None;
        let tx = if let Some(blob) = entry.get("tx_blob").and_then(Value::as_str) {
            let bytes = hex::decode(blob)?;
            blob_id = Some(transaction_id(&bytes).to_string());
            let tx = decode_any(&bytes)?;
            if super::chosen().is_none() && super::is_alphanet(&tx) {
                Definitions::alphanet().decode(&bytes)?
            } else {
                tx
            }
        } else if let Some(tx) = entry.get("tx_json").or_else(|| entry.get("tx")) {
            tx.clone()
        } else if entry.get("TransactionType").is_some() {
            entry.clone()
        } else {
            return Ok(None);
        };
        let hash = match entry
            .get("hash")
            .or_else(|| tx.get("hash"))
            .and_then(Value::as_str)
        {
            Some(h) => h.to_uppercase(),
            None if blob_id.is_some() => blob_id.unwrap_or_default(),
            None => {
                let mut bare = tx.clone();
                if let Some(obj) = bare.as_object_mut() {
                    obj.remove("hash");
                }
                transaction_id(&encode_transaction_json(&bare)?).to_string()
            }
        };
        Ok(Some((tx, hash)))
    }

    fn hex_of(v: &Value, field: &str) -> Option<String> {
        v.get(field).and_then(Value::as_str).map(str::to_uppercase)
    }

    /// The key's signatures in `tx`: (where, signature).
    fn signatures(tx: &Value, key: &str) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        let mut take = |at: String, holder: &Value, key_field: &str, sig_field: &str| {
            if hex_of(holder, key_field).as_deref() == Some(key) {
                if let Some(sig) = hex_of(holder, sig_field).and_then(|s| hex::decode(s).ok()) {
                    out.push((at, sig));
                }
            }
        };
        take("TxnSignature".into(), tx, "SigningPubKey", "TxnSignature");
        let signers = |v: &Value| -> Vec<Value> {
            v.get("Signers")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|s| s.get("Signer").cloned()).collect())
                .unwrap_or_default()
        };
        for (i, s) in signers(tx).iter().enumerate() {
            take(format!("Signers[{i}]"), s, "SigningPubKey", "TxnSignature");
        }
        let batch: Vec<Value> = tx
            .get("BatchSigners")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|s| s.get("BatchSigner").cloned())
                    .collect()
            })
            .unwrap_or_default();
        for (i, b) in batch.iter().enumerate() {
            take(
                format!("BatchSigners[{i}]"),
                b,
                "SigningPubKey",
                "TxnSignature",
            );
            for (j, s) in signers(b).iter().enumerate() {
                take(
                    format!("BatchSigners[{i}].Signers[{j}]"),
                    s,
                    "SigningPubKey",
                    "TxnSignature",
                );
            }
        }
        if tx.get("TransactionType").and_then(Value::as_str) == Some("PaymentChannelClaim") {
            take("Signature".into(), tx, "PublicKey", "Signature");
        }
        out
    }

    pub(super) fn run(args: &[String]) -> Result<Value> {
        let key = arg(args, 2, "public key hex")?.trim().to_uppercase();
        if !shrincs::is_public_key(&hex::decode(&key)?) {
            return Err("not a SHRINCS public key (49 bytes, F7 first)".into());
        }
        let given = args
            .get(3)
            .ok_or("missing argument: transactions (JSON, @path or path)")?;
        let text = if given.trim_start().starts_with(['{', '[']) {
            given.clone()
        } else {
            std::fs::read_to_string(given.trim_start_matches('@'))?
        };
        let structure: [u8; 2] = match args.get(4) {
            Some(s) => <[u8; 2]>::try_from(hex::decode(s)?.as_slice())
                .map_err(|_| "a structure is two bytes in hex, such as 001F")?,
            None => [0x00, 0x1F],
        };
        let mut all = Vec::new();
        entries(&serde_json::from_str(&text)?, &mut all);
        let (mut seen, mut rows) = (BTreeSet::new(), Vec::new());
        let mut by_counter: BTreeMap<u64, Vec<String>> = BTreeMap::new();
        let (mut stateful, mut stateless) = (0u64, 0u64);
        for entry in &all {
            let Some((tx, hash)) = transaction(entry)? else {
                continue;
            };
            if !seen.insert(hash.clone()) {
                continue;
            }
            for (at, signature) in signatures(&tx, &key) {
                let counter = stateful_counter(structure, &signature);
                let path = match shrincs::signature_path(&signature) {
                    Some(SignaturePath::Stateless) => "stateless",
                    Some(SignaturePath::Stateful { .. }) => "stateful",
                    _ => "not a SHRINCS signature",
                };
                match (path, counter) {
                    ("stateless", _) => stateless += 1,
                    (_, Some(c)) => {
                        stateful += 1;
                        by_counter.entry(c).or_default().push(hash.clone());
                    }
                    _ => {}
                }
                rows.push(json!({
                    "hash": hash,
                    "transaction_type": tx.get("TransactionType"),
                    "ledger_index": entry.get("ledger_index").or_else(|| tx.get("ledger_index")),
                    "where": at,
                    "path": path,
                    "counter": counter,
                    "signature_len": signature.len(),
                }));
            }
        }
        let duplicates: Vec<Value> = by_counter
            .iter()
            .filter(|(_, hashes)| hashes.len() > 1)
            .map(|(c, hashes)| json!({"counter": c, "hashes": hashes}))
            .collect();
        let highest = by_counter.keys().next_back().copied();
        Ok(json!({
            "public_key": key,
            "structure": hex::encode_upper(structure),
            "transactions_read": seen.len(),
            "signatures": rows,
            "stateful": stateful,
            "stateless": stateless,
            "counters_used": by_counter.keys().collect::<Vec<_>>(),
            "duplicates": duplicates,
            "highest": highest,
            "next_safe": highest.map_or(0, |h| h + 1),
        }))
    }
}

/// `shrincs-vl`: every signature of a validator list (`vl.json` as a
/// publisher serves it, version 1), each checked as `xrpld` checks it:
/// the publisher's manifest (master and signing key over `MAN\0` and the
/// fields), the blob's signature (the publisher's signing key over the raw
/// blob bytes), and each listed validator's manifest. A SHRINCS signature
/// also reports its path; a key of another type is verified all the same.
#[cfg(feature = "shrincs")]
mod shrincs_vl {
    use super::{sha256_hex, Result};
    use serde_json::{json, Value};
    use xrpl_core::crypto::shrincs::{self, SignaturePath};
    use xrpl_core::crypto::verify_signing_data;
    use xrpl_core::manifest::{decode_manifest, manifest_signing_data, verify_manifest};

    /// Standard base64 with padding (RFC 4648 §4), as a validator list
    /// writes its blob and manifests.
    fn unbase64(text: &str) -> Result<Vec<u8>> {
        const ALPHABET: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = Vec::with_capacity(text.len() / 4 * 3);
        let (mut acc, mut bits) = (0u32, 0u32);
        for c in text.trim().bytes().filter(|&c| c != b'=') {
            let value = ALPHABET
                .iter()
                .position(|&a| a == c)
                .ok_or_else(|| format!("not base64: {:?}", char::from(c)))?;
            acc = ((acc << 6) | u32::try_from(value)?) & 0xFFFF;
            bits += 6;
            if bits >= 8 {
                bits -= 8;
                out.push(u8::try_from((acc >> bits) & 0xFF)?);
            }
        }
        Ok(out)
    }

    fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
        Ok(v.get(key)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("no {key}"))?)
    }

    fn path(signature: &[u8]) -> Value {
        match shrincs::signature_path(signature) {
            Some(SignaturePath::Stateless) => json!("stateless"),
            Some(SignaturePath::Stateful {
                leaf_height,
                leaf_index,
            }) => json!(format!(
                "stateful, leaf {leaf_index} at height {leaf_height}"
            )),
            Some(_) | None => Value::Null,
        }
    }

    /// One signature: who signed what, its length and path, and whether it
    /// verifies.
    fn check(what: &str, key: &[u8], data: &[u8], signature: &[u8]) -> Result<Value> {
        let shrincs = shrincs::is_public_key(key);
        let valid = verify_signing_data(key, data, signature)?;
        Ok(json!({
            "what": what,
            "key": hex::encode_upper(key),
            "key_is_shrincs": shrincs,
            "signature_len": signature.len(),
            "path": (if shrincs { path(signature) } else { Value::Null }),
            "verify": valid,
        }))
    }

    /// The two signatures of a manifest, and whether the whole manifest
    /// verifies.
    fn manifest(who: &str, bytes: &[u8]) -> Result<(Value, Vec<Value>)> {
        let fields = decode_manifest(bytes)?;
        let data = manifest_signing_data(&fields)?;
        let master = hex::decode(text(&fields, "PublicKey")?)?;
        let mut checks = vec![check(
            &format!("{who} manifest, master key"),
            &master,
            &data,
            &hex::decode(text(&fields, "MasterSignature")?)?,
        )?];
        if let (Ok(signing), Ok(signature)) =
            (text(&fields, "SigningPubKey"), text(&fields, "Signature"))
        {
            checks.push(check(
                &format!("{who} manifest, signing key"),
                &hex::decode(signing)?,
                &data,
                &hex::decode(signature)?,
            )?);
        }
        let summary = json!({
            "master_key": hex::encode_upper(&master),
            "signing_key": fields.get("SigningPubKey"),
            "sequence": fields.get("Sequence"),
            "domain": fields.get("Domain"),
            "manifest_len": bytes.len(),
            "within_listed_bound": bytes.len() <= shrincs::MAX_LISTED_MANIFEST_LEN,
            "verify_manifest": verify_manifest(bytes)?,
        });
        Ok((summary, checks))
    }

    pub(super) fn run(bytes: &[u8]) -> Result<Value> {
        let vl: Value = serde_json::from_slice(bytes)?;
        let publisher = unbase64(text(&vl, "manifest")?)?;
        let (publisher_summary, mut checks) = manifest("publisher", &publisher)?;
        let publisher_fields = decode_manifest(&publisher)?;
        let listed_key = hex::decode(text(&vl, "public_key")?)?;
        let master_matches = publisher_fields.get("PublicKey").and_then(Value::as_str)
            == Some(hex::encode_upper(&listed_key).as_str());
        let signing = hex::decode(text(&publisher_fields, "SigningPubKey")?)?;
        let blob = unbase64(text(&vl, "blob")?)?;
        checks.push(check(
            "the list (blob), publisher's signing key",
            &signing,
            &blob,
            &hex::decode(text(&vl, "signature")?)?,
        )?);
        let list: Value = serde_json::from_slice(&blob)?;
        let mut validators = Vec::new();
        for (i, validator) in list
            .get("validators")
            .and_then(Value::as_array)
            .ok_or("the blob lists no validators")?
            .iter()
            .enumerate()
        {
            let key = text(validator, "validation_public_key")?;
            let bytes = unbase64(text(validator, "manifest")?)?;
            let (summary, more) = manifest(&format!("validator {i}"), &bytes)?;
            let names_it = summary.get("master_key").and_then(Value::as_str)
                == Some(key.to_ascii_uppercase().as_str());
            validators.push(json!({
                "validation_public_key": key,
                "manifest_master_is_the_listed_key": names_it,
                "manifest": summary,
            }));
            checks.extend(more);
        }
        let count = |f: &dyn Fn(&Value) -> bool| checks.iter().filter(|c| f(c)).count();
        let valid = count(&|c| c["verify"] == json!(true));
        let shrincs = count(&|c| c["key_is_shrincs"] == json!(true));
        let stateless = count(&|c| c["path"] == json!("stateless"));
        let stateful = count(&|c| {
            c["path"]
                .as_str()
                .is_some_and(|p| p.starts_with("stateful"))
        });
        Ok(json!({
            "vl_sha256": sha256_hex(bytes),
            "vl_len": bytes.len(),
            "version": vl.get("version"),
            "sequence": list.get("sequence"),
            "expiration": list.get("expiration"),
            "publisher_key": hex::encode_upper(&listed_key),
            "publisher_manifest_names_it": master_matches,
            "publisher": publisher_summary,
            "validators": validators,
            "signatures": checks.len(),
            "shrincs_signatures": shrincs,
            "stateless": stateless,
            "stateful": stateful,
            "valid": valid,
            "all_valid": valid == checks.len(),
            "checks": checks,
        }))
    }
}

/// The `lattice-*` drill commands (the `lattice` feature): confidential MPT
/// transactions under XRPLF's `ConfidentialTransferLattice` amendment, with
/// proofs made by the SDK's own prover (`xrpl_lattice::prove`). Each reads
/// the ledger state it is given, builds the statement and the context as
/// `xrpld`'s transactor does, proves, fills the lattice fields and the fee
/// the amendment asks ([`cost::FeeRules`]), checks the result as `xrpld`'s
/// preflight does ([`LatticeTx::validate`]), signs it with the account's
/// key and prints the blob.
///
/// **Secrets.** A lattice secret key is a 32-byte seed
/// (`SecretKey::from_seed`), 64 hex digits read from standard input, or
/// from a file given by `--lattice-secret-file`, which must be readable by
/// its owner only (0600). Nothing secret is printed, nor the amount of a
/// Send; the coins of every proof and encryption come from the operating
/// system and are wiped.
#[cfg(feature = "lattice")]
mod lattice_mode {
    use super::{arg, typed_keys, Result};
    use serde_json::{json, Map, Value};
    use std::io::Read;
    use std::time::Instant;
    use xrpl_core::address::decode_account_id;
    use xrpl_core::codec::encode_transaction_json;
    use xrpl_core::crypto::sign_transaction;
    use xrpl_core::hashes::transaction_id;
    use xrpl_core::lattice::keys::{encrypt, SecretKey};
    use xrpl_core::lattice::params::{DEGREE, KEY_RANK, RANDOMNESS_RANK};
    use xrpl_core::lattice::prove::{self, Rounds};
    use xrpl_core::lattice::wire::{
        self, amount_message, encode_poly, Ciphertext, Encryption, PublicKey,
    };
    use xrpl_core::lattice::{context, verify};
    use xrpl_core::transaction::cost::{transaction_cost_with_rules, FeeRules};
    use xrpl_core::transaction::models::lattice::LatticeTx;
    use zeroize::Zeroizing;

    /// The options of a `lattice-*` command line, and its positional arguments.
    struct Options {
        positional: Vec<String>,
        secret_file: Option<String>,
        new_secret_file: Option<String>,
        context: Option<[u8; 32]>,
        base_fee: u64,
        with_key: bool,
        unproved: bool,
    }

    fn options(args: &[String]) -> Result<Options> {
        let mut o = Options {
            positional: Vec::new(),
            secret_file: None,
            new_secret_file: None,
            context: None,
            base_fee: 10,
            with_key: false,
            unproved: false,
        };
        let mut it = args.iter();
        while let Some(a) = it.next() {
            match a.as_str() {
                "--lattice-secret-file" => {
                    o.secret_file = Some(
                        it.next()
                            .ok_or("--lattice-secret-file needs a path")?
                            .clone(),
                    )
                }
                "--new-secret-file" => {
                    o.new_secret_file =
                        Some(it.next().ok_or("--new-secret-file needs a path")?.clone())
                }
                "--context" => {
                    let h = it.next().ok_or("--context needs 64 hex digits")?;
                    o.context = Some(
                        hex::decode(h)
                            .ok()
                            .and_then(|b| b.try_into().ok())
                            .ok_or("--context is 32 bytes, 64 hex digits")?,
                    );
                }
                "--base-fee" => {
                    o.base_fee = it.next().ok_or("--base-fee needs drops")?.parse()?;
                }
                "--with-key" => o.with_key = true,
                "--unproved" => o.unproved = true,
                _ => o.positional.push(a.clone()),
            }
        }
        Ok(o)
    }

    /// 64 hex digits (whitespace around them ignored) as a 32-byte seed. The
    /// text is never quoted in an error.
    fn seed_of(text: &str) -> Result<Zeroizing<[u8; 32]>> {
        let t = text.trim();
        let mut seed = Zeroizing::new([0u8; 32]);
        if t.len() != 64 || hex::decode_to_slice(t, &mut seed[..]).is_err() {
            return Err("a lattice secret is 64 hex digits (32 bytes)".into());
        }
        Ok(seed)
    }

    /// Refuse a secret file that anyone but its owner may read or write.
    #[cfg(unix)]
    fn private(path: &str) -> Result<()> {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path)?.permissions().mode();
        if mode & 0o077 != 0 {
            return Err(format!(
                "{path}: a lattice secret file must be 0600 (it is {:o})",
                mode & 0o777
            )
            .into());
        }
        Ok(())
    }

    #[cfg(not(unix))]
    fn private(_path: &str) -> Result<()> {
        Ok(())
    }

    /// The lattice secret key: from `--lattice-secret-file`, else from
    /// standard input.
    fn secret(o: &Options) -> Result<SecretKey> {
        // Room for the 64 digits and a line end, so that reading never moves them.
        let mut text = Zeroizing::new(String::with_capacity(256));
        match &o.secret_file {
            Some(path) => {
                private(path)?;
                std::fs::File::open(path)?.read_to_string(&mut text)?;
            }
            None => {
                std::io::stdin().read_to_string(&mut text)?;
            }
        }
        let seed = seed_of(&text)?;
        Ok(SecretKey::from_seed(&seed))
    }

    /// 32 bytes from the operating system, for one proof or encryption.
    fn coins() -> Zeroizing<[u8; 32]> {
        let mut rng = rand::rand_core::UnwrapErr(rand::rngs::SysRng);
        Zeroizing::new(prove::coins(&mut rng))
    }

    /// The ledger entry an argument holds: the node itself, or an answer
    /// that has it under `node` (`ledger_entry`) or `result.node`.
    fn entry(text: &str, what: &str) -> Result<Value> {
        let v: Value = serde_json::from_str(text)?;
        let node = v
            .get("result")
            .and_then(|r| r.get("node"))
            .or_else(|| v.get("node"))
            .cloned()
            .unwrap_or(v);
        if !node.is_object() {
            return Err(format!("{what}: not a ledger entry").into());
        }
        Ok(node)
    }

    fn hex_field(v: &Value, name: &str, what: &str) -> Result<Vec<u8>> {
        let h = v
            .get(name)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("{what} has no {name}"))?;
        Ok(hex::decode(h).map_err(|_| format!("{what}: {name} is not hex"))?)
    }

    fn key_of(v: &Value, name: &str, what: &str) -> Result<PublicKey> {
        Ok(wire::decode_public_key(&hex_field(v, name, what)?)
            .ok_or_else(|| format!("{what}: {name} is not a lattice key"))?)
    }

    fn ciphertext_of(v: &Value, name: &str, what: &str) -> Result<Ciphertext> {
        Ok(wire::decode_ciphertext(&hex_field(v, name, what)?)
            .ok_or_else(|| format!("{what}: {name} is not a lattice ciphertext"))?)
    }

    fn u32_of(v: &Value, name: &str) -> Option<u32> {
        v.get(name).and_then(|x| {
            x.as_u64()
                .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
                .and_then(|n| u32::try_from(n).ok())
        })
    }

    /// `ConfidentialBalanceVersion`, 0 when absent (as xrpld reads it).
    fn version(mptoken: &Value) -> u32 {
        u32_of(mptoken, "ConfidentialBalanceVersion").unwrap_or(0)
    }

    fn account(tx: &Value, name: &str) -> Result<[u8; 20]> {
        let a = tx
            .get(name)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("the transaction has no {name}"))?;
        Ok(decode_account_id(a)?)
    }

    fn issuance(tx: &Value) -> Result<[u8; 24]> {
        let h = tx
            .get("MPTokenIssuanceID")
            .and_then(Value::as_str)
            .ok_or("the transaction has no MPTokenIssuanceID")?;
        Ok(hex::decode(h)
            .ok()
            .and_then(|b| b.try_into().ok())
            .ok_or("MPTokenIssuanceID is 24 bytes")?)
    }

    /// The sequence the context takes (`getSeqProxy`): `Sequence` if not 0,
    /// else `TicketSequence`.
    fn sequence(tx: &Value) -> Result<u32> {
        match (u32_of(tx, "Sequence"), u32_of(tx, "TicketSequence")) {
            (Some(s), _) if s != 0 => Ok(s),
            (_, Some(t)) => Ok(t),
            _ => Err(
                "the context takes the transaction's Sequence or TicketSequence: give one".into(),
            ),
        }
    }

    /// The entry belongs to `owner` and to the transaction's issuance.
    fn same(entry: &Value, owner: &[u8; 20], iss: &[u8; 24], what: &str) -> Result<()> {
        let account = entry
            .get("Account")
            .and_then(Value::as_str)
            .map(decode_account_id)
            .transpose()?;
        let id = entry
            .get("MPTokenIssuanceID")
            .and_then(Value::as_str)
            .map(|h| h.eq_ignore_ascii_case(&hex::encode(iss)));
        if account.as_ref() != Some(owner) || id != Some(true) {
            return Err(format!("{what} is not the MPToken of that account and issuance").into());
        }
        Ok(())
    }

    /// Build each relation's tables before timing the proof: a check that
    /// cannot pass, made only so that the shared tables exist.
    fn tables(relation: &str) -> f64 {
        let t = Instant::now();
        let key = PublicKey {
            b: [[0; DEGREE]; RANDOMNESS_RANK],
        };
        let ct = wire::zero_transfer();
        let ctx = [0u8; 32];
        let _ = match relation {
            "send" => verify::send(
                &[],
                &ctx,
                &key,
                &key,
                &key,
                &ct,
                &Encryption {
                    c: [[0; DEGREE]; KEY_RANK],
                    parts: vec![[0; DEGREE]; 3],
                },
            ),
            "refresh" => verify::refresh(
                &[],
                &ctx,
                &key,
                &key,
                &ct,
                &Encryption {
                    c: [[0; DEGREE]; KEY_RANK],
                    parts: vec![[0; DEGREE]; 2],
                },
            ),
            "convertback" => verify::convert_back(&[], &ctx, &key, &ct, 0),
            "clawback" => verify::clawback(&[], &ctx, &key, &ct, &[0; DEGREE]),
            _ => verify::register(&[], &ctx, &key),
        };
        t.elapsed().as_secs_f64() * 1000.0
    }

    /// What a proof says of itself: its relation, context, size and time.
    struct Made {
        relation: &'static str,
        context: [u8; 32],
        ours: bool,
        proof_len: usize,
        tables_ms: f64,
        prove_ms: f64,
        rounds: Rounds,
    }

    /// Time `f` (the proof), after building `relation`'s tables. A
    /// statement the prover cannot prove is an error that says so.
    fn timed<T>(
        relation: &'static str,
        f: impl FnOnce() -> std::result::Result<T, prove::Error>,
    ) -> Result<(T, f64, f64)> {
        let tables_ms = tables(relation);
        let t = Instant::now();
        let out = f().map_err(|e| format!("the prover refused: {e}"))?;
        Ok((out, tables_ms, t.elapsed().as_secs_f64() * 1000.0))
    }

    /// The context to prove under: the transaction's, or `--context`.
    fn chosen(o: &Options, own: [u8; 32]) -> ([u8; 32], bool) {
        match o.context {
            Some(c) => (c, c == own),
            None => (own, true),
        }
    }

    /// Fill the fee, check as preflight does, sign and answer.
    fn finish(
        o: &Options,
        seed: &str,
        key_type: &str,
        mut tx: Value,
        made: Option<Made>,
        extra: Map<String, Value>,
    ) -> Result<Value> {
        let mut rules = FeeRules::default();
        rules.confidential_transfer_lattice = true;
        let fee = transaction_cost_with_rules(&tx, 0, rules)?.drops(o.base_fee, 0);
        if tx.get("Fee").is_none() {
            set(&mut tx, "Fee", json!(fee.to_string()));
        }
        LatticeTx::from_value(tx.clone())?.validate()?;
        let keys = typed_keys(seed, key_type)?;
        let signed = sign_transaction(&tx, &keys)?;
        let blob = encode_transaction_json(&signed)?;
        let mut lattice = Map::new();
        lattice.insert("fee_drops".into(), json!(fee.to_string()));
        if let Some(m) = made {
            lattice.insert("relation".into(), json!(m.relation));
            lattice.insert("context".into(), json!(hex::encode_upper(m.context)));
            lattice.insert("context_is_the_transactions".into(), json!(m.ours));
            lattice.insert("proof_len".into(), json!(m.proof_len));
            lattice.insert("tables_ms".into(), json!(m.tables_ms));
            lattice.insert("prove_ms".into(), json!(m.prove_ms));
            lattice.insert(
                "rounds".into(),
                json!({"tbox": m.rounds.tbox, "quad": m.rounds.quad}),
            );
        } else {
            lattice.insert("relation".into(), Value::Null);
        }
        lattice.extend(extra);
        Ok(json!({
            "tx_json": signed,
            "tx_blob": hex::encode_upper(&blob),
            "hash": transaction_id(&blob).to_string(),
            "lattice": lattice,
        }))
    }

    /// Put `value` in the transaction's field `name`.
    fn set(tx: &mut Value, name: &str, value: Value) {
        if let Some(obj) = tx.as_object_mut() {
            obj.insert(name.into(), value);
        }
    }

    fn tx_of(p: &[String], i: usize) -> Result<Value> {
        let tx: Value = serde_json::from_str(&arg(p, i, "tx json")?)?;
        if !tx.is_object() {
            return Err("the transaction is a JSON object".into());
        }
        Ok(tx)
    }

    pub(super) fn run(cmd: &str, args: &[String]) -> Result<Value> {
        let o = options(args.get(1..).unwrap_or_default())?;
        let p = &o.positional;
        // p[0] is the command itself.
        match cmd {
            "lattice-keygen" => {
                let key = match &o.new_secret_file {
                    Some(path) => {
                        let seed = coins();
                        let mut text = Zeroizing::new(hex::encode(&seed[..]));
                        text.push('\n');
                        write_private(path, text.as_bytes())?;
                        SecretKey::from_seed(&seed)
                    }
                    None => secret(&o)?,
                };
                let pk = key.public_key().encode();
                Ok(json!({
                    "public_key": hex::encode_upper(&pk),
                    "public_key_len": pk.len(),
                    "public_key_sha256": super::sha256_hex(&pk),
                }))
            }
            "lattice-issuer-key" => {
                let (seed, kt, mut tx) = (arg(p, 1, "seed")?, arg(p, 2, "key type")?, tx_of(p, 3)?);
                let key = secret(&o)?;
                let own = context::issuance_set(
                    &account(&tx, "Account")?,
                    &issuance(&tx)?,
                    sequence(&tx)?,
                );
                let (ctx, ours) = chosen(&o, own);
                let c = coins();
                let (proved, tables_ms, prove_ms) =
                    timed("register", || prove::register(&key, &ctx, &c))?;
                set(
                    &mut tx,
                    "IssuerEncryptionKey",
                    json!(hex::encode_upper(key.public_key().encode())),
                );
                set(&mut tx, "ZKProof", json!(hex::encode_upper(&proved.proof)));
                let made = Made {
                    relation: "register",
                    context: ctx,
                    ours,
                    proof_len: proved.proof.len(),
                    tables_ms,
                    prove_ms,
                    rounds: proved.rounds,
                };
                finish(&o, &seed, &kt, tx, Some(made), Map::new())
            }
            "lattice-convert" => {
                let (seed, kt, mut tx) = (arg(p, 1, "seed")?, arg(p, 2, "key type")?, tx_of(p, 3)?);
                if !o.with_key {
                    return finish(&o, &seed, &kt, tx, None, Map::new());
                }
                let key = secret(&o)?;
                let own =
                    context::convert(&account(&tx, "Account")?, &issuance(&tx)?, sequence(&tx)?);
                let (ctx, ours) = chosen(&o, own);
                let c = coins();
                let (proved, tables_ms, prove_ms) =
                    timed("register", || prove::register(&key, &ctx, &c))?;
                set(
                    &mut tx,
                    "HolderEncryptionKey",
                    json!(hex::encode_upper(key.public_key().encode())),
                );
                set(&mut tx, "ZKProof", json!(hex::encode_upper(&proved.proof)));
                let made = Made {
                    relation: "register",
                    context: ctx,
                    ours,
                    proof_len: proved.proof.len(),
                    tables_ms,
                    prove_ms,
                    rounds: proved.rounds,
                };
                finish(&o, &seed, &kt, tx, Some(made), Map::new())
            }
            "lattice-merge" => {
                let (seed, kt, tx) = (arg(p, 1, "seed")?, arg(p, 2, "key type")?, tx_of(p, 3)?);
                finish(&o, &seed, &kt, tx, None, Map::new())
            }
            "lattice-refresh" => {
                let (seed, kt, mut tx) = (arg(p, 1, "seed")?, arg(p, 2, "key type")?, tx_of(p, 3)?);
                let mine = entry(&arg(p, 4, "the holder's MPToken")?, "the holder's MPToken")?;
                let iss_entry = entry(&arg(p, 5, "the MPTokenIssuance")?, "the MPTokenIssuance")?;
                let (holder, iss) = (account(&tx, "Account")?, issuance(&tx)?);
                same(&mine, &holder, &iss, "the holder's MPToken")?;
                let issuer = key_of(&iss_entry, "IssuerEncryptionKey", "the MPTokenIssuance")?;
                // The balance a refresh proves: spending + inbox.
                let balance = wire::add(
                    &ciphertext_of(&mine, "ConfidentialBalanceSpending", "the holder's MPToken")?,
                    &ciphertext_of(&mine, "ConfidentialBalanceInbox", "the holder's MPToken")?,
                );
                let key = secret(&o)?;
                let own = context::merge_inbox(&holder, &iss, sequence(&tx)?, version(&mine));
                let (ctx, ours) = chosen(&o, own);
                let c = coins();
                let (proved, tables_ms, prove_ms) = timed("refresh", || {
                    prove::refresh(&key, &balance, &issuer, &ctx, &c)
                })?;
                let enc = &proved.encryption;
                let holder_part = wire::part_of(enc, 0).ok_or("a refresh has two parts")?;
                let issuer_part = enc.parts.get(1).ok_or("a refresh has two parts")?;
                set(
                    &mut tx,
                    "HolderEncryptedAmount",
                    json!(hex::encode_upper(holder_part.encode())),
                );
                set(
                    &mut tx,
                    "IssuerEncryptedAmount",
                    json!(hex::encode_upper(encode_poly(issuer_part))),
                );
                set(&mut tx, "ZKProof", json!(hex::encode_upper(&proved.proof)));
                let made = Made {
                    relation: "refresh",
                    context: ctx,
                    ours,
                    proof_len: proved.proof.len(),
                    tables_ms,
                    prove_ms,
                    rounds: proved.rounds,
                };
                finish(&o, &seed, &kt, tx, Some(made), Map::new())
            }
            "lattice-send" => {
                let (seed, kt, mut tx) = (arg(p, 1, "seed")?, arg(p, 2, "key type")?, tx_of(p, 3)?);
                let amount: u32 = arg(p, 4, "amount")?
                    .parse()
                    .map_err(|_| "a Send's amount is 0 to 2^32 - 1")?;
                let mine = entry(&arg(p, 5, "the sender's MPToken")?, "the sender's MPToken")?;
                let theirs = entry(
                    &arg(p, 6, "the destination's MPToken")?,
                    "the destination's MPToken",
                )?;
                let iss_entry = entry(&arg(p, 7, "the MPTokenIssuance")?, "the MPTokenIssuance")?;
                let (sender, iss) = (account(&tx, "Account")?, issuance(&tx)?);
                let destination = account(&tx, "Destination")?;
                same(&mine, &sender, &iss, "the sender's MPToken")?;
                same(&theirs, &destination, &iss, "the destination's MPToken")?;
                let sender_key = key_of(&mine, "HolderEncryptionKey", "the sender's MPToken")?;
                let destination_key =
                    key_of(&theirs, "HolderEncryptionKey", "the destination's MPToken")?;
                let issuer = key_of(&iss_entry, "IssuerEncryptionKey", "the MPTokenIssuance")?;
                if o.unproved {
                    // The encryption alone, for a drill's forgery: the parts of an amount the
                    // prover would refuse. The sender's part encrypts −amount, as a Send's does.
                    let m = Zeroizing::new(amount_message(amount));
                    let c = coins();
                    let enc = encrypt(&[&sender_key, &destination_key, &issuer], &m, &c)
                        .ok_or("the encryption failed")?;
                    let mut own = wire::part_of(&enc, 0).ok_or("a Send has three parts")?;
                    let t = wire::trivial(&m);
                    own = wire::subtract(&wire::subtract(&own, &t), &t);
                    let (d, i) = (
                        enc.parts.get(1).ok_or("a Send has three parts")?,
                        enc.parts.get(2).ok_or("a Send has three parts")?,
                    );
                    return Ok(json!({
                        "SenderEncryptedAmount": hex::encode_upper(own.encode()),
                        "DestinationEncryptedAmount": hex::encode_upper(encode_poly(d)),
                        "IssuerEncryptedAmount": hex::encode_upper(encode_poly(i)),
                        "unproved": true,
                    }));
                }
                let spending =
                    ciphertext_of(&mine, "ConfidentialBalanceSpending", "the sender's MPToken")?;
                let key = secret(&o)?;
                if key.public_key() != sender_key {
                    return Err("the lattice secret is not the sender's key".into());
                }
                let own =
                    context::send(&sender, &iss, sequence(&tx)?, &destination, version(&mine));
                let (ctx, ours) = chosen(&o, own);
                let c = coins();
                let (proved, tables_ms, prove_ms) = timed("send", || {
                    prove::send(&key, &spending, &destination_key, &issuer, amount, &ctx, &c)
                })?;
                let sender_part = proved.sender().ok_or("a Send has three parts")?;
                let enc = &proved.encryption;
                let (d, i) = (
                    enc.parts.get(1).ok_or("a Send has three parts")?,
                    enc.parts.get(2).ok_or("a Send has three parts")?,
                );
                set(
                    &mut tx,
                    "SenderEncryptedAmount",
                    json!(hex::encode_upper(sender_part.encode())),
                );
                set(
                    &mut tx,
                    "DestinationEncryptedAmount",
                    json!(hex::encode_upper(encode_poly(d))),
                );
                set(
                    &mut tx,
                    "IssuerEncryptedAmount",
                    json!(hex::encode_upper(encode_poly(i))),
                );
                set(&mut tx, "ZKProof", json!(hex::encode_upper(&proved.proof)));
                let made = Made {
                    relation: "send",
                    context: ctx,
                    ours,
                    proof_len: proved.proof.len(),
                    tables_ms,
                    prove_ms,
                    rounds: proved.rounds,
                };
                finish(&o, &seed, &kt, tx, Some(made), Map::new())
            }
            "lattice-convert-back" => {
                let (seed, kt, mut tx) = (arg(p, 1, "seed")?, arg(p, 2, "key type")?, tx_of(p, 3)?);
                let mine = entry(&arg(p, 4, "the holder's MPToken")?, "the holder's MPToken")?;
                let (holder, iss) = (account(&tx, "Account")?, issuance(&tx)?);
                same(&mine, &holder, &iss, "the holder's MPToken")?;
                let amount = u32_of(&tx, "MPTAmount").ok_or("MPTAmount is 1 to 2^32 - 1")?;
                let spending =
                    ciphertext_of(&mine, "ConfidentialBalanceSpending", "the holder's MPToken")?;
                let key = secret(&o)?;
                let own = context::convert_back(&holder, &iss, sequence(&tx)?, version(&mine));
                let (ctx, ours) = chosen(&o, own);
                let c = coins();
                let (proved, tables_ms, prove_ms) = timed("convertback", || {
                    prove::convert_back(&key, &spending, amount, &ctx, &c)
                })?;
                set(&mut tx, "ZKProof", json!(hex::encode_upper(&proved.proof)));
                let made = Made {
                    relation: "convertback",
                    context: ctx,
                    ours,
                    proof_len: proved.proof.len(),
                    tables_ms,
                    prove_ms,
                    rounds: proved.rounds,
                };
                finish(&o, &seed, &kt, tx, Some(made), Map::new())
            }
            "lattice-clawback" => {
                let (seed, kt, mut tx) = (arg(p, 1, "seed")?, arg(p, 2, "key type")?, tx_of(p, 3)?);
                let theirs = entry(&arg(p, 4, "the holder's MPToken")?, "the holder's MPToken")?;
                let (issuer, iss) = (account(&tx, "Account")?, issuance(&tx)?);
                let holder = account(&tx, "Holder")?;
                same(&theirs, &holder, &iss, "the holder's MPToken")?;
                let mirror =
                    ciphertext_of(&theirs, "IssuerEncryptedBalance", "the holder's MPToken")?;
                let key = secret(&o)?;
                let own = context::clawback(&issuer, &iss, sequence(&tx)?, &holder);
                let (ctx, ours) = chosen(&o, own);
                let c = coins();
                let (proved, tables_ms, prove_ms) =
                    timed("clawback", || prove::clawback(&key, &mirror, &ctx, &c))?;
                // The amount is the mirror's message's value, public in the transaction.
                let value = wire::message_value(&proved.message)
                    .ok_or("the mirror's message has no value")?;
                if tx.get("MPTAmount").is_none() {
                    set(&mut tx, "MPTAmount", json!(value.to_string()));
                } else if u32_of(&tx, "MPTAmount").map(i64::from) != Some(value) {
                    return Err(format!(
                        "MPTAmount is not the mirror's value ({value}): leave it out"
                    )
                    .into());
                }
                set(
                    &mut tx,
                    "ZKProof",
                    json!(hex::encode_upper(proved.zk_proof())),
                );
                let made = Made {
                    relation: "clawback",
                    context: ctx,
                    ours,
                    proof_len: proved.proof.len(),
                    tables_ms,
                    prove_ms,
                    rounds: proved.rounds,
                };
                let mut extra = Map::new();
                extra.insert("message_value".into(), json!(value));
                finish(&o, &seed, &kt, tx, Some(made), extra)
            }
            other => Err(format!(
                "{other}: the lattice commands are lattice-keygen | lattice-issuer-key | \
                 lattice-convert | lattice-merge | lattice-refresh | lattice-send | \
                 lattice-convert-back | lattice-clawback"
            )
            .into()),
        }
    }

    /// Write a new file readable by its owner only (0600 on Unix); an
    /// existing file is never overwritten.
    fn write_private(path: &str, bytes: &[u8]) -> Result<()> {
        use std::io::Write;
        let mut open = std::fs::OpenOptions::new();
        open.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            open.mode(0o600);
        }
        let mut f = open
            .open(path)
            .map_err(|e| format!("{path}: {e} (a new secret file is never written over one)"))?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    }
}

/// The commands of AlphaNet's `c755b98` key moves and balance move
/// (`rotate-*`, `recover-*`, `migrate-*`): every seed and secret on
/// standard input, never on the command line; nothing secret printed.
mod catchup_mode {
    use super::{arg, signed_json, typed_keys, Result};
    use serde_json::{json, Value};
    use xrpl_core::crypto::{sign_transaction, KeyType, Keypair, Seed};
    use xrpl_core::transaction::cost::transaction_cost;
    use xrpl_core::transaction::models::Tx;
    use xrpl_core::transaction::{migrate, recover};
    use zeroize::Zeroizing;

    /// The commands this module runs, and whether each reads standard input.
    pub(super) const COMMANDS: [(&str, bool); 9] = [
        ("rotate-sign", true),
        ("recover-binding", false),
        ("recover-input", true),
        ("recover-sign", true),
        ("recover-verify", false),
        ("migrate-binding", false),
        ("migrate-witness", true),
        ("migrate-sign", true),
        ("migrate-verify", false),
    ];

    /// The positional arguments and the `--name value` options of a line.
    struct Line {
        positional: Vec<String>,
        options: std::collections::HashMap<String, String>,
    }

    fn line(args: &[String]) -> Result<Line> {
        let mut l = Line {
            positional: Vec::new(),
            options: std::collections::HashMap::new(),
        };
        let mut it = args.iter().skip(1);
        while let Some(a) = it.next() {
            match a.strip_prefix("--") {
                Some(name) => {
                    let value = it.next().ok_or_else(|| format!("--{name} needs a value"))?;
                    l.options.insert(name.to_owned(), value.clone());
                }
                None => l.positional.push(a.clone()),
            }
        }
        Ok(l)
    }

    impl Line {
        fn pos(&self, i: usize, what: &str) -> Result<String> {
            arg(&self.positional, i, what)
        }
        fn opt(&self, name: &str) -> Option<&str> {
            self.options.get(name).map(String::as_str)
        }
        fn number(&self, name: &str) -> Result<Option<u64>> {
            self.opt(name)
                .map(|v| {
                    v.parse::<u64>()
                        .map_err(|_| format!("--{name} is a number").into())
                })
                .transpose()
        }
        /// The bytes of the file `--name` names.
        fn file(&self, name: &str) -> Result<Vec<u8>> {
            let path = self
                .opt(name)
                .ok_or_else(|| format!("--{name} <path> is needed"))?;
            Ok(std::fs::read(path).map_err(|e| format!("{path}: {e}"))?)
        }
    }

    fn tx_of(text: &str) -> Result<Value> {
        let tx: Value = serde_json::from_str(text)?;
        if !tx.is_object() {
            return Err("the transaction is a JSON object".into());
        }
        Ok(tx)
    }

    fn set(tx: &mut Value, name: &str, value: Value) {
        if let Some(obj) = tx.as_object_mut() {
            obj.insert(name.into(), value);
        }
    }

    /// The family seed on standard input (one line); never quoted back.
    fn seed_line(input: &str) -> Result<Zeroizing<String>> {
        let s = Zeroizing::new(input.trim().to_owned());
        if s.is_empty() || s.contains(char::is_whitespace) {
            return Err("standard input holds one family seed".into());
        }
        Ok(s)
    }

    /// The network ID the binding takes: `--server-network-id`, else the
    /// transaction's `NetworkID`, else the network the numbering is bound to
    /// (`--network-id`), else 0 (a server at or below 1024 that the
    /// transaction does not name: give it).
    fn network_id(l: &Line, tx: &Value) -> Result<u32> {
        if let Some(n) = l.number("server-network-id")? {
            return Ok(u32::try_from(n)?);
        }
        Ok(tx
            .get("NetworkID")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .or_else(|| xrpl_core::codec::definitions::Definitions::active().network_id())
            .unwrap_or(0))
    }

    /// A new file only its owner may read (0600); never over an existing one.
    fn write_private(path: &str, bytes: &[u8]) -> Result<()> {
        use std::io::Write;
        let mut open = std::fs::OpenOptions::new();
        open.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            open.mode(0o600);
        }
        let mut f = open
            .open(path)
            .map_err(|e| format!("{path}: {e} (a secret file is never written over one)"))?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    }

    /// Check the model, sign with `keys`, check the model again (now with
    /// its `SigningPubKey`), and answer as `sign-as` does.
    fn sign_checked(tx: &Value, keys: &Keypair) -> Result<Value> {
        Tx::from_value(tx.clone())?.validate()?;
        let signed = sign_transaction(tx, keys)?;
        Tx::from_value(signed.clone())?.validate()?;
        signed_json(&signed, &[keys.public_key().to_vec()])
    }

    /// The receipt check, when the SDK has it: `null` without `zk-receipts`.
    #[cfg(feature = "zk-receipts")]
    fn recover_check(proof: &[u8], binding: &[u8; 32]) -> Value {
        match recover::verify(proof, binding) {
            Ok(account) => json!({"verified": true,
                "account": xrpl_core::address::encode_account_id(&account)}),
            Err(refusal) => json!({"verified": false, "refusal": format!("{refusal:?}"),
                "claimed_account": recover::read_account(proof).ok()
                    .map(|a| xrpl_core::address::encode_account_id(&a))}),
        }
    }

    #[cfg(not(feature = "zk-receipts"))]
    fn recover_check(_proof: &[u8], _binding: &[u8; 32]) -> Value {
        Value::Null
    }

    #[cfg(feature = "zk-receipts")]
    fn migrate_check(receipt: &[u8], binding: &[u8; 32]) -> Value {
        json!({"verified": migrate::verify_receipt(receipt, binding)})
    }

    #[cfg(not(feature = "zk-receipts"))]
    fn migrate_check(_receipt: &[u8], _binding: &[u8; 32]) -> Value {
        Value::Null
    }

    fn hex32(text: &str, what: &str) -> Result<[u8; 32]> {
        Ok(hex::decode(text.trim())
            .ok()
            .and_then(|b| b.try_into().ok())
            .ok_or_else(|| format!("{what} is 32 bytes, 64 hex digits"))?)
    }

    pub(super) fn run(cmd: &str, args: &[String], input: &str) -> Result<Value> {
        let l = line(args)?;
        match cmd {
            "rotate-sign" => {
                // rotate-sign <key type> '<tx json>'; stdin: the channel source's seed.
                let (kt, tx) = (l.pos(0, "key type")?, tx_of(&l.pos(1, "tx json")?)?);
                let seed = seed_line(input)?;
                let mut tx = tx;
                set(&mut tx, "TransactionType", json!("PaymentChannelRotate"));
                sign_checked(&tx, &typed_keys(&seed, &kt)?)
            }
            "recover-binding" => {
                // recover-binding '<tx json>' [--server-network-id N]
                let tx = tx_of(&l.pos(0, "tx json")?)?;
                let binding = recover::binding_for(&tx, network_id(&l, &tx)?)?;
                Ok(json!({"binding": hex::encode_upper(binding),
                          "network_id": network_id(&l, &tx)?}))
            }
            "recover-input" => {
                // recover-input <secp256k1|ed25519|ed25519-secret> '<tx json>' --out <path>
                //   [--server-network-id N]; stdin: the old key's family seed (or 64 hex digits of an
                //   Ed25519 secret). Writes the program's input (form, witness, binding), 0600.
                let (kt, tx) = (l.pos(0, "key type")?, tx_of(&l.pos(1, "tx json")?)?);
                let out = l.opt("out").ok_or("--out <path> is needed")?;
                let binding = recover::binding_for(&tx, network_id(&l, &tx)?)?;
                let secret = seed_line(input)?;
                let (form, witness, keys): (_, Zeroizing<Vec<u8>>, Keypair) = match kt.as_str() {
                    "secp256k1" | "ed25519" => {
                        let key_type = if kt == "ed25519" {
                            KeyType::Ed25519
                        } else {
                            KeyType::Secp256k1
                        };
                        let seed = Seed::from_base58_with_type(&secret, key_type)?;
                        let form = if kt == "ed25519" {
                            recover::WitnessForm::Ed25519Seed
                        } else {
                            recover::WitnessForm::Secp256k1Seed
                        };
                        (
                            form,
                            Zeroizing::new(seed.as_bytes().to_vec()),
                            Keypair::from_seed(&seed)?,
                        )
                    }
                    "ed25519-secret" => {
                        let bytes = Zeroizing::new(hex32(&secret, "an Ed25519 secret")?.to_vec());
                        let keys = Keypair::from_private_key(KeyType::Ed25519, &bytes)?;
                        (recover::WitnessForm::Ed25519Secret, bytes, keys)
                    }
                    other => {
                        return Err(format!(
                            "{other}: a seed proof is of a secp256k1 or ed25519 seed, or an \
                             ed25519-secret"
                        )
                        .into())
                    }
                };
                let bytes = recover::guest_input(form, &witness, &binding)?;
                write_private(out, &bytes)?;
                Ok(
                    json!({"binding": hex::encode_upper(binding), "form": form.byte(),
                          "input_len": bytes.len(), "proven_account": keys.classic_address(),
                          "out": out}),
                )
            }
            "recover-sign" => {
                // recover-sign <key type> '<tx json>' --proof <path> [--server-network-id N]
                //   [--owner-reserve drops]; stdin: Account's seed.
                let (kt, mut tx) = (l.pos(0, "key type")?, tx_of(&l.pos(1, "tx json")?)?);
                let proof = l.file("proof")?;
                set(&mut tx, "TransactionType", json!("QuantumRecover"));
                set(&mut tx, "ZKProof", json!(hex::encode_upper(&proof)));
                if tx.get("Fee").is_none() {
                    let reserve = l
                        .number("owner-reserve")?
                        .ok_or("no Fee: --owner-reserve <drops> prices it (one owner reserve)")?;
                    let fee = transaction_cost(&tx, 0)?.drops(0, reserve);
                    set(&mut tx, "Fee", json!(fee.to_string()));
                }
                let binding = recover::binding_for(&tx, network_id(&l, &tx)?)?;
                let seed = seed_line(input)?;
                let mut answer = sign_checked(&tx, &typed_keys(&seed, &kt)?)?;
                set(&mut answer, "binding", json!(hex::encode_upper(binding)));
                set(&mut answer, "proof_len", json!(proof.len()));
                set(&mut answer, "proof_check", recover_check(&proof, &binding));
                Ok(answer)
            }
            "recover-verify" => {
                // recover-verify <binding hex> --proof <path>
                let binding = hex32(&l.pos(0, "binding")?, "the binding")?;
                Ok(json!({"proof_check": recover_check(&l.file("proof")?, &binding)}))
            }
            "migrate-binding" => {
                // migrate-binding '<tx json>' '<MPToken>' '<MPTokenIssuance>'
                let tx = tx_of(&l.pos(0, "tx json")?)?;
                let mptoken = entry(&l.pos(1, "the holder's MPToken")?)?;
                let issuance = entry(&l.pos(2, "the MPTokenIssuance")?)?;
                Ok(
                    json!({"binding": hex::encode_upper(migrate::binding_for(&tx, &issuance, &mptoken)?)}),
                )
            }
            "migrate-witness" => migrate_witness(&l, input),
            "migrate-sign" => {
                // migrate-sign <key type> '<tx json>' --receipt <path> --register-proof <hex|@file>
                //   [--base-fee drops] [--mptoken '<MPToken>' --issuance '<MPTokenIssuance>'];
                //   stdin: Account's seed.
                let (kt, mut tx) = (l.pos(0, "key type")?, tx_of(&l.pos(1, "tx json")?)?);
                let receipt = l.file("receipt")?;
                let register = l
                    .opt("register-proof")
                    .ok_or("--register-proof <hex|@file>")?;
                let register = match register.strip_prefix('@') {
                    Some(path) => std::fs::read_to_string(path)?,
                    None => register.to_owned(),
                };
                let register =
                    hex::decode(register.trim()).map_err(|_| "the register proof is hex")?;
                let mut proof = receipt.clone();
                proof.extend_from_slice(&register);
                set(&mut tx, "TransactionType", json!("ConfidentialMPTMigrate"));
                set(&mut tx, "ZKProof", json!(hex::encode_upper(&proof)));
                if tx.get("Fee").is_none() {
                    let base = l.number("base-fee")?.unwrap_or(10);
                    let fee = transaction_cost(&tx, 0)?.drops(base, 0);
                    set(&mut tx, "Fee", json!(fee.to_string()));
                }
                #[cfg(feature = "lattice")]
                xrpl_core::transaction::models::lattice::LatticeTx::from_value(tx.clone())?
                    .validate()?;
                let check = match (l.opt("mptoken"), l.opt("issuance")) {
                    (Some(m), Some(i)) => {
                        let binding = migrate::binding_for(&tx, &entry(i)?, &entry(m)?)?;
                        json!({"binding": hex::encode_upper(binding),
                               "receipt": migrate_check(&receipt, &binding)})
                    }
                    _ => Value::Null,
                };
                let seed = seed_line(input)?;
                let keys = typed_keys(&seed, &kt)?;
                let signed = sign_transaction(&tx, &keys)?;
                let mut answer = signed_json(&signed, &[keys.public_key().to_vec()])?;
                set(&mut answer, "receipt_len", json!(receipt.len()));
                set(&mut answer, "register_proof_len", json!(register.len()));
                set(
                    &mut answer,
                    "fee_drops",
                    signed.get("Fee").cloned().unwrap_or(Value::Null),
                );
                set(&mut answer, "check", check);
                Ok(answer)
            }
            "migrate-verify" => {
                // migrate-verify <binding hex> --receipt <path>
                let binding = hex32(&l.pos(0, "binding")?, "the binding")?;
                Ok(json!({"receipt_check": migrate_check(&l.file("receipt")?, &binding)}))
            }
            other => Err(format!("{other}: not a c755b98 command").into()),
        }
    }

    #[cfg(feature = "lattice")]
    fn migrate_witness(l: &Line, input: &str) -> Result<Value> {
        witness::run(l, input)
    }

    #[cfg(not(feature = "lattice"))]
    fn migrate_witness(_l: &Line, _input: &str) -> Result<Value> {
        Err("migrate-witness: build with --features lattice".into())
    }

    /// A ledger entry: the node itself, or an answer with it under `node`
    /// or `result.node`.
    fn entry(text: &str) -> Result<Value> {
        let v: Value = serde_json::from_str(text)?;
        let node = v
            .get("result")
            .and_then(|r| r.get("node"))
            .or_else(|| v.get("node"))
            .cloned()
            .unwrap_or(v);
        if !node.is_object() {
            return Err("not a ledger entry".into());
        }
        Ok(node)
    }

    /// `migrate-witness '<tx json>' '<MPToken>' '<MPTokenIssuance>' --out <path>`:
    /// the new key, the encryption of the whole EC balance to it and to the
    /// issuer, the register proof of the key, and the program's input
    /// (public part then secret part) in a new 0600 file. Standard input:
    /// `{"lattice_secret": "<64 hex>", "ec_secret": "<64 hex>", "spending":
    /// <amount>, "inbox": <amount>}`. The amounts and the EC key are checked
    /// against the MPToken before anything is written.
    #[cfg(feature = "lattice")]
    mod witness {
        use super::{entry, hex32, set, tx_of, write_private, Line, Result};
        use serde_json::{json, Value};
        use sha2::{Digest, Sha512};
        use xrpl_core::address::decode_account_id;
        use xrpl_core::lattice::keys::{encrypt_with, Randomness, SecretKey};
        use xrpl_core::lattice::params::{DEGREE, KEY_RANK, MAX_ADDS, MAX_AMOUNT, RANDOMNESS_RANK};
        use xrpl_core::lattice::{prove, wire};
        use xrpl_core::transaction::migrate;
        use zeroize::Zeroizing;

        /// Ternary coefficients from 32 fresh bytes of the operating system:
        /// SHA-512 in counter mode, a byte below 252 gives byte mod 3, less 1.
        fn ternary(n: usize) -> Zeroizing<Vec<i64>> {
            let seed = Zeroizing::new(prove::coins(&mut rand::rand_core::UnwrapErr(
                rand::rngs::SysRng,
            )));
            let mut out = Zeroizing::new(Vec::with_capacity(n));
            let mut counter = 0u64;
            while out.len() < n {
                let block = Zeroizing::new(<[u8; 64]>::from(
                    Sha512::new()
                        .chain_update(&seed[..])
                        .chain_update(counter.to_be_bytes())
                        .finalize(),
                ));
                counter += 1;
                for b in block.iter().filter(|b| **b < 252) {
                    if out.len() < n {
                        out.push(i64::from(*b % 3) - 1);
                    }
                }
            }
            out
        }

        /// The compressed point x·G, or c2 == m·G + x·c1 (the stored
        /// ciphertext holds m under x), as the program checks them.
        fn ec_key(x: &[u8; 32]) -> Result<Vec<u8>> {
            Ok(xrpl_core::crypto::secp256k1::public_key(x)?)
        }

        fn holds(ciphertext: &[u8], x: &[u8; 32], amount: u64) -> Result<bool> {
            use k256::elliptic_curve::sec1::ToSec1Point;
            use k256::{ProjectivePoint, PublicKey, Scalar, SecretKey as EcSecret};
            let (c1, c2) = ciphertext.split_at(33);
            let c1 = PublicKey::from_sec1_bytes(c1).map_err(|_| "c1 is not a point")?;
            let x = EcSecret::from_slice(x).map_err(|_| "the EC secret is not a scalar")?;
            let mut expected = c1.to_projective() * *x.to_nonzero_scalar();
            if amount != 0 {
                expected += ProjectivePoint::GENERATOR * Scalar::from(amount);
            }
            Ok(PublicKey::from_affine(expected.to_affine())
                .map(|p| p.to_sec1_point(true).as_bytes() == c2)
                .unwrap_or(false))
        }

        fn amount(v: &Value, name: &str) -> Result<u64> {
            Ok(v.get(name)
                .and_then(Value::as_u64)
                .ok_or_else(|| format!("standard input has no amount {name}"))?)
        }

        pub(super) fn run(l: &Line, input: &str) -> Result<Value> {
            let mut tx = tx_of(&l.pos(0, "tx json")?)?;
            let mptoken = entry(&l.pos(1, "the holder's MPToken")?)?;
            let issuance = entry(&l.pos(2, "the MPTokenIssuance")?)?;
            let out = l.opt("out").ok_or("--out <path> is needed")?;
            let secrets: Zeroizing<String> = Zeroizing::new(input.to_owned());
            let secrets: Value = serde_json::from_str(&secrets)
                .map_err(|_| "standard input is one JSON object of the secrets")?;
            let lattice = Zeroizing::new(hex32(
                secrets
                    .get("lattice_secret")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
                "lattice_secret",
            )?);
            let x = Zeroizing::new(hex32(
                secrets
                    .get("ec_secret")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
                "ec_secret",
            )?);
            let (m_s, m_i) = (amount(&secrets, "spending")?, amount(&secrets, "inbox")?);
            drop(secrets);

            let field = |v: &Value, name: &str, what: &str| -> Result<Vec<u8>> {
                Ok(hex::decode(
                    v.get(name)
                        .and_then(Value::as_str)
                        .ok_or_else(|| format!("{what} has no {name}"))?,
                )
                .map_err(|_| format!("{what}: {name} is not hex"))?)
            };
            let stored_key = field(&mptoken, "HolderEncryptionKey", "the MPToken")?;
            let spending = field(&mptoken, "ConfidentialBalanceSpending", "the MPToken")?;
            let inbox = field(&mptoken, "ConfidentialBalanceInbox", "the MPToken")?;
            let issuer_key_bytes = field(&issuance, "IssuerEncryptionKey", "the MPTokenIssuance")?;
            if stored_key.len() != 33 || spending.len() != 66 || inbox.len() != 66 {
                return Err(
                    "the MPToken holds no EC balance (a 33-byte key, 66-byte ciphertexts)".into(),
                );
            }
            // What the program checks, checked first: no input is written that it would refuse.
            if ec_key(&x)? != stored_key {
                return Err("the EC secret's key is not the MPToken's HolderEncryptionKey".into());
            }
            if !holds(&spending, &x, m_s)? || !holds(&inbox, &x, m_i)? {
                return Err("the amounts are not what the stored ciphertexts hold".into());
            }
            let m = m_s
                .checked_add(m_i)
                .filter(|m| *m <= MAX_AMOUNT)
                .ok_or("spending + inbox is above 2^32 - 1, the largest lattice amount")?;
            let issuer_key = wire::decode_public_key(&issuer_key_bytes)
                .ok_or("the issuance's IssuerEncryptionKey is not a lattice key")?;

            let holder = SecretKey::from_seed(&lattice);
            let new_key = holder.public_key();
            // The balance message: t on every coefficient, plus the amount's bits.
            let mut message = wire::amount_message(u32::try_from(m)?);
            for c in &mut message {
                *c += u64::from(MAX_ADDS);
            }
            let (r, eu, y) = (
                ternary(RANDOMNESS_RANK * DEGREE),
                ternary(KEY_RANK * DEGREE),
                ternary(2 * DEGREE),
            );
            let randomness = Randomness::new(r.to_vec(), eu.to_vec(), y.to_vec())
                .ok_or("the randomness is of its size")?;
            let encryption = encrypt_with(&[&new_key, &issuer_key], &message, &randomness)
                .ok_or("two keys, two parts")?
                .encode();
            let (holder_amount, issuer_amount) = encryption.split_at(wire_holder_len());
            let new_key_bytes = new_key.encode();
            set(&mut tx, "TransactionType", json!("ConfidentialMPTMigrate"));
            set(
                &mut tx,
                "HolderEncryptionKey",
                json!(hex::encode_upper(&new_key_bytes)),
            );
            set(
                &mut tx,
                "HolderEncryptedAmount",
                json!(hex::encode_upper(holder_amount)),
            );
            set(
                &mut tx,
                "IssuerEncryptedAmount",
                json!(hex::encode_upper(issuer_amount)),
            );

            let account = decode_account_id(
                tx.get("Account")
                    .and_then(Value::as_str)
                    .ok_or("the transaction has no Account")?,
            )?;
            let issuance_id: [u8; 24] = hex::decode(
                tx.get("MPTokenIssuanceID")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
            )
            .ok()
            .and_then(|b| b.try_into().ok())
            .ok_or("MPTokenIssuanceID is 24 bytes")?;
            let sequence = tx
                .get("Sequence")
                .and_then(Value::as_u64)
                .filter(|s| *s != 0)
                .or_else(|| tx.get("TicketSequence").and_then(Value::as_u64))
                .and_then(|s| u32::try_from(s).ok())
                .ok_or("the context takes Sequence or TicketSequence: give one")?;
            let version = mptoken
                .get("ConfidentialBalanceVersion")
                .and_then(Value::as_u64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(0);
            let context = migrate::context(&account, &issuance_id, sequence, version);
            let fields = migrate::MigrateFields {
                stored_key: &stored_key,
                spending: &spending,
                inbox: &inbox,
                new_key: &new_key_bytes,
                issuer_key: &issuer_key_bytes,
                holder_amount,
                issuer_amount,
            };
            let public = migrate::public_input(&context, &fields)?;
            let binding = migrate::binding(&context, &fields)?;
            if binding != migrate::binding_for(&tx, &issuance, &mptoken)? {
                return Err("the binding of the input is not the transaction's".into());
            }
            let register_context = migrate::register_context(&account, &issuance_id, sequence);
            let coins = prove::coins(&mut rand::rand_core::UnwrapErr(rand::rngs::SysRng));
            let register = prove::register(&holder, &register_context, &coins)
                .map_err(|e| format!("the prover refused: {e}"))?;

            // The secret part: x, m_s, m_i, then r, e_u, y as one signed byte each.
            let mut secret = Zeroizing::new(Vec::with_capacity(migrate::SECRET_INPUT_BYTES));
            secret.extend_from_slice(&x[..]);
            secret.extend_from_slice(&m_s.to_le_bytes());
            secret.extend_from_slice(&m_i.to_le_bytes());
            for c in r.iter().chain(eu.iter()).chain(y.iter()) {
                secret.push(u8::from_le_bytes(i8::try_from(*c)?.to_le_bytes()));
            }
            if public.len() != migrate::PUBLIC_INPUT_BYTES
                || secret.len() != migrate::SECRET_INPUT_BYTES
            {
                return Err("the input is not of the program's sizes".into());
            }
            let mut whole = Zeroizing::new(public.clone());
            whole.extend_from_slice(&secret);
            write_private(out, &whole)?;
            Ok(json!({
                "tx_json": tx,
                "register_proof": hex::encode_upper(&register.proof),
                "register_context": hex::encode_upper(register_context),
                "binding": hex::encode_upper(binding),
                "context": hex::encode_upper(context),
                "public_input_len": public.len(),
                "public_input_sha256": super::super::sha256_hex(&public),
                "secret_input_len": secret.len(),
                "input_len": whole.len(),
                "out": out,
            }))
        }

        /// The bytes of `HolderEncryptedAmount`: c and the holder's part.
        fn wire_holder_len() -> usize {
            xrpl_core::lattice::params::encryption_bytes(1)
        }
    }
}

/// Where a command's transaction JSON is, for the commands that encode one.
fn tx_json_arg(cmd: &str) -> Option<usize> {
    match cmd {
        "sign" | "msign" => Some(3),
        "sign-as" | "sign-raw" => Some(4),
        "multisign" | "encode" => Some(2),
        "cosign" => Some(3),
        _ => None,
    }
}

/// Where `cosign` puts a signature: a transaction's `SponsorSignature`, a loan's
/// `CounterpartySignature`, or the `BatchSigner` of an account that signs through its list.
enum Place<'a> {
    Sponsor,
    Counterparty,
    Batch(&'a str),
}

/// The types besides `LoanSet` that take a `CounterpartySignature` on AlphaNet (its build
/// `c755b98`). Mainnet has none of them, so the library signs a `LoanSet`'s only.
const COUNTERSIGNED: [&str; 8] = [
    "DelegateSet",
    "FirewallDelete",
    "FirewallLimitSet",
    "FirewallSet",
    "LoanTransfer",
    "SetRegularKey",
    "SignerListSet",
    "WithdrawPreauth",
];

fn countersigned(tx: &Value) -> bool {
    let kind = tx.get("TransactionType").and_then(Value::as_str);
    kind.is_some_and(|k| COUNTERSIGNED.contains(&k))
}

/// `tx` with a `CounterpartySignature` made as the library makes a `LoanSet`'s, whatever its type:
/// by one signer, or by all of them as a list. Each is an account and the key that signs for it.
fn countersign(
    tx: &Value,
    signers: &[(String, Box<dyn SigningKey>)],
    multi: bool,
) -> Result<Value> {
    for field in ["SigningPubKey", "Fee", "Sequence"] {
        if tx.get(field).is_none_or(Value::is_null) {
            return Err(
                format!("cosign: set {field} first, the second signature covers it").into(),
            );
        }
    }
    let rules = SigningRules::Current;
    // encode_for_signing writes "STX\0" and then the fields.
    let fields = encode_for_signing(tx)?.split_off(4);
    let signed = |key: &dyn SigningKey, prefix: [u8; 4], tail: &[u8]| -> Result<Value> {
        let data = [&prefix[..], &fields, tail].concat();
        Ok(json!({
            "SigningPubKey": hex::encode_upper(key.public_key()),
            "TxnSignature": hex::encode_upper(key.sign_signing_data(&data)?),
        }))
    };
    let object = if multi {
        let mut list = Vec::new();
        for (account, key) in signers {
            let id = xrpl_core::address::decode_account_id(account)?;
            let one = signed(&**key, rules.multi_signing_prefix(), &id)?;
            list.push((id, merged(one, &json!({ "Account": account }))));
        }
        list.sort_by_key(|(id, _)| *id);
        let list: Vec<Value> = list
            .into_iter()
            .map(|(_, s)| json!({ "Signer": s }))
            .collect();
        json!({ "Signers": list })
    } else {
        let [(_, key)] = signers else {
            return Err("cosign: one signer, or --multi and its signers".into());
        };
        signed(&**key, rules.single_signing_prefix(), &[])?
    };
    Ok(merged(
        tx.clone(),
        &json!({ "CounterpartySignature": object }),
    ))
}

/// `cosign <place> '<tx json>' [--multi] <seed>:<key type>:<key|ref> ...`: the second signature
/// object of a transaction, made with any key type.
fn cosign(args: &[String]) -> Result<Value> {
    let place = arg(args, 2, "sponsor, counterparty or batch:<account>")?;
    let place = match (place.as_str(), place.split_once(':')) {
        ("sponsor", _) => Place::Sponsor,
        ("counterparty", _) => Place::Counterparty,
        (_, Some(("batch", account))) => Place::Batch(account),
        (other, _) => {
            return Err(
                format!("cosign: sponsor, counterparty or batch:<account>, got {other}").into(),
            )
        }
    };
    let mut tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
    let rest = args.get(4..).unwrap_or_default();
    let (multi, specs) = match rest.split_first() {
        Some((first, more)) if first == "--multi" => (true, more),
        _ => (false, rest),
    };
    if specs.is_empty() || (!multi && specs.len() != 1) {
        return Err("cosign: one signer, or --multi and its signers".into());
    }
    let rules = SigningRules::Current;
    let alphanets = matches!(place, Place::Counterparty) && countersigned(&tx);
    let mut second = Vec::new();
    let mut signers = Vec::new();
    for spec in specs {
        let parts: Vec<&str> = spec.split(':').collect();
        let [seed, key_type, mode] = parts.as_slice() else {
            // Never the text given: it holds a seed.
            return Err("cosign: a signer is <seed>:<key type>:<key|ref>".into());
        };
        let keys = typed_keys(seed, key_type)?;
        let account = keys.classic_address();
        let key: Box<dyn SigningKey> = match *mode {
            "key" => Box::new(keys),
            "ref" => Box::new(AccountReference::new(keys)?),
            other => return Err(format!("signer mode is key or ref, got {other}").into()),
        };
        if alphanets {
            second.push((account, key));
            continue;
        }
        match (&place, multi) {
            (Place::Sponsor, true) => {
                signers.push(sponsor::sign_for_sponsor(&tx, &account, &*key, rules)?);
            }
            (Place::Counterparty, true) => {
                signers.push(loan::sign_for_counterparty(&tx, &account, &*key, rules)?);
            }
            (Place::Batch(who), true) => {
                signers.push(batch::sign_batch_for(&tx, who, &account, &*key)?);
            }
            (Place::Sponsor, false) => tx = sponsor::sign_as_sponsor(&tx, &*key, rules)?,
            (Place::Counterparty, false) => tx = loan::sign_as_counterparty(&tx, &*key, rules)?,
            (Place::Batch(who), false) => {
                let one = batch::sign_batch_as(&tx, who, &*key)?;
                batch::add_batch_signers(&mut tx, vec![one])?;
            }
        }
    }
    if alphanets {
        return Ok(json!({ "tx_json": countersign(&tx, &second, multi)? }));
    }
    match (&place, multi) {
        (_, false) => {}
        (Place::Sponsor, true) => sponsor::add_sponsor_signers(&mut tx, signers)?,
        (Place::Counterparty, true) => loan::add_counterparty_signers(&mut tx, signers)?,
        (Place::Batch(who), true) => {
            // A signer list's signatures go in account-ID order.
            let mut signers = signers
                .into_iter()
                .map(|s| Ok((xrpl_core::address::decode_account_id(&s.account)?, s)))
                .collect::<Result<Vec<_>>>()?;
            signers.sort_by_key(|(id, _)| *id);
            let signers = signers.into_iter().map(|(_, s)| s).collect();
            batch::add_batch_signers(
                &mut tx,
                vec![batch::multisigned_batch_signer(who, signers)?],
            )?;
        }
    }
    Ok(json!({ "tx_json": tx }))
}

/// Whether `tx` carries AlphaNet's `NetworkID` (24100), whose numbering is
/// AlphaNet's own.
fn is_alphanet(tx: &Value) -> bool {
    let id = tx.get("NetworkID").and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
    });
    id == Some(u64::from(ALPHANET_NETWORK_ID))
}

/// One command line: the numbering options taken out, then the command.
fn run(args: &[String]) -> Result<Value> {
    let (args, chosen) = numbering_options(args)?;
    CHOSEN.with(|c| *c.borrow_mut() = chosen);
    let out = run_command(&args);
    CHOSEN.with(|c| *c.borrow_mut() = None);
    out
}

fn run_command(args: &[String]) -> Result<Value> {
    let cmd = arg(args, 1, "command")?;
    let chosen = chosen();
    if cmd.starts_with("uov-") {
        return match &chosen {
            Some(defs) => defs.scope(|| run_uov(&cmd, args)),
            None => Definitions::alphanet().scope(|| run_uov(&cmd, args)),
        };
    }
    if cmd.starts_with("falcon-") {
        #[cfg(feature = "falcon")]
        return falcon_mode::run(&cmd, args);
        #[cfg(not(feature = "falcon"))]
        return Err(format!("{cmd}: the Falcon commands need --features falcon").into());
    }
    if cmd.starts_with("mldsa65-") || cmd.starts_with("slhdsa-") || cmd.starts_with("shrincs-") {
        #[cfg(any(feature = "mldsa65", feature = "slhdsa", feature = "shrincs"))]
        return scheme_mode::run(&cmd, args);
        #[cfg(not(any(feature = "mldsa65", feature = "slhdsa", feature = "shrincs")))]
        return Err(format!(
            "{cmd}: the ML-DSA-65, SLH-DSA and SHRINCS commands need --features mldsa65, slhdsa \
             or shrincs"
        )
        .into());
    }
    if cmd.starts_with("lattice-") {
        // ConfidentialTransferLattice is AlphaNet's: the numbering the options chose, else
        // AlphaNet's own.
        #[cfg(feature = "lattice")]
        return match &chosen {
            Some(defs) => defs.scope(|| lattice_mode::run(&cmd, args)),
            None => Definitions::alphanet().scope(|| lattice_mode::run(&cmd, args)),
        };
        #[cfg(not(feature = "lattice"))]
        return Err(format!("{cmd}: the lattice commands need --features lattice").into());
    }
    if cmd.starts_with("passkey-") {
        // PasskeySignature is AlphaNet's: the numbering the options chose, else AlphaNet's own.
        #[cfg(feature = "passkey")]
        return match &chosen {
            Some(defs) => defs.scope(|| passkey_mode::run(&cmd, args)),
            None => Definitions::alphanet().scope(|| passkey_mode::run(&cmd, args)),
        };
        #[cfg(not(feature = "passkey"))]
        return Err(format!("{cmd}: the passkey commands need --features passkey").into());
    }
    if let Some((_, reads_stdin)) = catchup_mode::COMMANDS.iter().find(|(c, _)| *c == cmd) {
        // AlphaNet's c755b98: the numbering the options chose, else AlphaNet's own. Seeds and
        // secrets come on standard input only.
        let mut input = zeroize::Zeroizing::new(String::new());
        if *reads_stdin {
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)?;
        }
        let rest = args.get(1..).unwrap_or_default();
        return match &chosen {
            Some(defs) => defs.scope(|| catchup_mode::run(&cmd, rest, &input)),
            None => Definitions::alphanet().scope(|| catchup_mode::run(&cmd, rest, &input)),
        };
    }
    if cmd == "bulk-sign" {
        // The seeds and transactions come on standard input; the signed blobs go out as lines.
        let mut input = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)?;
        let stdout = std::io::stdout();
        let mut out = stdout.lock();
        return match &chosen {
            Some(defs) => defs.scope(|| bulk_sign(args, &input, &mut out)),
            None => bulk_sign(args, &input, &mut out),
        };
    }
    // AlphaNet's numbering chosen by the options: every other command runs under it.
    if let Some(defs) = &chosen {
        return defs.scope(|| run_develop(&cmd, args));
    }
    // The drill commands and `sign`/`msign` encode a transaction with AlphaNet's
    // NetworkID under AlphaNet's numbering (develop's refuses it:
    // `CoreError::WrongDefinitions`); `verify` decodes such a blob the same way.
    if let Some(i) = tx_json_arg(&cmd) {
        let tx: Value = serde_json::from_str(&arg(args, i, "tx json")?)?;
        if is_alphanet(&tx) {
            return Definitions::alphanet().scope(|| run_develop(&cmd, args));
        }
    }
    if cmd == "verify" {
        return run_develop(&cmd, args).or_else(|e| {
            Definitions::alphanet()
                .scope(|| run_develop(&cmd, args))
                .map_err(|_| e)
        });
    }
    run_develop(&cmd, args)
}

/// The commands other than `uov-*` and `falcon-*`, under the numbering in scope
/// (develop's unless `run` chose AlphaNet's).
fn run_develop(cmd: &str, args: &[String]) -> Result<Value> {
    match cmd {
        "keys-as" => public_json(&typed_keys(
            &arg(args, 2, "seed")?,
            &arg(args, 3, "key type")?,
        )?),
        "sign-as" => {
            let keys = typed_keys(&arg(args, 2, "seed")?, &arg(args, 3, "key type")?)?;
            let tx: Value = serde_json::from_str(&arg(args, 4, "tx json")?)?;
            signed_json(&sign_transaction(&tx, &keys)?, &[])
        }
        "sign-raw" => {
            // Signs exactly the fields given, whatever SigningPubKey holds: for transactions
            // xrpld must refuse (a key form or a validator reference as SigningPubKey).
            let keys = typed_keys(&arg(args, 2, "seed")?, &arg(args, 3, "key type")?)?;
            let tx: Value = serde_json::from_str(&arg(args, 4, "tx json")?)?;
            let signature = keys.sign_signing_data(&encode_for_signing(&tx)?)?;
            let signed = merged(tx, &json!({"TxnSignature": hex::encode_upper(signature)}));
            let blob = encode_transaction_json(&signed)?;
            Ok(json!({
                "tx_json": signed,
                "tx_blob": hex::encode_upper(&blob),
                "hash": transaction_id(&blob).to_string(),
            }))
        }
        "multisign" => {
            // Every signer signs the transaction with an empty SigningPubKey; the Signers go in
            // ascending account-ID order, as xrpld requires.
            let tx = merged(
                serde_json::from_str(&arg(args, 2, "tx json")?)?,
                &json!({"SigningPubKey": ""}),
            );
            let mut entries = Vec::new();
            for spec in args.get(3..).unwrap_or_default() {
                let parts: Vec<&str> = spec.split(':').collect();
                let [seed, key_type, mode] = parts.as_slice() else {
                    return Err(
                        format!("a signer is <seed>:<key type>:<key|ref>, got {spec}").into(),
                    );
                };
                let keys = typed_keys(seed, key_type)?;
                let account = keys.classic_address();
                let entry = match *mode {
                    "key" => sign_for_multisigning(&tx, &account, &keys)?,
                    "ref" => sign_for_multisigning(&tx, &account, &AccountReference::new(keys)?)?,
                    other => return Err(format!("signer mode is key or ref, got {other}").into()),
                };
                entries.push((
                    xrpl_core::address::decode_account_id(&account)?,
                    json!({ "Signer": entry }),
                ));
            }
            entries.sort_by_key(|(id, _)| *id);
            let signed = merged(
                tx,
                &json!({"Signers": entries.into_iter().map(|(_, e)| e).collect::<Vec<_>>()}),
            );
            signed_json(&signed, &[])
        }
        "cosign" => cosign(args),
        "encode" => {
            let tx: Value = serde_json::from_str(&arg(args, 2, "tx json")?)?;
            let blob = encode_transaction_json(&tx)?;
            Ok(json!({
                "tx_blob": hex::encode_upper(&blob),
                "hash": transaction_id(&blob).to_string(),
            }))
        }
        "batch-signers" => {
            let mut batch_tx: Value = serde_json::from_str(&arg(args, 2, "batch json")?)?;
            let signers = args
                .get(3..)
                .unwrap_or_default()
                .iter()
                .map(|spec| batch_signer(&batch_tx, spec))
                .collect::<Result<Vec<_>>>()?;
            batch::add_batch_signers(&mut batch_tx, signers)?;
            Ok(json!({ "tx_json": batch_tx }))
        }
        "channel-claim" => {
            let keys = typed_keys(&arg(args, 2, "seed")?, &arg(args, 3, "key type")?)?;
            let channel = arg(args, 4, "channel id")?;
            let drops: u64 = arg(args, 5, "drops")?.parse()?;
            Ok(json!({
                "signature": sign_payment_channel_claim(&channel, drops, &keys)?,
                "public_key": hex::encode_upper(keys.public_key()),
            }))
        }
        "escrow-key" => {
            // The Condition of an escrow this key releases, and its Fulfillment for the one that
            // <owner> made with <sequence> (`xrplf/escrow-key-condition`).
            use xrpl_core::crypto::escrow_key;
            let keys = typed_keys(&arg(args, 2, "seed")?, &arg(args, 3, "key type")?)?;
            let network: u32 = arg(args, 4, "network id")?.parse()?;
            let (owner, sequence) = (arg(args, 5, "owner")?, arg(args, 6, "sequence")?.parse()?);
            let condition = escrow_key::condition(keys.public_key())?;
            let fulfillment = escrow_key::sign(network, &owner, sequence, &keys)?;
            if !escrow_key::verify(network, &owner, sequence, &condition, &fulfillment)? {
                return Err("the fulfillment does not verify".into());
            }
            Ok(json!({
                "condition": condition,
                "fulfillment": fulfillment,
                "public_key": hex::encode_upper(keys.public_key()),
            }))
        }
        "claim-verify" => {
            // A claim signature another library made (CLM\0 ‖ channel ‖ drops), any key type.
            let channel = arg(args, 2, "channel id")?;
            let drops: u64 = arg(args, 3, "drops")?.parse()?;
            let signature = arg(args, 4, "signature hex")?;
            let public_key = arg(args, 5, "public key hex")?;
            Ok(json!({
                "verify": verify_payment_channel_claim(&channel, drops, signature.trim(), public_key.trim())?,
                "signature_len": signature.trim().len() / 2,
                "public_key_len": public_key.trim().len() / 2,
            }))
        }
        "validator-token" => {
            // xrpld reads [validator_token] as base64 of {"manifest": base64, "validation_secret_key":
            // hex}, and takes a 2560-byte secret for [validator_key_type] dilithium; the manifest's
            // signing key must be the secret's public key (ValidatorKeys.cpp:70-104, Manifest.cpp:284-325).
            let master = typed_keys(
                &arg(args, 2, "master seed")?,
                &arg(args, 3, "master key type")?,
            )?;
            let signing = Keypair::from_seed(&seed(&arg(args, 4, "signing seed")?)?)?;
            let sequence: u32 = arg(args, 5, "sequence")?.parse()?;
            let bytes = xrpl_core::manifest::sign_manifest(&master, &signing, sequence, None)?;
            let token = json!({
                "manifest": base64(&bytes),
                "validation_secret_key": hex::encode_upper(signing.private_key()),
            });
            Ok(json!({
                "validator_token": base64(token.to_string().as_bytes()),
                "manifest": hex::encode_upper(&bytes),
                "manifest_len": bytes.len(),
                "verify": xrpl_core::manifest::verify_manifest(&bytes)?,
                "sequence": sequence,
                "master": public_json(&master)?,
                "signing": public_json(&signing)?,
                "master_entry_index": keylet::manifest(master.public_key()).to_string(),
                "signing_entry_index": keylet::manifest(signing.public_key()).to_string(),
            }))
        }
        "manifest-revoke" => {
            let master = typed_keys(
                &arg(args, 2, "master seed")?,
                &arg(args, 3, "master key type")?,
            )?;
            let bytes = xrpl_core::manifest::revoke_master_key(&master)?;
            Ok(json!({
                "manifest": hex::encode_upper(&bytes),
                "manifest_len": bytes.len(),
                "verify": xrpl_core::manifest::verify_manifest(&bytes)?,
                "decoded": xrpl_core::manifest::decode_manifest(&bytes)?,
                "master_entry_index": keylet::manifest(master.public_key()).to_string(),
            }))
        }
        "keygen" => keys_json(&Seed::generate_with_type(KeyType::Dilithium)),
        "derive" => keys_json(&seed(&arg(args, 2, "seed")?)?),
        "sign" => {
            let keys = Keypair::from_seed(&seed(&arg(args, 2, "seed")?)?)?;
            let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
            let signed = sign_transaction(&tx, &keys)?;
            let blob = encode_transaction_json(&signed)?;
            let signature_len = hex_len(&signed, "TxnSignature");
            Ok(json!({
                "tx_json": signed,
                "tx_blob": hex::encode_upper(&blob),
                "hash": transaction_id(&blob).to_string(),
                "signature_len": signature_len,
                "self_verify": verify_transaction(&signed)?,
            }))
        }
        "msign" => {
            let keys = Keypair::from_seed(&seed(&arg(args, 2, "seed")?)?)?;
            let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
            let entry = sign_for_multisigning(&tx, &keys.classic_address(), &keys)?;
            Ok(json!({ "Signer": entry }))
        }
        "verify" => {
            let blob = hex::decode(arg(args, 2, "blob hex")?.trim())?;
            let tx = decode_transaction_binary(&blob)?;
            let key_len = hex_len(&tx, "SigningPubKey");
            Ok(json!({
                "tx_json": tx,
                "verify": verify_transaction(&tx)?,
                "signing_pub_key_len": key_len,
                "is_dilithium_key": key_len == dilithium::PUBLIC_KEY_LEN,
                "reencodes_to_same_blob": encode_transaction_json(&tx)? == blob,
                "hash": transaction_id(&blob).to_string(),
            }))
        }
        "sign-ref" => {
            let keys = Keypair::from_seed(&seed(&arg(args, 2, "seed")?)?)?;
            let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
            let signed = sign_transaction(&tx, &AccountReference::new(keys.clone())?)?;
            Ok(merged(
                signed_json(&signed, &[keys.public_key().to_vec()])?,
                &pq_extra(&keys)?,
            ))
        }
        "msign-ref" => {
            let keys = Keypair::from_seed(&seed(&arg(args, 2, "seed")?)?)?;
            let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
            let entry = sign_for_multisigning(
                &tx,
                &keys.classic_address(),
                &AccountReference::new(keys.clone())?,
            )?;
            Ok(json!({ "Signer": entry }))
        }
        "pqkeyset-a" => {
            let keys = Keypair::from_seed(&seed(&arg(args, 2, "seed")?)?)?;
            let fields: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
            let account = fields
                .get("Account")
                .and_then(Value::as_str)
                .ok_or("no Account")?;
            let tx = merged(
                pq_key_set::publish_key(account, keys.public_key())?,
                &fields,
            );
            let signed = pq_key_set::sign_with_published_key(&tx, &keys)?;
            pq_key_set::check_pq_key_set(&signed)?;
            Ok(merged(signed_json(&signed, &[])?, &pq_extra(&keys)?))
        }
        "pqkeyset-b" => {
            let pq = Keypair::from_seed(&seed(&arg(args, 2, "pq seed")?)?)?;
            let sender = typed_keys(
                &arg(args, 3, "sender seed")?,
                &arg(args, 4, "sender key type")?,
            )?;
            let fields: Value = serde_json::from_str(&arg(args, 5, "tx json")?)?;
            let account = fields
                .get("Account")
                .and_then(Value::as_str)
                .ok_or("no Account")?;
            let tx = merged(
                merged(pq_key_set::publish_key(account, pq.public_key())?, &fields),
                &json!({"SigningPubKey": hex::encode_upper(sender.public_key())}),
            );
            let proven = pq_key_set::add_pq_key_signature(&tx, &pq)?;
            let signed = sign_transaction(&proven, &sender)?;
            pq_key_set::check_pq_key_set(&signed)?;
            let checks = json!({
                "verify": verify_transaction(&signed)?,
                "pq_key_signature_verifies": pq_key_set::verify_pq_key_signature(&signed)?,
            });
            Ok(merged(
                merged(signed_json(&signed, &[])?, &pq_extra(&pq)?),
                &checks,
            ))
        }
        "pqdelete" => {
            let keys = typed_keys(&arg(args, 2, "seed")?, &arg(args, 3, "key type")?)?;
            let fields: Value = serde_json::from_str(&arg(args, 4, "tx json")?)?;
            let account = fields
                .get("Account")
                .and_then(Value::as_str)
                .ok_or("no Account")?;
            let key_id: [u8; 20] = hex::decode(arg(args, 5, "key id hex")?.trim())?
                .try_into()
                .map_err(|_| "a key id is 20 bytes")?;
            let tx = merged(pq_key_set::delete_key(account, &key_id)?, &fields);
            pq_key_set::check_pq_key_set(&tx)?;
            signed_json(&sign_transaction(&tx, &keys)?, &[])
        }
        "verify-entry" => {
            let blob = hex::decode(arg(args, 2, "blob hex")?.trim())?;
            let node: Value = serde_json::from_str(&arg(args, 3, "node json")?)?;
            let entry = PqPublicKeyEntry::from_json(&node)?;
            let tx = decode_transaction_binary(&blob)?;
            let lookup = |id: &[u8; 20]| entry.key_for(id).map(|_| entry.clone());
            Ok(json!({
                "check": check_name(&verify_transaction_with_keys(&tx, &lookup)?),
                "entry_key_type": entry.key_type,
                "entry_key_len": entry.key.len(),
                "hash": transaction_id(&blob).to_string(),
            }))
        }
        "fee" => {
            let base: u64 = arg(args, 2, "base fee")?.parse()?;
            let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
            Ok(json!({ "fee_drops": cost::transaction_fee_drops(&tx, 0, base, 0)? }))
        }
        "strip" => {
            let blob = hex::decode(arg(args, 2, "blob hex")?.trim())?;
            let stored = witness_separated_blob(&blob)?;
            Ok(json!({
                "stored_blob": hex::encode_upper(&stored),
                "stored_hash": transaction_id(&stored).to_string(),
                "hash": transaction_id(&blob).to_string(),
            }))
        }
        "ledger-verify" => {
            let text = std::fs::read_to_string(arg(args, 2, "ledger json file")?)?;
            let answer: Value = serde_json::from_str(&text)?;
            let answer = answer.get("result").unwrap_or(&answer);
            let ledger = verify_ledger_response(answer)?;
            let old_rule = transaction_tree_hash(
                ledger
                    .transactions
                    .iter()
                    .map(|t| (t.tx_blob.as_slice(), t.meta.as_slice())),
            )?;
            let txs: Vec<Value> = ledger
                .transactions
                .iter()
                .map(|t| {
                    let json = t.tx_json().unwrap_or(Value::Null);
                    json!({
                        "id": t.id.to_string(),
                        "type": json.get("TransactionType").cloned().unwrap_or(Value::Null),
                        "signatures_omitted": t.signatures_omitted,
                        "blob_hashes_to_id": transaction_id(&t.tx_blob) == t.id,
                        "has_TxnSignature": json.get("TxnSignature").is_some(),
                        "has_Signers": json.get("Signers").is_some(),
                    })
                })
                .collect();
            Ok(json!({
                "verified": true,
                "ledger_hash": ledger.hash.to_string(),
                "ledger_index": ledger.header.ledger_index,
                "transaction_hash": ledger.header.transaction_hash.to_string(),
                "old_rule_root": old_rule.to_string(),
                "old_rule_matches": old_rule == ledger.header.transaction_hash,
                "omitted": ledger.transactions.iter().filter(|t| t.signatures_omitted).count(),
                "transactions": txs,
            }))
        }
        "manifest" => {
            let master = Keypair::from_seed(&seed(&arg(args, 2, "master seed")?)?)?;
            let signing = Keypair::from_seed(&seed(&arg(args, 3, "signing seed")?)?)?;
            let sequence: u32 = arg(args, 4, "sequence")?.parse()?;
            let bytes = xrpl_core::manifest::sign_manifest(&master, &signing, sequence, None)?;
            Ok(json!({
                "manifest": hex::encode_upper(&bytes),
                "manifest_len": bytes.len(),
                "verify": xrpl_core::manifest::verify_manifest(&bytes)?,
                "master_public_key": hex::encode_upper(master.public_key()),
                "signing_public_key": hex::encode_upper(signing.public_key()),
                "master_account": master.classic_address(),
                "master_entry_index": keylet::manifest(master.public_key()).to_string(),
                "signing_entry_index": keylet::manifest(signing.public_key()).to_string(),
            }))
        }
        "vl-sign" => vl_sign(args),
        other => Err(format!(
            "unknown command {other}: keygen | derive | sign | msign | verify | sign-ref | \
             msign-ref | pqkeyset-a | pqkeyset-b | pqdelete | verify-entry | fee | strip | \
             ledger-verify | manifest | keys-as | sign-as | sign-raw | \
             multisign | encode | batch-signers | channel-claim | escrow-key | claim-verify | validator-token | \
             manifest-revoke | vl-sign | uov-* | falcon-* | mldsa65-* | slhdsa-* | passkey-*"
        )
        .into()),
    }
}

/// The key types `bulk-sign` takes (those `typed_keys` names; a build without a
/// type's feature refuses it there).
const BULK_KEY_TYPES: [&str; 9] = [
    "secp256k1",
    "ed25519",
    "dilithium",
    "uov",
    "falcon",
    "ml-dsa-65",
    "sphincs",
    "shrincs",
    "p256",
];

/// How many lines `bulk-sign` signs before it writes them.
const BULK_BATCH: usize = 2048;

/// What a `bulk-sign` line asks for.
enum BulkOp {
    /// `sign_transaction` with the seed's key (a UOV key signs by reference).
    Sign,
    /// The `PQKeySet` that publishes the seed's UOV key, as `uov-pqkeyset-a`.
    UovPqKeySet,
}

/// One `bulk-sign` line, read.
struct BulkJob {
    /// Which of the distinct seeds.
    key: usize,
    op: BulkOp,
    tx: Value,
}

/// `bulk-sign <key type> [--threads N] [--verify]` (GAP D, the performance
/// runs): many transactions signed in one process. `input` holds one JSON
/// object a line, `{"seed": <family seed>, "tx": <tx json>}`, or, for key type
/// `uov`, `{"seed", "op": "uov-pqkeyset-a", "tx"}` for the `PQKeySet` that
/// publishes the seed's key. Each distinct seed's keys are made once; the
/// lines are signed on `--threads` threads (default: the machine's), a batch
/// at a time, and written to `out` in their input order as `{"i", "tx_blob",
/// "hash"}`, with `"verify"` (the SDK's own check, with the key itself) under
/// `--verify`. No line written and no error holds a seed. Returns the summary.
fn bulk_sign(args: &[String], input: &str, out: &mut dyn std::io::Write) -> Result<Value> {
    let key_type = arg(args, 2, "key type")?;
    if !BULK_KEY_TYPES.contains(&key_type.as_str()) {
        return Err(format!("bulk-sign: unknown key type {key_type}").into());
    }
    let mut threads = std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get);
    let mut verify = false;
    let mut options = args.iter().skip(3);
    while let Some(o) = options.next() {
        match o.as_str() {
            "--threads" => threads = options.next().ok_or("--threads needs a number")?.parse()?,
            "--verify" => verify = true,
            other => return Err(format!("bulk-sign: unknown option {other}").into()),
        }
    }
    if threads == 0 {
        return Err("bulk-sign: --threads must be at least 1".into());
    }

    // Every line read first, so that a bad one stops the run before anything is signed.
    let mut seeds: Vec<(String, usize)> = Vec::new();
    let mut index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut jobs = Vec::new();
    for (n, line) in input.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let at = n + 1;
        let v: Value =
            serde_json::from_str(line).map_err(|e| format!("line {at}: not JSON ({e})"))?;
        let seed = v
            .get("seed")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("line {at}: no seed"))?;
        let tx = v
            .get("tx")
            .filter(|t| t.is_object())
            .cloned()
            .ok_or_else(|| format!("line {at}: no tx object"))?;
        let op = match v.get("op").and_then(Value::as_str) {
            None | Some("sign") => BulkOp::Sign,
            Some("uov-pqkeyset-a") if key_type == "uov" => BulkOp::UovPqKeySet,
            Some(_) => {
                return Err(
                    format!("line {at}: op is sign, or (key type uov) uov-pqkeyset-a").into(),
                )
            }
        };
        let key = *index.entry(seed.to_owned()).or_insert_with(|| {
            seeds.push((seed.to_owned(), at));
            seeds.len() - 1
        });
        jobs.push(BulkJob { key, op, tx });
    }

    // Each seed's keys, made once, on the threads; an error names the first line of that seed.
    let defs = Definitions::active();
    let started = std::time::Instant::now();
    let chunk = seeds.len().div_ceil(threads).max(1);
    let made: Vec<std::result::Result<Vec<Keypair>, String>> = std::thread::scope(|scope| {
        let handles: Vec<_> = seeds
            .chunks(chunk)
            .map(|part| {
                let (defs, key_type) = (&defs, &key_type);
                scope.spawn(move || {
                    defs.scope(|| {
                        part.iter()
                            .map(|(seed, at)| {
                                typed_keys(seed, key_type).map_err(|_| {
                                    format!("line {at}: the seed does not make a {key_type} key")
                                })
                            })
                            .collect()
                    })
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap_or_else(|_| Err("a key thread panicked".to_owned()))
            })
            .collect()
    });
    let mut keys = Vec::with_capacity(seeds.len());
    for part in made {
        keys.extend(part?);
    }
    let derive_secs = started.elapsed().as_secs_f64();

    // The lines, a batch at a time, each batch split among the threads and written in order.
    let started = std::time::Instant::now();
    let mut written = 0usize;
    for batch in jobs.chunks(BULK_BATCH) {
        let chunk = batch.len().div_ceil(threads).max(1);
        let signed: Vec<std::result::Result<Vec<Value>, String>> = std::thread::scope(|scope| {
            let handles: Vec<_> = batch
                .chunks(chunk)
                .map(|part| {
                    let (defs, keys) = (&defs, &keys);
                    scope.spawn(move || {
                        defs.scope(|| {
                            part.iter()
                                .map(|job| {
                                    keys.get(job.key)
                                        .ok_or_else(|| "a key went missing".to_owned())
                                        .and_then(|k| bulk_one(job, k, verify))
                                })
                                .collect()
                        })
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|h| {
                    h.join()
                        .unwrap_or_else(|_| Err("a signing thread panicked".to_owned()))
                })
                .collect()
        });
        for part in signed {
            for mut line in part? {
                if let Some(o) = line.as_object_mut() {
                    o.insert("i".into(), json!(written));
                }
                writeln!(out, "{line}")?;
                written += 1;
            }
        }
    }
    out.flush()?;
    Ok(json!({
        "signed": written,
        "keys": keys.len(),
        "threads": threads,
        "key_type": key_type,
        "derive_secs": derive_secs,
        "sign_secs": started.elapsed().as_secs_f64(),
    }))
}

/// One `bulk-sign` line signed: its blob and ID (and, with `verify`, the SDK's
/// check with the key itself). An error is the job's, with no seed in it.
fn bulk_one(job: &BulkJob, keys: &Keypair, verify: bool) -> std::result::Result<Value, String> {
    let fail = |e: &dyn std::fmt::Display| e.to_string();
    let signed = match job.op {
        BulkOp::Sign => sign_transaction(&job.tx, keys).map_err(|e| fail(&e))?,
        BulkOp::UovPqKeySet => {
            let account = job
                .tx
                .get("Account")
                .and_then(Value::as_str)
                .ok_or("the PQKeySet has no Account")?;
            let tx = merged(
                pq_key_set::publish_key(account, keys.verifying_key()).map_err(|e| fail(&e))?,
                &job.tx,
            );
            let signed = pq_key_set::sign_with_published_key(&tx, keys).map_err(|e| fail(&e))?;
            pq_key_set::check_pq_key_set(&signed).map_err(|e| fail(&e))?;
            signed
        }
    };
    let blob = encode_transaction_json(&signed).map_err(|e| fail(&e))?;
    let mut line = json!({
        "tx_blob": hex::encode_upper(&blob),
        "hash": transaction_id(&blob).to_string(),
    });
    if verify {
        let check = verify_transaction_with_keys(
            &signed,
            &PqKeys::new(vec![keys.verifying_key().to_vec()]),
        )
        .map_err(|e| fail(&e))?;
        if let Some(o) = line.as_object_mut() {
            o.insert(
                "verify".into(),
                json!(matches!(check, SignatureCheck::Valid)),
            );
        }
    }
    Ok(line)
}

/// The passkey commands (the `passkey` feature), under the numbering in scope.
#[cfg(feature = "passkey")]
mod passkey_mode {
    use super::{arg, typed_keys, Result};
    use serde_json::{json, Value};
    use sha2::{Digest, Sha256};
    use xrpl_core::codec::encode_transaction_json;
    use xrpl_core::crypto::{p256, verify_transaction};
    use xrpl_core::hashes::transaction_id;
    use xrpl_core::transaction::passkey::{self, Assertion, Authenticator};

    pub(super) fn run(cmd: &str, args: &[String]) -> Result<Value> {
        match cmd {
            "passkey-sign" => {
                let keys = typed_keys(&arg(args, 2, "seed")?, "p256")?;
                let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
                let rp_id = args.get(4).map_or("wallet.example", String::as_str);
                let default_origin = format!("https://{rp_id}");
                let origin = args.get(5).map_or(default_origin.as_str(), String::as_str);
                let credential_id = match args.get(6) {
                    Some(h) => hex::decode(h.trim())?,
                    None => Sha256::digest(keys.public_key())
                        .iter()
                        .take(16)
                        .copied()
                        .collect(),
                };
                let signed = passkey::sign_with_passkey(
                    &tx,
                    &keys,
                    &Authenticator {
                        rp_id,
                        origin,
                        credential_id: &credential_id,
                        counter: 1,
                    },
                )?;
                answer(&signed, None)
            }
            "passkey-challenge" => {
                let key = hex::decode(arg(args, 2, "public key hex")?.trim())?;
                let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
                let ready = passkey::challenge(&tx, &key)?;
                Ok(json!({
                    "tx_json": ready.tx_json,
                    "signing_data": hex::encode_upper(&ready.signing_data),
                    "challenge": ready.challenge,
                }))
            }
            "passkey-assemble" => {
                let tx: Value = serde_json::from_str(&arg(args, 2, "tx json")?)?;
                let unhex = |i: usize, what: &str| -> Result<Vec<u8>> {
                    Ok(hex::decode(arg(args, i, what)?.trim())?)
                };
                let assertion = Assertion {
                    credential_id: unhex(3, "credential id hex")?,
                    authenticator_data: unhex(4, "authenticator data hex")?,
                    client_data_json: unhex(5, "client data json hex")?,
                    signature: unhex(6, "signature hex")?,
                };
                let s_was_high = !p256::is_low_s(&assertion.signature)?;
                answer(&passkey::with_assertion(&tx, &assertion)?, Some(s_was_high))
            }
            other => Err(format!(
                "unknown command {other}: passkey-sign | passkey-challenge | passkey-assemble"
            )
            .into()),
        }
    }

    /// A signed transaction's answer: its JSON, blob, ID and the SDK's verdict.
    fn answer(signed: &Value, s_was_high: Option<bool>) -> Result<Value> {
        let blob = encode_transaction_json(signed)?;
        let mut out = json!({
            "tx_json": signed,
            "tx_blob": hex::encode_upper(&blob),
            "hash": transaction_id(&blob).to_string(),
            "verify": verify_transaction(signed)?,
        });
        if let (Some(high), Some(obj)) = (s_was_high, out.as_object_mut()) {
            obj.insert("s_was_high".into(), json!(high));
        }
        Ok(out)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match run(&args) {
        Ok(v) => println!("{v}"),
        Err(e) => {
            println!("{}", json!({ "error": e.to_string() }));
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    //! `cargo test -p halcyon-xrpl-core --features pq[,falcon] --example pq_referee`
    use super::{merged, run, Result};
    use serde_json::{json, Value};
    use sha2::{Digest, Sha256, Sha512};
    use xrpl_core::codec::definitions::{Definitions, Profile};
    use xrpl_core::crypto::{KeyType, Seed};
    use xrpl_core::hashes::keylet;

    /// One command line, as `main` would run it.
    fn call(args: &[&str]) -> Result<Value> {
        let mut argv = vec!["pq_referee".to_owned()];
        argv.extend(args.iter().map(|a| (*a).to_owned()));
        run(&argv)
    }

    fn ok(args: &[&str]) -> Value {
        call(args).unwrap_or_else(|e| panic!("{args:?}: {e}"))
    }

    fn text(v: &Value, field: &str) -> String {
        v[field]
            .as_str()
            .unwrap_or_else(|| panic!("no {field} in {v}"))
            .to_owned()
    }

    /// Standard base64 with padding, as xrpld's `base64Decode` reads a token.
    fn unbase64(s: &str) -> Vec<u8> {
        const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        assert_eq!(s.len() % 4, 0, "padded to whole quanta");
        let mut out = Vec::new();
        for quantum in s.as_bytes().chunks(4) {
            let mut n = 0u32;
            let mut pad = 0;
            for &c in quantum {
                n <<= 6;
                if c == b'=' {
                    pad += 1;
                } else {
                    assert_eq!(pad, 0, "padding only at the end");
                    n |= u32::try_from(ALPHABET.iter().position(|&a| a == c).expect("base64"))
                        .expect("six bits");
                }
            }
            let bytes = n.to_be_bytes();
            out.extend_from_slice(&bytes[1..4 - pad]);
        }
        out
    }

    #[test]
    fn uov_validator_token_is_the_token_xrpld_reads() {
        let signing_seed = text(&ok(&["uov-keygen"]), "seed");
        let signing = ok(&["uov-derive", &signing_seed]);
        // The secret is the 32-byte UOV seed: SHA-512Half of the family seed's 16 bytes, derived here
        // independently, as the lab's uov_keys.py derived it for the tokens xrpld took on 8 December.
        let entropy = Seed::from_base58_with_type(&signing_seed, KeyType::Uov).expect("seed");
        assert_eq!(entropy.as_bytes().len(), 16);
        let secret = Sha512::digest(entropy.as_bytes())[..32].to_vec();
        assert_eq!(
            hex::encode_upper(Sha256::digest(&secret)),
            text(&signing, "private_key_sha256")
        );

        let uov_master_seed = text(&ok(&["uov-keygen"]), "seed");
        let uov_master = ok(&["uov-derive", &uov_master_seed]);
        let classic_master_seed = text(&ok(&["uov-keygen"]), "seed");
        let classic_master = ok(&["keys-as", &classic_master_seed, "ed25519"]);
        for (master_seed, master_type, entry) in [
            (
                &uov_master_seed,
                "uov",
                text(&uov_master, "validator_reference"),
            ),
            (
                &classic_master_seed,
                "ed25519",
                text(&classic_master, "node_public"),
            ),
        ] {
            let t = ok(&[
                "uov-validator-token",
                master_seed,
                master_type,
                &signing_seed,
                "1",
            ]);
            assert_eq!(
                t["verify"],
                json!(true),
                "{master_type}: both signatures verify"
            );
            assert_eq!(t["validator_ephemeral_key_type"], "uov");
            assert_eq!(t["sequence"], json!(1));
            assert_eq!(
                text(&t, "validators_entry"),
                entry,
                "{master_type}: how [validators] names it"
            );
            assert_eq!(
                text(&t, "signing_key_name"),
                text(&signing, "validator_reference")
            );
            assert_eq!(
                text(&t, "signing_validator_reference"),
                text(&signing, "validator_reference")
            );
            assert_eq!(t["validation_secret_key_len"], json!(32));

            // The token: base64 of {"manifest": base64, "validation_secret_key": hex}, nothing else.
            let token: Value = serde_json::from_slice(&unbase64(&text(&t, "validator_token")))
                .expect("JSON inside");
            let obj = token.as_object().expect("an object");
            assert_eq!(obj.len(), 2, "{token}");
            assert_eq!(
                hex::encode_upper(unbase64(&text(&token, "manifest"))),
                text(&t, "manifest")
            );
            assert_eq!(
                text(&token, "validation_secret_key"),
                hex::encode_upper(&secret)
            );
            // Compact, keys in this order: byte for byte the form uov_keys.py wrote.
            let expected = format!(
                "{{\"manifest\":\"{}\",\"validation_secret_key\":\"{}\"}}",
                text(&token, "manifest"),
                hex::encode_upper(&secret)
            );
            assert_eq!(unbase64(&text(&t, "validator_token")), expected.as_bytes());

            // The Manifest entries sit in AlphaNet's keylet space ('&'), as on the ledger.
            let master_name = hex::decode(text(&t, "master_key_name")).expect("hex");
            let signing_name = hex::decode(text(&t, "signing_key_name")).expect("hex");
            assert_eq!(
                text(&t, "master_entry_index"),
                keylet::manifest_in(Profile::AlphaNet, &master_name).to_string()
            );
            assert_eq!(
                text(&t, "signing_entry_index"),
                keylet::manifest_in(Profile::AlphaNet, &signing_name).to_string()
            );
            // The manifest uov-manifest makes for the same keys: the same keys and length (a UOV
            // signature draws a fresh salt, so the signature bytes differ).
            let m = ok(&["uov-manifest", master_seed, master_type, &signing_seed, "1"]);
            for field in [
                "master_key_name",
                "signing_key_name",
                "manifest_len",
                "master_account",
            ] {
                assert_eq!(m[field], t[field], "{field}");
            }
        }
        // The sequence is required.
        assert!(call(&[
            "uov-validator-token",
            &uov_master_seed,
            "uov",
            &signing_seed
        ])
        .is_err());
    }

    #[cfg(feature = "falcon")]
    #[test]
    fn falcon_manifest_entry_indexes_follow_the_numbering() {
        use xrpl_core::manifest;
        let master_seed = text(&ok(&["falcon-keygen"]), "seed");
        let signing_seed = text(&ok(&["falcon-keygen"]), "seed");
        let key = |seed: &str| {
            hex::decode(text(&ok(&["falcon-derive", seed]), "public_key")).expect("hex")
        };
        let master_name = manifest::manifest_key_name(&key(&master_seed));
        let signing_name = manifest::manifest_key_name(&key(&signing_seed));
        let develop = keylet::manifest_in(Profile::Quantum, &master_name).to_string();
        let alphanet = keylet::manifest_in(Profile::AlphaNet, &master_name).to_string();
        assert_ne!(develop, alphanet, "'M' and '&' name different entries");
        let cases: [(&[&str], Profile, &str); 5] = [
            (&[], Profile::Quantum, "develop"),
            (&["--profile", "develop"], Profile::Quantum, "develop"),
            (&["--network-id", "24100"], Profile::AlphaNet, "alphanet"),
            (&["--profile", "alphanet"], Profile::AlphaNet, "alphanet"),
            (
                &["--profile", "alphanet", "--network-id", "24199"],
                Profile::AlphaNet,
                "alphanet",
            ),
        ];
        for (options, profile, numbering) in cases {
            let with = |command: &[&str]| -> Value {
                // The options go after the command here, before it in the second half.
                let mut a: Vec<&str> = command.to_vec();
                a.extend_from_slice(options);
                let after = ok(&a);
                let mut b: Vec<&str> = options.to_vec();
                b.extend_from_slice(command);
                assert_eq!(ok(&b)["master_entry_index"], after["master_entry_index"]);
                after
            };
            let want_master = keylet::manifest_in(profile, &master_name).to_string();
            let want_signing = keylet::manifest_in(profile, &signing_name).to_string();
            let m = with(&[
                "falcon-manifest",
                &master_seed,
                "falcon",
                &signing_seed,
                "1",
            ]);
            assert_eq!(
                text(&m, "master_entry_index"),
                want_master,
                "falcon-manifest {options:?}"
            );
            assert_eq!(
                text(&m, "signing_entry_index"),
                want_signing,
                "falcon-manifest {options:?}"
            );
            assert_eq!(m["numbering"], numbering);
            assert_eq!(m["verify"], json!(true));
            let r = with(&["falcon-revoke", &master_seed, "falcon"]);
            assert_eq!(
                text(&r, "master_entry_index"),
                want_master,
                "falcon-revoke {options:?}"
            );
            assert_eq!(r["numbering"], numbering);
            let v = with(&[
                "falcon-validator-token",
                &master_seed,
                "falcon",
                &signing_seed,
                "1",
            ]);
            assert_eq!(
                text(&v, "master_entry_index"),
                want_master,
                "falcon-validator-token {options:?}"
            );
            assert_eq!(
                text(&v, "signing_entry_index"),
                want_signing,
                "falcon-validator-token {options:?}"
            );
            assert_eq!(v["numbering"], numbering);
        }
    }

    /// The drill commands of one new key type (`mldsa65-*`, `slhdsa-*` or
    /// `shrincs-*`), end to end under AlphaNet's numbering: keys, a single
    /// signature that verifies, the forgeries `xrpld` must refuse, a
    /// multi-signature, a BatchSigner and a claim; `--random` reproduces a
    /// signature (SHRINCS: is refused, and signing again gives the same).
    #[cfg(any(feature = "mldsa65", feature = "slhdsa", feature = "shrincs"))]
    fn drill_commands_work(prefix: &str, key_type: &str, draw: usize, key_len: usize) {
        let cmd = |verb: &str| format!("{prefix}-{verb}");
        let keys = ok(&[&cmd("keygen")]);
        let seed = text(&keys, "seed");
        assert_eq!(keys["key_type"], key_type);
        assert_eq!(keys["public_key_len"], key_len);
        let derived = ok(&[&cmd("derive"), &seed]);
        assert_eq!(derived, keys);
        let address = text(&keys, "address");

        let tx = json!({"TransactionType": "Payment", "Account": address,
            "Destination": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Amount": "1000000",
            "Fee": "12", "Sequence": 5, "NetworkID": 24100})
        .to_string();
        let signed = ok(&[&cmd("sign"), &seed, &tx]);
        assert_eq!(signed["numbering"], "alphanet");
        assert_eq!(signed["verify"], json!(true));
        let blob = text(&signed, "tx_blob");
        let verified = ok(&[&cmd("verify"), &blob]);
        assert_eq!(verified["verify"], json!(true));
        assert_eq!(verified["reencodes_to_same_blob"], json!(true));
        assert_eq!(verified[format!("is_{prefix}_key")], json!(true));
        assert_eq!(verified["signing_pub_key_len"], key_len);
        assert_eq!(verified["hash"], signed["hash"]);

        let mut kinds = vec!["flip", "truncate"];
        if key_len == 33 || key_len == 49 {
            kinds.push("key-header");
        } else {
            assert!(call(&[&cmd("forge"), &blob, "key-header"]).is_err());
        }
        for kind in kinds {
            let forged = ok(&[&cmd("forge"), &blob, kind]);
            assert_ne!(forged["sdk_verify"], json!(true), "{kind}");
            assert_ne!(forged["hash"], signed["hash"]);
        }

        if draw == 0 {
            // Deterministic: no --random, and the same signature every time.
            assert!(call(&[&cmd("sign"), "--random", "5A", &seed, &tx]).is_err());
            assert_eq!(
                ok(&[&cmd("sign"), &seed, &tx])["tx_blob"],
                signed["tx_blob"]
            );
        } else {
            // The same --random gives the same signature; another, another.
            let random = "5A".repeat(draw);
            let one = ok(&[&cmd("sign"), "--random", &random, &seed, &tx]);
            let two = ok(&[&cmd("sign"), "--random", &random, &seed, &tx]);
            assert_eq!(one["tx_blob"], two["tx_blob"]);
            assert_eq!(
                (one["random_used"].clone(), one["random_left"].clone()),
                (json!(draw), json!(0))
            );
            assert_ne!(one["tx_blob"], signed["tx_blob"]);
            assert!(call(&[&cmd("sign"), "--random", "5A", &seed, &tx]).is_err());
        }

        let entry = ok(&[&cmd("msign"), &seed, &tx]);
        assert_eq!(entry["Signer"]["Account"], json!(address));
        let other = text(&ok(&[&cmd("keygen")]), "seed");
        let multi = ok(&[
            &cmd("multisign"),
            &json!({"TransactionType": "AccountSet",
                "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Fee": "36",
                "Sequence": 2, "NetworkID": 24100})
            .to_string(),
            &format!("{seed}:{key_type}"),
            &format!("{other}:{key_type}"),
        ]);
        assert_eq!(multi["verify"], json!(true));
        assert_eq!(multi["numbering"], "alphanet");

        let inner = |seq: u32| {
            json!({"RawTransaction": {"TransactionType": "Payment",
                "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Destination": address,
                "Amount": "1000", "Sequence": seq, "Fee": "0", "Flags": 0x4000_0000u32,
                "SigningPubKey": "", "NetworkID": 24100}})
        };
        let outer_seed = "sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r";
        let mut both = vec![inner(7)];
        both.push(
            json!({"RawTransaction": {"TransactionType": "Payment", "Account": address,
            "Destination": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Amount": "1000",
            "Sequence": 6, "Fee": "0", "Flags": 0x4000_0000u32, "SigningPubKey": "",
            "NetworkID": 24100}}),
        );
        let batch_json = json!({"TransactionType": "Batch",
            "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Fee": "100", "Sequence": 6,
            "Flags": 0x0001_0000, "NetworkID": 24100, "RawTransactions": both});
        let batch = ok(&[
            &cmd("batch"),
            outer_seed,
            "ed25519",
            &batch_json.to_string(),
            &format!("{seed}:{key_type}:{address}"),
        ]);
        assert_eq!(batch["batch_signers_verify"], json!(true));
        assert_eq!(batch["numbering"], "alphanet");

        let channel = "5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3";
        let claim = ok(&[&cmd("claim"), &seed, channel, "1000000"]);
        assert_eq!(claim["verify"], json!(true));
        assert_eq!(claim["address"], json!(address));
    }

    #[cfg(feature = "mldsa65")]
    #[test]
    fn mldsa65_drill_commands() {
        drill_commands_work("mldsa65", "ml-dsa-65", 32, 1952);
        let keys = ok(&["mldsa65-keygen"]);
        assert_eq!(keys["node_public"], Value::Null);
        assert_eq!(keys["manifest_entry_index"], Value::Null);
        assert_eq!(text(&keys, "account_public").len(), 2673);
    }

    #[cfg(feature = "slhdsa")]
    #[test]
    fn slhdsa_drill_commands() {
        drill_commands_work("slhdsa", "sphincs", 16, 33);
        let keys = ok(&["slhdsa-derive", "sp6JdwovBCsiwnMhXuvZGZtPUoGVj"]);
        assert_eq!(keys["address"], "rttzSwqc7szsNFgPoRFk1qgwMajehKCXV");
        assert_eq!(
            keys["node_public"],
            "nHTEjgDGhSz1YtHsP7ePTH18dbUadWi9QoxuL9EAWTnRQDcXzJRp"
        );
    }

    #[cfg(feature = "shrincs")]
    #[test]
    fn shrincs_drill_commands() {
        drill_commands_work("shrincs", "shrincs", 0, 49);
        // xrpld's account vector (Shrincs.cpp:450-459 at a867de5e66).
        let keys = ok(&["shrincs-derive", "snMwVWs2hZzfDUF3p2tHZ3EgmyhFs"]);
        assert_eq!(keys["address"], "rp4sjGtLGKoMGNri5vHmhx93U3hMW7gkAj");
        assert_eq!(
            keys["public_key"],
            "F74526AC2F0C2CAEE6FD6CE52E362E8B09ADCB2C1D64112F1A037BBDC3659CAF3C758F54C69FB4F52AC9D82880941A69A2"
        );
        assert_eq!(keys["structure"], "001F");
        assert_eq!(keys["private_key_len"], 82);
        assert!(text(&keys, "node_public").starts_with("sL"));
        assert_eq!(text(&keys, "node_public").len(), 74);

        // A signature's path, and a multi-signature of every key type built in.
        let seed = text(&keys, "seed");
        let tx = json!({"TransactionType": "AccountSet",
            "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Fee": "60",
            "Sequence": 2, "NetworkID": 24100})
        .to_string();
        let mut specs = vec![
            format!("{seed}:shrincs"),
            "sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r:ed25519".to_owned(),
        ];
        if cfg!(feature = "falcon") {
            specs.push("sp6JdwovBCsiwnMhXuvZGZtPUoGVj:falcon".to_owned());
        }
        if cfg!(feature = "mldsa65") {
            specs.push("snMwVWs2hZzfDUF3p2tHZ3EgmyhFs:ml-dsa-65".to_owned());
        }
        if cfg!(feature = "slhdsa") {
            specs.push("shUwVw52ofnCUX5m7kPTKzJdr4HEH:sphincs".to_owned());
        }
        let mut argv = vec!["shrincs-multisign", tx.as_str()];
        argv.extend(specs.iter().map(String::as_str));
        let multi = ok(&argv);
        assert_eq!(multi["verify"], json!(true));
        assert_eq!(
            multi["tx_json"]["Signers"].as_array().unwrap().len(),
            specs.len()
        );
        let pay = json!({"TransactionType": "Payment", "Account": keys["address"],
            "Destination": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Amount": "1",
            "Fee": "12", "Sequence": 1, "NetworkID": 24100})
        .to_string();
        let signed = ok(&["shrincs-sign", &seed, &pay]);
        let verified = ok(&["shrincs-verify", &text(&signed, "tx_blob")]);
        assert_eq!(verified["signature_len"], 5777);
        assert_eq!(verified["signature_path"]["path"], "stateless");

        // AlphaNet's live list: fifteen SHRINCS signatures, nine stateful.
        let vl = ok(&[
            "shrincs-vl",
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/vectors/shrincs_alphanet_vl.json"
            ),
        ]);
        assert_eq!(vl["signatures"], 15);
        assert_eq!(vl["shrincs_signatures"], 15);
        assert_eq!(vl["stateless"], 6);
        assert_eq!(vl["stateful"], 9);
        assert_eq!(vl["all_valid"], json!(true));
        assert_eq!(vl["publisher_manifest_names_it"], json!(true));
        assert_eq!(
            vl["vl_sha256"],
            "E1C0C153D19598E4F4480920D146A1B6B6C8613875445A4CD63F1A71F6500931"
        );
        for v in vl["validators"].as_array().unwrap() {
            assert_eq!(v["manifest_master_is_the_listed_key"], json!(true));
            assert_eq!(v["manifest"]["verify_manifest"], json!(true));
        }
    }

    /// `--leaves`, `shrincs-leaves-init`, `shrincs-leaves-show` and
    /// `shrincs-scan`: each signing command takes the next leaf of the file's
    /// key and says which; the scan finds every counter, once.
    #[cfg(feature = "shrincs-leaf-file")]
    #[test]
    fn shrincs_leaf_file_commands() {
        use xrpl_core::crypto::shrincs::LeafFile;
        let dir = std::env::temp_dir().join(format!("pq-referee-leaves-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.leaves").display().to_string();
        let keys = ok(&["shrincs-keygen"]);
        let (seed, address) = (text(&keys, "seed"), text(&keys, "address"));
        let init = ok(&["shrincs-leaves-init", &seed, &file]);
        assert_eq!(
            (init["next"].clone(), init["budget"].clone()),
            (json!(0), json!(32))
        );
        assert_eq!(init["address"], json!(address));
        assert!(call(&["shrincs-leaves-init", &seed, &file]).is_err());
        let show = ok(&["shrincs-leaves-show", &file]);
        assert_eq!(show["next"], 0);
        assert_eq!(show["held_by_a_signer"], json!(false));

        let pay = json!({"TransactionType": "Payment", "Account": address,
            "Destination": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Amount": "1",
            "Fee": "12", "Sequence": 1, "NetworkID": 24100})
        .to_string();
        let one = ok(&["shrincs-sign", "--leaves", &file, &seed, &pay]);
        assert_eq!(one["verify"], json!(true));
        assert_eq!(one["signature_len"], 548);
        assert_eq!(
            one["leaves"]["used"],
            json!([{"counter": 0, "signature_len": 548, "path": "stateful"}])
        );
        assert_eq!(
            (
                one["leaves"]["next"].clone(),
                one["leaves"]["remaining"].clone()
            ),
            (json!(1), json!(31))
        );
        let two = ok(&["shrincs-sign", &seed, &pay, "--leaves", &file]);
        assert_eq!(two["signature_len"], 564);
        assert_ne!(two["hash"], one["hash"]);
        let stateless = ok(&["shrincs-sign", &seed, &pay]);
        assert_eq!(stateless["signature_len"], 5777);

        let set = json!({"TransactionType": "AccountSet",
            "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Fee": "36", "Sequence": 2,
            "NetworkID": 24100})
        .to_string();
        let multi = ok(&[
            "shrincs-multisign",
            "--leaves",
            &file,
            &set,
            &format!("{seed}:shrincs"),
            "sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r:ed25519",
        ]);
        assert_eq!(multi["verify"], json!(true));
        assert_eq!(multi["leaves"]["used"][0]["counter"], 2);

        let channel = "5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3";
        let claim = ok(&[
            "shrincs-claim",
            "--leaves",
            &file,
            &seed,
            channel,
            "1000000",
        ]);
        assert_eq!(claim["verify"], json!(true));
        assert_eq!(claim["signature_len"], 596);
        assert_eq!(claim["leaves"]["used"][0]["counter"], 3);

        let inner = |from: &str, to: &str, seq: u32| {
            json!({"RawTransaction": {"TransactionType": "Payment", "Account": from,
                "Destination": to, "Amount": "1000", "Sequence": seq, "Fee": "0",
                "Flags": 0x4000_0000u32, "SigningPubKey": "", "NetworkID": 24100}})
        };
        let batch_json = json!({"TransactionType": "Batch", "Account": address, "Fee": "100",
            "Sequence": 6, "Flags": 0x0001_0000, "NetworkID": 24100,
            "RawTransactions": [inner(&address, "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", 7),
                inner(&address, "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", 8)]});
        let batch = ok(&[
            "shrincs-batch",
            "--leaves",
            &file,
            &seed,
            "shrincs",
            &batch_json.to_string(),
        ]);
        assert_eq!(batch["verify"], json!(true));
        assert_eq!(batch["leaves"]["used"][0]["counter"], 4);

        // Held by a signer: show says so, a signing command is refused.
        let held = LeafFile::open(&file, &hex::decode(text(&keys, "public_key")).unwrap()).unwrap();
        assert_eq!(
            ok(&["shrincs-leaves-show", &file])["held_by_a_signer"],
            json!(true)
        );
        assert!(call(&["shrincs-sign", "--leaves", &file, &seed, &pay]).is_err());
        drop(held);
        // A command that never signs with the file's key, a missing file, the
        // flags on another key type, a crash flag with no file: refused.
        assert!(call(&[
            "shrincs-claim",
            "--leaves",
            &file,
            "sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r",
            channel,
            "1"
        ])
        .is_err());
        let other = text(&ok(&["shrincs-keygen"]), "seed");
        assert!(call(&["shrincs-sign", "--leaves", &file, &other, &pay]).is_err());
        assert!(call(&[
            "shrincs-sign",
            "--leaves",
            &dir.join("none").display().to_string(),
            &seed,
            &pay
        ])
        .is_err());
        assert!(call(&["shrincs-sign", "--crash-after-reserve", &seed, &pay]).is_err());
        #[cfg(feature = "slhdsa")]
        assert!(call(&["slhdsa-keygen", "--leaves", &file]).is_err());
        assert_eq!(ok(&["shrincs-leaves-show", &file])["next"], 5);

        // The scan: an account_tx answer in binary mode and one in JSON, the
        // same transaction twice, a claim carrying its signature.
        let entry =
            |v: &Value| json!({"tx_blob": v["tx_blob"], "hash": v["hash"], "validated": true});
        let claim_tx = json!({"tx_json": {"TransactionType": "PaymentChannelClaim",
            "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Channel": channel,
            "Balance": "1000000", "Amount": "1000000", "Signature": claim["signature"],
            "PublicKey": claim["public_key"], "Fee": "12", "Sequence": 9},
            "hash": "11".repeat(32)});
        let pages = json!([
            {"result": {"transactions": [entry(&one), entry(&two), entry(&stateless)]}},
            {"result": {"transactions": [entry(&two), entry(&multi), entry(&batch), claim_tx]}},
        ]);
        let key = text(&keys, "public_key");
        let scan = ok(&["shrincs-scan", &key, &pages.to_string()]);
        assert_eq!(scan["counters_used"], json!([0, 1, 2, 3, 4]));
        // Binary entries with no hash (account_tx, API version 1): the ID is
        // hashed from the blob itself, whatever its numbering.
        let bare = json!([{"tx_blob": one["tx_blob"]}, {"tx_blob": two["tx_blob"]}]);
        let by_blob = ok(&["shrincs-scan", &key, &bare.to_string()]);
        assert_eq!(by_blob["counters_used"], json!([0, 1]));
        let hashes: Vec<Value> = by_blob["signatures"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["hash"].clone())
            .collect();
        assert_eq!(hashes, vec![one["hash"].clone(), two["hash"].clone()]);
        assert_eq!(scan["duplicates"], json!([]));
        assert_eq!(
            (scan["highest"].clone(), scan["next_safe"].clone()),
            (json!(4), json!(5))
        );
        assert_eq!(
            (scan["stateful"].clone(), scan["stateless"].clone()),
            (json!(5), json!(1))
        );
        assert_eq!(scan["transactions_read"], 6);
        let wheres: Vec<&str> = scan["signatures"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["where"].as_str().unwrap())
            .collect();
        // Signers go in account-ID order: the random key's place varies.
        assert!(wheres[3].starts_with("Signers["), "{wheres:?}");
        assert_eq!(
            [wheres[0], wheres[1], wheres[2], wheres[4], wheres[5]],
            [
                "TxnSignature",
                "TxnSignature",
                "TxnSignature",
                "TxnSignature",
                "Signature"
            ]
        );
        // The same leaf in two transactions is reported.
        let mut copy = claim_tx.clone();
        copy["hash"] = json!("22".repeat(32));
        let twice = ok(&["shrincs-scan", &key, &json!([claim_tx, copy]).to_string()]);
        assert_eq!(twice["duplicates"][0]["counter"], 3);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(not(all(feature = "mldsa65", feature = "slhdsa", feature = "shrincs")))]
    #[test]
    fn a_new_key_type_needs_its_feature() {
        #[cfg(not(feature = "mldsa65"))]
        assert!(call(&["mldsa65-keygen"]).is_err());
        #[cfg(not(feature = "slhdsa"))]
        assert!(call(&["slhdsa-keygen"]).is_err());
        #[cfg(not(feature = "shrincs"))]
        assert!(call(&["shrincs-keygen"]).is_err());
    }

    #[test]
    fn a_uov_salt_reproduces_the_signature() {
        let seed = text(&ok(&["uov-keygen"]), "seed");
        let keys = ok(&["uov-derive", &seed]);
        let address = text(&keys, "address");
        let pay = json!({"TransactionType": "Payment", "Account": address,
            "Destination": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Amount": "1000000", "Fee": "12",
            "Sequence": 5, "Flags": 0, "NetworkID": 24100})
        .to_string();
        let salt = "A0A1A2A3A4A5A6A7A8A9AAABACADAEAF";
        let a = ok(&["uov-sign", "--salt", salt, &seed, &pay]);
        let b = ok(&["uov-sign", "--salt", salt, &seed, &pay]);
        assert_eq!(
            a["tx_blob"], b["tx_blob"],
            "the same salt gives the same bytes"
        );
        assert_eq!(a["check_with_own_key"], "Valid");
        assert!(
            text(&a["tx_json"], "TxnSignature").ends_with(salt),
            "a signature ends in its salt"
        );
        assert_eq!(
            (a["salt_used"].clone(), a["salt_left"].clone()),
            (json!(16), json!(0))
        );
        let other = ok(&[
            "uov-sign",
            "--salt",
            "B0B1B2B3B4B5B6B7B8B9BABBBCBDBEBF",
            &seed,
            &pay,
        ]);
        assert_ne!(other["tx_blob"], a["tx_blob"]);
        assert_ne!(
            ok(&["uov-sign", &seed, &pay])["tx_blob"],
            a["tx_blob"],
            "without --salt, a fresh salt"
        );
        // A Signers entry and a PQKeySet proof (a) take it too.
        let m = ok(&["uov-msign", "--salt", salt, &seed, &pay]);
        assert_eq!(
            m["Signer"],
            ok(&["uov-msign", "--salt", salt, &seed, &pay])["Signer"]
        );
        assert!(text(&m["Signer"], "TxnSignature").ends_with(salt));
        let fields = json!({"Account": address, "Sequence": 5, "Fee": "46603", "Flags": 0,
            "NetworkID": 24100})
        .to_string();
        let p = ok(&["uov-pqkeyset-a", "--salt", salt, &seed, &fields]);
        assert_eq!(
            p["tx_blob"],
            ok(&["uov-pqkeyset-a", "--salt", salt, &seed, &fields])["tx_blob"]
        );
        assert_eq!(p["check_without_keys"], "Valid");
        // Refused: a salt that is not 16 bytes long, two salts' worth used by one, --salt elsewhere.
        assert!(call(&["uov-sign", "--salt", "A0A1", &seed, &pay]).is_err());
        let two = format!("{salt}{salt}");
        assert_eq!(
            ok(&["uov-sign", "--salt", &two, &seed, &pay])["salt_left"],
            json!(16)
        );
        assert!(call(&["uov-derive", "--salt", salt, &seed]).is_err());
    }

    #[test]
    fn claim_verify_checks_a_claim_signature_of_any_key_type() {
        let seed = text(&ok(&["uov-keygen"]), "seed");
        let channel = "5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3";
        let check = |signature: &str, public_key: &str, drops: &str| -> Value {
            ok(&["claim-verify", channel, drops, signature, public_key])["verify"].clone()
        };
        for key_type in ["secp256k1", "ed25519", "dilithium"] {
            let c = ok(&["channel-claim", &seed, key_type, channel, "1000000"]);
            let (signature, public_key) = (text(&c, "signature"), text(&c, "public_key"));
            assert_eq!(
                check(&signature, &public_key, "1000000"),
                json!(true),
                "{key_type}"
            );
            assert_eq!(
                check(&signature, &public_key, "1000001"),
                json!(false),
                "{key_type}: another amount"
            );
        }
        #[cfg(feature = "falcon")]
        {
            let f = text(&ok(&["falcon-keygen"]), "seed");
            let c = ok(&["falcon-claim", &f, channel, "3000000"]);
            let (signature, public_key) = (text(&c, "signature"), text(&c, "public_key"));
            assert_eq!(
                check(&signature, &public_key, "3000000"),
                json!(true),
                "falcon"
            );
            let mut flipped = signature.into_bytes();
            flipped[700] = if flipped[700] == b'0' { b'1' } else { b'0' };
            let flipped = String::from_utf8(flipped).expect("hex");
            assert_eq!(
                check(&flipped, &public_key, "3000000"),
                json!(false),
                "falcon, a byte changed"
            );
        }
    }

    /// A blob a validator list may sign: sequence, expiration and one validator.
    fn vl_blob(sequence: u64) -> String {
        json!({
            "sequence": sequence,
            "expiration": 1_000_000_000u64,
            "validators": [{"validation_public_key":
                "ED2677ABFFD1B33AC6FBC3062B71F1E8397C1505E1C42C64D11AD1B28FF73F4734"}],
        })
        .to_string()
    }

    /// `vl-sign` with master and signing key of type `key_type`, each from its own fresh
    /// family seed; the document, the answer and the manifest's fields.
    fn vl_sign(key_type: &str, sequence: u64) -> (Value, Value, Value) {
        let master = text(&ok(&["uov-keygen"]), "seed");
        let signing = text(&ok(&["uov-keygen"]), "seed");
        let answer = ok(&[
            "vl-sign",
            &master,
            key_type,
            &signing,
            key_type,
            "1",
            &vl_blob(sequence),
        ]);
        let manifest =
            xrpl_core::manifest::decode_manifest(&unbase64(&text(&answer["vl"], "manifest")))
                .expect("the manifest decodes");
        (answer["vl"].clone(), answer, manifest)
    }

    /// What every signed list must be, whatever its key type: the shape `validator-keys
    /// sign_list` writes (version 1), the publisher named as xrpld names it, a manifest that
    /// verifies, the blob as given, and a signature by the manifest's signing key over the
    /// raw blob bytes that a changed byte breaks (`ValidatorList::verify`,
    /// `ValidatorList.cpp:1620-1717` of xrpld 5f17c29).
    fn check_vl(key_type: &str, signature_len: Option<usize>) -> Value {
        use xrpl_core::crypto::verify_signing_data;
        let (vl, answer, manifest) = vl_sign(key_type, 10);
        let fields: Vec<&str> = vl
            .as_object()
            .expect("an object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            fields,
            ["blob", "manifest", "public_key", "signature", "version"],
            "{key_type}"
        );
        assert_eq!(vl["version"], json!(1), "{key_type}");
        let master = hex::decode(text(&manifest, "PublicKey")).expect("hex");
        let signing = hex::decode(text(&manifest, "SigningPubKey")).expect("hex");
        assert_eq!(
            text(&vl, "public_key"),
            hex::encode_upper(xrpl_core::manifest::manifest_key_name(&master)),
            "{key_type}: the publisher key is the manifest master's name"
        );
        assert_eq!(text(&answer, "publisher_key"), text(&vl, "public_key"));
        assert_eq!(manifest["Sequence"], json!(1), "{key_type}");
        let manifest_bytes = unbase64(&text(&vl, "manifest"));
        assert!(
            xrpl_core::manifest::verify_manifest(&manifest_bytes).expect("verifies"),
            "{key_type}: the manifest verifies"
        );
        let blob = unbase64(&text(&vl, "blob"));
        assert_eq!(
            serde_json::from_slice::<Value>(&blob).expect("JSON"),
            serde_json::from_str::<Value>(&vl_blob(10)).expect("JSON"),
            "{key_type}: the blob is the list given"
        );
        let signature = hex::decode(text(&vl, "signature")).expect("hex");
        if let Some(len) = signature_len {
            assert_eq!(signature.len(), len, "{key_type}: signature length");
        }
        assert!(
            verify_signing_data(&signing, &blob, &signature).expect("a key the SDK reads"),
            "{key_type}: the signing key signed the raw blob"
        );
        let mut changed = blob.clone();
        changed[blob.len() / 2] ^= 1;
        assert!(
            !verify_signing_data(&signing, &changed, &signature).unwrap_or(false),
            "{key_type}: a changed byte breaks it"
        );
        for (field, value) in [
            ("manifest_len", manifest_bytes.len()),
            ("blob_len", blob.len()),
            ("signature_len", signature.len()),
            (
                "publisher_key_len",
                xrpl_core::manifest::manifest_key_name(&master).len(),
            ),
        ] {
            assert_eq!(answer[field], json!(value), "{key_type}: {field}");
        }
        assert_eq!(answer["verify"], json!(true), "{key_type}");
        assert_eq!(answer["unchecked"], json!(false), "{key_type}");
        manifest
    }

    #[test]
    fn vl_sign_signs_a_validator_list_of_each_classic_and_pq_key_type() {
        let secp = check_vl("secp256k1", None);
        assert_eq!(text(&secp, "PublicKey").len(), 66);
        let ed = check_vl("ed25519", Some(64));
        assert!(text(&ed, "PublicKey").starts_with("ED"));
        let dilithium = check_vl("dilithium", Some(2420));
        assert_eq!(text(&dilithium, "PublicKey").len(), 2 * 1312);
        // A UOV publisher: its manifest holds both key forms, and the list names it by its F2
        // reference, as xrpld's [validator_list_keys] does.
        let uov = check_vl("uov", Some(135));
        let form = hex::decode(text(&uov, "PublicKey")).expect("hex");
        assert_eq!((form.len(), &form[..2]), (46_593, &[0xF0, 0x01][..]));
        let (vl, _, _) = vl_sign("uov", 11);
        let reference = text(&vl, "public_key");
        assert_eq!((reference.len(), &reference[..2]), (66, "F2"));
    }

    #[test]
    fn vl_sign_refuses_what_xrpld_would_not_read() {
        let master = text(&ok(&["uov-keygen"]), "seed");
        let signing = text(&ok(&["uov-keygen"]), "seed");
        let sign = |blob: &str, master_type: &str, signing_type: &str| {
            call(&[
                "vl-sign",
                &master,
                master_type,
                &signing,
                signing_type,
                "1",
                blob,
            ])
        };
        // A blob xrpld reads has a sequence, an expiration and a validators array.
        for blob in [
            json!({"expiration": 1_000_000_000u64, "validators": []}),
            json!({"sequence": 1, "validators": []}),
            json!({"sequence": 1, "expiration": 1_000_000_000u64}),
            json!({"sequence": -1, "expiration": 1_000_000_000u64, "validators": []}),
        ] {
            assert!(
                sign(&blob.to_string(), "ed25519", "ed25519").is_err(),
                "{blob}"
            );
        }
        // A UOV master signs only for a UOV signing key (manifestKeysEnabled).
        assert!(sign(&vl_blob(1), "uov", "secp256k1").is_err());
        // The same key twice is no manifest.
        assert!(call(&[
            "vl-sign",
            &master,
            "ed25519",
            &master,
            "ed25519",
            "1",
            &vl_blob(1)
        ])
        .is_err());
        // An expired list is signed (a drill needs one) and says so.
        let old = json!({"sequence": 2, "expiration": 1u64, "validators": []}).to_string();
        let answer = sign(&old, "ed25519", "ed25519").expect("signed");
        assert_eq!(answer["expired"], json!(true));
        assert_eq!(
            ok(&[
                "vl-sign",
                &master,
                "ed25519",
                &signing,
                "ed25519",
                "1",
                &vl_blob(1)
            ])["expired"],
            json!(false)
        );
    }

    #[cfg(all(feature = "falcon", feature = "slhdsa", feature = "shrincs"))]
    #[test]
    fn vl_sign_signs_with_falcon_slhdsa_and_shrincs() {
        let falcon = check_vl("falcon", Some(666));
        assert_eq!(text(&falcon, "PublicKey").len(), 2 * 897);
        let sphincs = check_vl("sphincs", Some(7856));
        assert!(text(&sphincs, "PublicKey").starts_with("F5"));
        // SHRINCS signs statelessly here: 5,777 bytes.
        let shrincs = check_vl("shrincs", Some(5777));
        assert!(text(&shrincs, "PublicKey").starts_with("F7"));
    }

    #[cfg(feature = "mldsa65")]
    #[test]
    fn vl_sign_makes_an_ml_dsa_65_list_only_when_told() {
        let master = text(&ok(&["uov-keygen"]), "seed");
        let signing = text(&ok(&["uov-keygen"]), "seed");
        let blob = vl_blob(1);
        let args: [&str; 7] = [
            "vl-sign",
            &master,
            "ml-dsa-65",
            &signing,
            "ml-dsa-65",
            "1",
            &blob,
        ];
        // No manifest names an ML-DSA-65 key (Manifest.cpp:74-86): the SDK refuses one...
        let refused = call(&args).expect_err("refused");
        assert!(refused.to_string().contains("ML-DSA-65"), "{refused}");
        // ...unless the drill asks for the document xrpld must refuse.
        let mut unchecked = args.to_vec();
        unchecked.push("--unchecked");
        let answer = ok(&unchecked);
        assert_eq!(answer["unchecked"], json!(true));
        assert!(text(&answer, "sdk_refused").contains("ML-DSA-65"));
        assert_eq!(answer["verify"], json!(false));
        let manifest = unbase64(&text(&answer["vl"], "manifest"));
        let fields = xrpl_core::manifest::decode_manifest(&manifest).expect("decodes");
        assert_eq!(text(&fields, "PublicKey").len(), 2 * 1952);
        assert_eq!(
            text(&answer["vl"], "public_key"),
            text(&fields, "PublicKey")
        );
        assert_eq!(answer["signature_len"], json!(3309));
    }

    #[test]
    fn a_private_network_that_runs_alphanet_code_under_its_own_id() {
        // The options first, then the command: a private network of xrpld built from AlphaNet's code.
        let on_net = |command: &[&str]| -> Value {
            let mut a = vec!["--profile", "alphanet", "--network-id", "24199"];
            a.extend_from_slice(command);
            ok(&a)
        };
        let seed = text(&ok(&["uov-keygen"]), "seed");
        let keys = ok(&["uov-derive", &seed]);
        let pay = json!({"TransactionType": "Payment", "Account": text(&keys, "address"),
            "Destination": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Amount": "1000000", "Fee": "10",
            "Sequence": 5, "NetworkID": 24199})
        .to_string();
        // Without the options the UOV commands are bound to AlphaNet's 24100 and refuse another ID.
        assert!(call(&["uov-sign", &seed, &pay]).is_err());
        let s = on_net(&["uov-sign", &seed, &pay]);
        assert_eq!(s["check_with_own_key"], "Valid");
        assert_eq!(text(&s, "signing_pub_key"), text(&keys, "reference"));
        let mine = Definitions::alphanet().clone().for_network(24199);
        let blob = hex::decode(text(&s, "tx_blob")).expect("hex");
        assert_eq!(
            mine.decode(&blob).expect("decodes")["NetworkID"],
            json!(24199)
        );
        // A PQKeySet under AlphaNet's numbers (242) for that network.
        let fields = json!({"Account": text(&keys, "address"), "Sequence": 5, "Fee": "46603",
            "Flags": 0, "NetworkID": 24199})
        .to_string();
        let p = on_net(&["uov-pqkeyset-a", &seed, &fields]);
        assert!(text(&p, "tx_blob").starts_with("1200F2"), "PQKeySet 242");
        assert_eq!(p["check_without_keys"], "Valid");
        // The SetManifest envelope carries that network's ID.
        let other = text(&ok(&["uov-keygen"]), "seed");
        let m = ok(&["uov-manifest", &seed, "uov", &other, "1"]);
        let e = on_net(&["uov-envelope", &text(&m, "manifest"), "100"]);
        assert_eq!(e["tx_json"]["NetworkID"], json!(24199));
        // Any other command too: a secp256k1 payment through sign-as.
        let g = on_net(&[
            "sign-as",
            "snoPBrXtMeMyMHUVTgbuqAfg1SUTb",
            "secp256k1",
            &pay,
        ]);
        assert!(text(&g, "tx_blob").starts_with("120000"));
        // An ID alone names no numbering; a bad profile, or develop with 24100, is refused.
        assert!(call(&["--network-id", "24199", "uov-keygen"]).is_err());
        assert!(call(&["--profile", "mainnet", "uov-keygen"]).is_err());
        assert!(call(&[
            "--profile",
            "develop",
            "--network-id",
            "24100",
            "uov-keygen"
        ])
        .is_err());
        #[cfg(feature = "falcon")]
        {
            let f = text(&ok(&["falcon-keygen"]), "seed");
            let address = text(&ok(&["falcon-derive", &f]), "address");
            let fpay = pay.replace(&text(&keys, "address"), &address);
            let fs = on_net(&["falcon-sign", &f, &fpay]);
            assert_eq!(fs["numbering"], "alphanet");
            assert_eq!(fs["verify"], json!(true));
        }
    }

    /// `cosign`: every key type signs as a transaction's sponsor, as a loan's
    /// counterparty and for an account of a Batch, alone and in a signer list, and the library accepts it; the sender's
    /// signature after it does not disturb it, and a changed field breaks it.
    #[test]
    fn escrow_key_signs_for_one_escrow() {
        use xrpl_core::crypto::escrow_key::verify;
        let (seed, owner) = (
            "snoPBrXtMeMyMHUVTgbuqAfg1SUTb",
            "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
        );
        for kt in ["secp256k1", "ed25519", "dilithium"] {
            let e = ok(&["escrow-key", seed, kt, "24199", owner, "7"]);
            let (c, f) = (text(&e, "condition"), text(&e, "fulfillment"));
            assert!(verify(24_199, owner, 7, &c, &f).unwrap(), "{kt}");
            assert!(!verify(24_199, owner, 8, &c, &f).unwrap(), "{kt}");
        }
        assert!(call(&["escrow-key", seed, "uov", "24199", owner, "7"]).is_err());
    }

    #[test]
    fn cosign_signs_in_both_places_with_every_key_type() {
        use xrpl_core::transaction::loan::{verify_counterparty_signature, SigningRules};
        use xrpl_core::transaction::sponsor::verify_sponsor_signature;
        let sender = "snoPBrXtMeMyMHUVTgbuqAfg1SUTb";
        let keys = ok(&["keys-as", sender, "secp256k1"]);
        let seed = "sp5fghtJtpUorTwvof1NpDXAzNwf5";
        let mut types = vec!["secp256k1", "ed25519", "dilithium"];
        types.extend(cfg!(feature = "falcon").then_some("falcon"));
        types.extend(cfg!(feature = "mldsa65").then_some("ml-dsa-65"));
        types.extend(cfg!(feature = "slhdsa").then_some("sphincs"));
        types.extend(cfg!(feature = "shrincs").then_some("shrincs"));
        for kt in types {
            let other = text(&ok(&["keys-as", seed, kt]), "address");
            let base = json!({"Account": text(&keys, "address"), "Fee": "100", "Sequence": 3,
                "SigningPubKey": text(&keys, "public_key")});
            let sponsored = merged(
                base.clone(),
                &json!({"TransactionType": "AccountSet",
                "Sponsor": other, "SponsorFlags": 1}),
            );
            let loan = merged(
                base,
                &json!({"TransactionType": "LoanSet", "Counterparty": other,
                "LoanBrokerID": "AB".repeat(32), "PrincipalRequested": "1000"}),
            );
            let by = format!("{seed}:{kt}:key");
            for multi in [false, true] {
                for (place, tx) in [("sponsor", &sponsored), ("counterparty", &loan)] {
                    let mut line = vec!["cosign", place];
                    let tx = tx.to_string();
                    line.push(&tx);
                    line.extend(multi.then_some("--multi"));
                    line.push(&by);
                    let cosigned = ok(&line)["tx_json"].clone();
                    let signed = ok(&["sign-as", sender, "secp256k1", &cosigned.to_string()])
                        ["tx_json"]
                        .clone();
                    let valid = |tx: &Value| {
                        let rules = SigningRules::Current;
                        if place == "sponsor" {
                            verify_sponsor_signature(tx, rules).unwrap()
                        } else {
                            verify_counterparty_signature(tx, rules).unwrap()
                        }
                    };
                    assert!(valid(&signed), "{kt} {place} multi {multi}");
                    let changed = merged(signed, &json!({"Fee": "101"}));
                    assert!(!valid(&changed), "{kt} {place} multi {multi}: another fee");
                }
            }
        }
        // The three key types every build has, in one list, for an account of a Batch.
        let member = text(&ok(&["keys-as", seed, "ed25519"]), "address");
        let inner = |account: &str, sequence: u32| {
            json!({"RawTransaction": {"TransactionType": "AccountSet", "Account": account, "Fee": "0",
                "Sequence": sequence, "Flags": 0x4000_0000, "SigningPubKey": ""}})
        };
        let batch =
            json!({"TransactionType": "Batch", "Account": text(&keys, "address"), "Fee": "100",
            "Sequence": 3, "Flags": 0x0001_0000,
            "RawTransactions": [inner(&text(&keys, "address"), 4), inner(&member, 9)]})
            .to_string();
        let by = ["secp256k1", "ed25519", "dilithium"].map(|kt| format!("{seed}:{kt}:key"));
        let place = format!("batch:{member}");
        for list in [&by[..], &by[2..]] {
            let mut line = vec!["cosign", &place, &batch, "--multi"];
            line.extend(list.iter().map(String::as_str));
            let cosigned = ok(&line)["tx_json"].clone();
            assert!(xrpl_core::transaction::batch::verify_batch_signers(&cosigned).unwrap());
            let signers = &cosigned["BatchSigners"][0]["BatchSigner"]["Signers"];
            assert_eq!(signers.as_array().unwrap().len(), list.len());
        }
        let tx = json!({"TransactionType": "AccountSet"}).to_string();
        for bad in [
            &["cosign", "borrower", &tx, "s:x:key"][..],
            &["cosign", "sponsor", &tx],
            &["cosign", "sponsor", &tx, "s"],
        ] {
            assert!(call(bad).is_err(), "{bad:?}");
        }
    }

    /// `cosign counterparty` on the eight types besides `LoanSet` that take a
    /// `CounterpartySignature` on AlphaNet: signed as the library signs a `LoanSet`'s (the same
    /// bytes for the same transaction), alone and in a list, over the transaction's own fields.
    #[test]
    fn cosign_signs_alphanets_other_counterparties() {
        use xrpl_core::crypto::SigningKey;
        use xrpl_core::transaction::loan::{self, SigningRules};
        let sender = "snoPBrXtMeMyMHUVTgbuqAfg1SUTb";
        let keys = ok(&["keys-as", sender, "secp256k1"]);
        let seeds = [
            "sp5fghtJtpUorTwvof1NpDXAzNwf5",
            "sEdTM1uX8pu2do5XvTnutH6HsouMaM2",
        ];
        let base = json!({"Account": text(&keys, "address"), "Fee": "100", "Sequence": 3,
            "SigningPubKey": text(&keys, "public_key")});
        let signers = || -> Vec<(String, Box<dyn SigningKey>)> {
            [(seeds[0], "secp256k1"), (seeds[1], "ed25519")]
                .map(|(seed, kt)| {
                    let k = super::typed_keys(seed, kt).unwrap();
                    (k.classic_address(), Box::new(k) as Box<dyn SigningKey>)
                })
                .into()
        };
        let loan = merged(
            base.clone(),
            &json!({"TransactionType": "LoanSet", "LoanBrokerID": "AB".repeat(32),
                "PrincipalRequested": "1000"}),
        );
        let rules = SigningRules::Current;
        for (account, key) in signers() {
            let ours = super::countersign(&loan, &[(account, key)], false).unwrap();
            let one = &signers()
                .into_iter()
                .find(|(_, k)| {
                    ours["CounterpartySignature"]["SigningPubKey"]
                        == json!(hex::encode_upper(k.public_key()))
                })
                .unwrap()
                .1;
            assert_eq!(
                ours,
                loan::sign_as_counterparty(&loan, &**one, rules).unwrap()
            );
        }
        let mut theirs = loan.clone();
        let list = signers()
            .iter()
            .map(|(a, k)| loan::sign_for_counterparty(&loan, a, &**k, rules).unwrap())
            .collect();
        loan::add_counterparty_signers(&mut theirs, list).unwrap();
        assert_eq!(super::countersign(&loan, &signers(), true).unwrap(), theirs);

        let id = "AB".repeat(32);
        let who = text(&ok(&["keys-as", seeds[1], "ed25519"]), "address");
        for (kind, fields) in [
            ("DelegateSet", json!({"Authorize": who, "Permissions": []})),
            ("FirewallDelete", json!({"FirewallID": id})),
            (
                "FirewallLimitSet",
                json!({"Asset": {"currency": "XRP"}, "LimitAmount": "5", "Period": 3600}),
            ),
            ("FirewallSet", json!({"FirewallID": id, "MaxFee": "5"})),
            ("LoanTransfer", json!({"LoanID": id, "LoanBrokerID": id})),
            ("SetRegularKey", json!({"RegularKey": who})),
            ("SignerListSet", json!({"SignerQuorum": 0})),
            (
                "WithdrawPreauth",
                json!({"FirewallID": id, "Authorize": who}),
            ),
        ] {
            let more = json!({"TransactionType": kind, "NetworkID": 24100});
            let tx = merged(merged(base.clone(), &fields), &more).to_string();
            let by = [
                format!("{}:secp256k1:key", seeds[0]),
                format!("{}:ed25519:key", seeds[1]),
            ];
            let one = ok(&["cosign", "counterparty", &tx, &by[0]])["tx_json"].clone();
            assert!(
                one["CounterpartySignature"]["TxnSignature"].is_string(),
                "{kind}"
            );
            let two = ok(&["cosign", "counterparty", &tx, "--multi", &by[0], &by[1]]);
            let list = two["tx_json"]["CounterpartySignature"]["Signers"].as_array();
            assert_eq!(list.map(Vec::len), Some(2), "{kind}");
            let signed = ok(&["sign-as", sender, "secp256k1", &one.to_string()]);
            assert!(signed["tx_blob"].is_string(), "{kind}");
        }
        let pay = merged(
            base,
            &json!({"TransactionType": "Payment", "Destination": who, "Amount": "1"}),
        );
        let refused = call(&[
            "cosign",
            "counterparty",
            &pay.to_string(),
            &format!("{}:secp256k1:key", seeds[0]),
        ]);
        assert!(refused.is_err(), "a Payment takes none");
        let unready =
            json!({"TransactionType": "FirewallDelete", "FirewallID": id, "NetworkID": 24100});
        let refused = call(&[
            "cosign",
            "counterparty",
            &unready.to_string(),
            &format!("{}:secp256k1:key", seeds[0]),
        ]);
        assert!(refused.is_err(), "the fields it covers are not set yet");
    }

    /// The `lattice-*` commands (the `lattice` feature): each one proves with
    /// the SDK's prover, builds and signs the transaction, and the blob it
    /// prints decodes to a transaction xrpld's preflight takes, whose proof
    /// verifies under the context and statement xrpld builds. The lattice
    /// secrets come from 0600 files here (the drill gives them on standard
    /// input), and no answer carries them.
    #[cfg(all(feature = "lattice", unix))]
    mod lattice {
        use super::{call, ok, text};
        use serde_json::{json, Value};
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        use std::path::PathBuf;
        use std::sync::atomic::{AtomicU32, Ordering};
        use xrpl_core::address::decode_account_id;
        use xrpl_core::codec::decode_transaction_binary;
        use xrpl_core::codec::definitions::Definitions;
        use xrpl_core::lattice::keys::{encrypt, SecretKey};
        use xrpl_core::lattice::wire::{self, amount_message, Ciphertext, PublicKey};
        use xrpl_core::lattice::{context, verify};
        use xrpl_core::transaction::models::lattice::LatticeTx;

        static FILES: AtomicU32 = AtomicU32::new(0);

        /// A lattice secret in a 0600 file, removed when dropped. Test keys:
        /// the seed is `[tag; 32]`.
        struct Secret {
            path: PathBuf,
            hex: String,
            key: SecretKey,
        }

        impl Drop for Secret {
            fn drop(&mut self) {
                let _ = std::fs::remove_file(&self.path);
            }
        }

        impl Secret {
            fn new(tag: u8) -> Self {
                let seed = [tag; 32];
                let path = std::env::temp_dir().join(format!(
                    "pq-referee-lattice-{}-{}.hex",
                    std::process::id(),
                    FILES.fetch_add(1, Ordering::Relaxed)
                ));
                let mut f = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&path)
                    .unwrap();
                f.write_all(hex::encode(seed).as_bytes()).unwrap();
                Secret {
                    path,
                    hex: hex::encode(seed),
                    key: SecretKey::from_seed(&seed),
                }
            }

            fn file(&self) -> String {
                self.path.to_string_lossy().into_owned()
            }

            fn pk(&self) -> PublicKey {
                self.key.public_key()
            }

            fn pk_hex(&self) -> String {
                hex::encode_upper(self.pk().encode())
            }
        }

        /// A secp256k1 account: its seed and address.
        fn account() -> (String, String) {
            let seed = text(&ok(&["uov-keygen"]), "seed");
            let address = text(&ok(&["keys-as", &seed, "secp256k1"]), "address");
            (seed, address)
        }

        fn issuance(issuer: &str) -> String {
            format!(
                "{:08X}{}",
                5,
                hex::encode_upper(decode_account_id(issuer).unwrap())
            )
        }

        fn iss_bytes(iss: &str) -> [u8; 24] {
            hex::decode(iss).unwrap().try_into().unwrap()
        }

        fn id(address: &str) -> [u8; 20] {
            decode_account_id(address).unwrap()
        }

        /// The zero balance plus one fresh encryption to `pk` of each amount.
        fn balance(pk: &PublicKey, amounts: &[u32], salt: u8) -> Ciphertext {
            let mut ct = wire::zero_balance();
            for (i, &a) in amounts.iter().enumerate() {
                let coins = [salt ^ u8::try_from(i).unwrap(); 32];
                let enc = encrypt(&[pk], &amount_message(a), &coins).unwrap();
                ct = wire::add(&ct, &wire::part_of(&enc, 0).unwrap());
            }
            ct
        }

        fn h(ct: &Ciphertext) -> String {
            hex::encode_upper(ct.encode())
        }

        fn tx(kind: &str, account: &str, iss: &str, sequence: u32, more: &Value) -> String {
            let mut t = json!({"TransactionType": kind, "Account": account,
                "MPTokenIssuanceID": iss, "Sequence": sequence, "Flags": 0,
                "NetworkID": 24100, "LastLedgerSequence": 99});
            for (k, v) in more.as_object().unwrap() {
                t[k] = v.clone();
            }
            t.to_string()
        }

        /// The blob decoded under AlphaNet's numbering, read strictly as a
        /// lattice transaction and checked as xrpld's preflight checks it.
        fn decoded(answer: &Value) -> Value {
            let blob = hex::decode(text(answer, "tx_blob")).unwrap();
            let v = Definitions::alphanet()
                .scope(|| decode_transaction_binary(&blob))
                .unwrap();
            let typed = LatticeTx::from_value(v.clone()).unwrap();
            typed.validate().unwrap();
            assert_eq!(v, answer["tx_json"], "the blob is the JSON printed");
            v
        }

        fn field(v: &Value, name: &str) -> Vec<u8> {
            hex::decode(v[name].as_str().unwrap_or_else(|| panic!("no {name}"))).unwrap()
        }

        /// Nothing secret in an answer.
        fn clean(answer: &Value, secrets: &[&Secret]) {
            let all = answer.to_string().to_ascii_lowercase();
            for s in secrets {
                assert!(!all.contains(&s.hex), "an answer holds a lattice secret");
            }
        }

        #[test]
        fn lattice_keys_issuer_key_and_converts_verify() {
            let (seed, issuer) = account();
            let (hseed, holder) = account();
            let iss = issuance(&issuer);
            let si = Secret::new(1);
            let sa = Secret::new(2);
            // keygen: the public key of the secret, nothing else.
            let k = ok(&["lattice-keygen", "--lattice-secret-file", &si.file()]);
            assert_eq!(text(&k, "public_key"), si.pk_hex());
            assert_eq!(k["public_key_len"], json!(8800));
            clean(&k, &[&si]);
            // IssuanceSet with the issuer's key and its register proof, 10 base fees.
            let a = ok(&[
                "lattice-issuer-key",
                &seed,
                "secp256k1",
                &tx("MPTokenIssuanceSet", &issuer, &iss, 7, &json!({})),
                "--lattice-secret-file",
                &si.file(),
            ]);
            clean(&a, &[&si]);
            let v = decoded(&a);
            assert_eq!(v["Fee"], json!("100"));
            assert_eq!(text(&v, "IssuerEncryptionKey"), si.pk_hex());
            let ctx = context::issuance_set(&id(&issuer), &iss_bytes(&iss), 7);
            assert!(verify::register(&field(&v, "ZKProof"), &ctx, &si.pk()));
            assert_eq!(a["lattice"]["relation"], json!("register"));
            assert_eq!(a["lattice"]["context"], json!(hex::encode_upper(ctx)));
            assert_eq!(a["lattice"]["context_is_the_transactions"], json!(true));
            assert!(a["lattice"]["prove_ms"].as_f64().unwrap() > 0.0);
            // A Convert with the holder's key: the register proof under Convert's context.
            let c = ok(&[
                "lattice-convert",
                &hseed,
                "secp256k1",
                &tx(
                    "ConfidentialMPTConvert",
                    &holder,
                    &iss,
                    3,
                    &json!({"MPTAmount": "100"}),
                ),
                "--with-key",
                "--lattice-secret-file",
                &sa.file(),
            ]);
            clean(&c, &[&sa]);
            let v = decoded(&c);
            assert_eq!(v["Fee"], json!("100"));
            assert_eq!(text(&v, "HolderEncryptionKey"), sa.pk_hex());
            let ctx = context::convert(&id(&holder), &iss_bytes(&iss), 3);
            assert!(verify::register(&field(&v, "ZKProof"), &ctx, &sa.pk()));
            // Under another context (here the next sequence's), the proof is that context's.
            let other = context::convert(&id(&holder), &iss_bytes(&iss), 4);
            let f = ok(&[
                "lattice-convert",
                &hseed,
                "secp256k1",
                &tx(
                    "ConfidentialMPTConvert",
                    &holder,
                    &iss,
                    3,
                    &json!({"MPTAmount": "100"}),
                ),
                "--with-key",
                "--context",
                &hex::encode_upper(other),
                "--lattice-secret-file",
                &sa.file(),
            ]);
            assert_eq!(f["lattice"]["context_is_the_transactions"], json!(false));
            let v = decoded(&f);
            assert!(verify::register(&field(&v, "ZKProof"), &other, &sa.pk()));
            assert!(!verify::register(&field(&v, "ZKProof"), &ctx, &sa.pk()));
            // A Convert without a key and a plain merge: no proof, no secret needed, 10 base fees.
            for (kind, more) in [
                ("ConfidentialMPTConvert", json!({"MPTAmount": "0"})),
                ("ConfidentialMPTMergeInbox", json!({})),
            ] {
                let cmd = if kind.ends_with("Convert") {
                    "lattice-convert"
                } else {
                    "lattice-merge"
                };
                let p = ok(&[cmd, &hseed, "secp256k1", &tx(kind, &holder, &iss, 9, &more)]);
                let v = decoded(&p);
                assert_eq!(v["Fee"], json!("100"));
                assert!(v.get("ZKProof").is_none());
            }
        }

        /// The ledger entries the proving commands read.
        fn mptoken(account: &str, iss: &str, fields: &Value) -> String {
            let mut e = json!({"LedgerEntryType": "MPToken", "Account": account,
                "MPTokenIssuanceID": iss, "Flags": 0});
            for (k, v) in fields.as_object().unwrap() {
                e[k] = v.clone();
            }
            e.to_string()
        }

        #[test]
        fn lattice_send_refresh_convert_back_and_clawback_verify() {
            let (iseed, issuer) = account();
            let (aseed, alice) = account();
            let (_, bob) = account();
            let iss = issuance(&issuer);
            let (si, sa, sb) = (Secret::new(11), Secret::new(12), Secret::new(13));
            // Alice: a balance of 100 + 50 (two adds), version 3, an inbox of 7.
            let spending = balance(&sa.pk(), &[100, 50], 1);
            let inbox = {
                let enc = encrypt(&[&sa.pk()], &amount_message(7), &[9; 32]).unwrap();
                wire::part_of(&enc, 0).unwrap()
            };
            let mirror = balance(&si.pk(), &[150], 2);
            let a_entry = mptoken(
                &alice,
                &iss,
                &json!({
                "HolderEncryptionKey": sa.pk_hex(), "ConfidentialBalanceSpending": h(&spending),
                "ConfidentialBalanceInbox": h(&inbox), "IssuerEncryptedBalance": h(&mirror),
                "ConfidentialBalanceVersion": 3, "ConfidentialAdds": 3}),
            );
            let b_entry = mptoken(&bob, &iss, &json!({"HolderEncryptionKey": sb.pk_hex()}));
            let issuance_entry = json!({"LedgerEntryType": "MPTokenIssuance", "Issuer": issuer,
                "IssuerEncryptionKey": si.pk_hex()})
            .to_string();
            let (ia, ib) = (iss_bytes(&iss), id(&bob));
            // Send 30 to Bob: three parts, 35 base fees; the destination's part is 30 to Bob.
            let s = ok(&[
                "lattice-send",
                &aseed,
                "secp256k1",
                &tx(
                    "ConfidentialMPTSend",
                    &alice,
                    &iss,
                    21,
                    &json!({"Destination": bob}),
                ),
                "30",
                &a_entry,
                &b_entry,
                &issuance_entry,
                "--lattice-secret-file",
                &sa.file(),
            ]);
            clean(&s, &[&sa]);
            let v = decoded(&s);
            assert_eq!(v["Fee"], json!("350"));
            let mut joined = field(&v, "SenderEncryptedAmount");
            joined.extend(field(&v, "DestinationEncryptedAmount"));
            joined.extend(field(&v, "IssuerEncryptedAmount"));
            let enc = wire::decode_encryption(&joined, 3).unwrap();
            let ctx = context::send(&id(&alice), &ia, 21, &ib, 3);
            assert!(verify::send(
                &field(&v, "ZKProof"),
                &ctx,
                &sa.pk(),
                &sb.pk(),
                &si.pk(),
                &spending,
                &enc
            ));
            let to_bob = sb.key.decrypt(&wire::part_of(&enc, 1).unwrap());
            assert_eq!(to_bob.transfer_value(), 30);
            // More than the balance: the prover refuses, and says so.
            let over = call(&[
                "lattice-send",
                &aseed,
                "secp256k1",
                &tx(
                    "ConfidentialMPTSend",
                    &alice,
                    &iss,
                    21,
                    &json!({"Destination": bob}),
                ),
                "151",
                &a_entry,
                &b_entry,
                &issuance_entry,
                "--lattice-secret-file",
                &sa.file(),
            ]);
            assert!(over.unwrap_err().to_string().contains("the prover refused"));
            // ... and --unproved gives the parts of that amount alone, for a drill's forgery.
            let u = ok(&[
                "lattice-send",
                &aseed,
                "secp256k1",
                &tx(
                    "ConfidentialMPTSend",
                    &alice,
                    &iss,
                    21,
                    &json!({"Destination": bob}),
                ),
                "10000",
                &a_entry,
                &b_entry,
                &issuance_entry,
                "--unproved",
            ]);
            assert!(u.get("tx_blob").is_none() && u.get("ZKProof").is_none());
            let dest = wire::decode_poly(&field(&u, "DestinationEncryptedAmount")).unwrap();
            let sender = wire::decode_ciphertext(&field(&u, "SenderEncryptedAmount")).unwrap();
            let to_bob = sb.key.decrypt(&Ciphertext {
                u: sender.u,
                v: dest,
            });
            assert_eq!(to_bob.transfer_value(), 10_000);
            // A refresh of spending + inbox (157), to Alice and the issuer, 35 base fees.
            let r = ok(&[
                "lattice-refresh",
                &aseed,
                "secp256k1",
                &tx("ConfidentialMPTMergeInbox", &alice, &iss, 22, &json!({})),
                &a_entry,
                &issuance_entry,
                "--lattice-secret-file",
                &sa.file(),
            ]);
            clean(&r, &[&sa]);
            let v = decoded(&r);
            assert_eq!(v["Fee"], json!("350"));
            let mut joined = field(&v, "HolderEncryptedAmount");
            joined.extend(field(&v, "IssuerEncryptedAmount"));
            let enc = wire::decode_encryption(&joined, 2).unwrap();
            let ctx = context::merge_inbox(&id(&alice), &ia, 22, 3);
            let total = wire::add(&spending, &inbox);
            assert!(verify::refresh(
                &field(&v, "ZKProof"),
                &ctx,
                &sa.pk(),
                &si.pk(),
                &total,
                &enc
            ));
            assert_eq!(
                sa.key
                    .decrypt(&wire::part_of(&enc, 0).unwrap())
                    .balance_value(),
                157
            );
            // ConvertBack 20 of the spending (150), 35 base fees.
            let b = ok(&[
                "lattice-convert-back",
                &aseed,
                "secp256k1",
                &tx(
                    "ConfidentialMPTConvertBack",
                    &alice,
                    &iss,
                    23,
                    &json!({"MPTAmount": "20"}),
                ),
                &a_entry,
                "--lattice-secret-file",
                &sa.file(),
            ]);
            clean(&b, &[&sa]);
            let v = decoded(&b);
            assert_eq!(v["Fee"], json!("350"));
            let ctx = context::convert_back(&id(&alice), &ia, 23, 3);
            assert!(verify::convert_back(
                &field(&v, "ZKProof"),
                &ctx,
                &sa.pk(),
                &spending,
                20
            ));
            assert!(call(&[
                "lattice-convert-back",
                &aseed,
                "secp256k1",
                &tx(
                    "ConfidentialMPTConvertBack",
                    &alice,
                    &iss,
                    23,
                    &json!({"MPTAmount": "151"})
                ),
                &a_entry,
                "--lattice-secret-file",
                &sa.file(),
            ])
            .is_err());
            // The issuer's Clawback of Alice's mirror (150): MPTAmount is the message's value,
            // ZKProof the proof and the 64 message bytes.
            let c = ok(&[
                "lattice-clawback",
                &iseed,
                "secp256k1",
                &tx(
                    "ConfidentialMPTClawback",
                    &issuer,
                    &iss,
                    8,
                    &json!({"Holder": alice}),
                ),
                &a_entry,
                "--lattice-secret-file",
                &si.file(),
            ]);
            clean(&c, &[&si]);
            let v = decoded(&c);
            assert_eq!(v["Fee"], json!("350"));
            assert_eq!(v["MPTAmount"], json!("150"));
            let zk = field(&v, "ZKProof");
            let (proof, message) = zk.split_at(zk.len() - 64);
            let message = wire::decode_message(message).unwrap();
            let ctx = context::clawback(&id(&issuer), &ia, 8, &id(&alice));
            assert!(verify::clawback(proof, &ctx, &si.pk(), &mirror, &message));
        }

        #[test]
        fn lattice_secrets_stay_in_private_files_or_on_standard_input() {
            let dir = std::env::temp_dir();
            let fresh = dir.join(format!("pq-referee-lattice-new-{}.hex", std::process::id()));
            let _ = std::fs::remove_file(&fresh);
            let k = ok(&[
                "lattice-keygen",
                "--new-secret-file",
                &fresh.to_string_lossy(),
            ]);
            let mode = std::fs::metadata(&fresh).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "a new secret file is 0600");
            let written = std::fs::read_to_string(&fresh).unwrap();
            assert!(!k.to_string().to_ascii_lowercase().contains(written.trim()));
            let again = ok(&[
                "lattice-keygen",
                "--lattice-secret-file",
                &fresh.to_string_lossy(),
            ]);
            assert_eq!(again["public_key"], k["public_key"]);
            // An existing file is never overwritten; a file others can read is refused.
            assert!(call(&[
                "lattice-keygen",
                "--new-secret-file",
                &fresh.to_string_lossy()
            ])
            .is_err());
            std::fs::set_permissions(&fresh, std::fs::Permissions::from_mode(0o644)).unwrap();
            let open = call(&[
                "lattice-keygen",
                "--lattice-secret-file",
                &fresh.to_string_lossy(),
            ]);
            assert!(open.unwrap_err().to_string().contains("0600"));
            std::fs::remove_file(&fresh).unwrap();
        }
    }

    /// The passkey commands (the `passkey` feature): P-256 keys in the plain form and the
    /// WebAuthn assertion form, against what xrpld 5f17c29 makes and judges.
    #[cfg(feature = "passkey")]
    mod passkey {
        use super::{call, text, Result};
        use serde_json::{json, Value};
        use sha2::{Digest, Sha256};

        /// A private network that runs AlphaNet's code, as the lab's drills do.
        const NET: [&str; 4] = ["--profile", "alphanet", "--network-id", "24199"];

        // xrpld 5f17c29's P-256 key of a seed, computed apart from the SDK with OpenSSL
        // (python3 `cryptography`) as SecretKey.cpp builds it: the seed's secp256k1 root key
        // (the first SHA-512Half(seed ‖ n) that is a secp256k1 secret) is the P-256 scalar,
        // and the key is F6 ‖ x ‖ y.
        const SEED: &str = "sp5fghtJtpUorTwvof1NpDXAzNwf5";
        const SEED_KEY: &str = "F674913F01155C6CCE4EF87B7C417E72FB6573D932B06679ED8BD239E5717CB6A571FDC842B41DA0BF0E795C95F6FFF7CACE96B7898DD09BA4AA28A8117C9FFDAC";
        const SEED_ADDRESS: &str = "rGSJbSAezfYFDRKcWM9zPiVVkLa7UpEaqP";
        const GENESIS: &str = "snoPBrXtMeMyMHUVTgbuqAfg1SUTb";
        const GENESIS_KEY: &str = "F6DE984FAFCAD62B31B8CB37DC801E6064B9BF9849038A577840A85D9C6A26A60AFA2C43C750ED5EC916AB9507F26D00BEE2787684561E7E70161E0166D3DC8769";
        const GENESIS_ADDRESS: &str = "rGkj5Vpcb5ZjLJPrgoLsF3qeWE81312NPK";
        /// The same seed's secp256k1 account: xrpld's genesis account.
        const GENESIS_SECP: &str = "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh";

        // Transactions of the lab's 12-14 passkey drill
        // (privnet/drill-transactions-2026-12-14-passkey-on.json), signed by its driver's
        // OpenSSL P-256 keys and judged by xrpld 5f17c29 with Passkey on: P1 (plain) and P2
        // (passkey) applied; F1 (another transaction's challenge), F2 (type
        // "webauthn.create"), F6 (another key's assertion) and F7 (P2's assertion with S
        // high) refused, invalidTransaction; X1 (P2 with a TxnSignature beside its
        // PasskeySignature) temMALFORMED; J1 (text after the clientDataJSON object) and J3 (a
        // challenge in base64's standard alphabet, padded) applied.
        const P1: &str = "1200002100005E8722000000002400000006201B000000156140000000004C4B406840000000000000147341F6776BAD36C65AD413CF176862567EFEEFDF788947CCD43400EB8312D6E2E3A42BAAF02E793D2AAFEAC357D8F19BB442F51B685C6BABD074F7589C06C7E48F65A274463044022002404875C8F9B1030459352A4EC842DD3600423312B40BFF0A33CEAEEAADF3EC02201DD949BDEE055722BE445A334B86812BF899F7CF124CAE9D99FB44F4F7533AF581146BBACF18BF9A4ACFE2E58581DD124BADA91C171B83141E5E8D1791A7BA1DD20C41A5F3761DAF7B386499";
        const P2: &str = "1200002100005E8722000000002400000007201B000000166140000000004C4B406840000000000000147341F6776BAD36C65AD413CF176862567EFEEFDF788947CCD43400EB8312D6E2E3A42BAAF02E793D2AAFEAC357D8F19BB442F51B685C6BABD074F7589C06C7E48F65A281146BBACF18BF9A4ACFE2E58581DD124BADA91C171B83141E5E8D1791A7BA1DD20C41A5F3761DAF7B386499E0FE764630440220190EF1EFEE94A31540E85B83F2560EAC65494A7C387BA8D7E3C5339051B4D05702201870372998713C159B9D0DCCD3F59937834D574C51CCCE749CA04D9427135E6A70FCC16D7B2274797065223A22776562617574686E2E676574222C226368616C6C656E6765223A2255315259414249414143454141463648496741414141416B414141414279416241414141466D4641414141414145784C51476841414141414141414146484E42396E647272546247577451547A78646F596C5A2D5F755F6665496C487A4E5130414F754445746269343651727176417565543071722D724456396A786D3752433952746F5847757230485433574A7747782D53505A614B42464775367A78695F6D6B72503475574667643053533632704842636267785165586F30586B6165364864494D5161587A64683276657A686B6D51222C226F726967696E223A2268747470733A2F2F77616C6C65742E6578616D706C65222C2263726F73734F726967696E223A66616C73657D70FD25F34F7FB99D0C0E35E4DCD9E337700BBC66BBC64EAD5E3F674968FEAC21034455050000000170FE10A817BAE6BDD3B16ED055FF55AB4B95ABE1";
        const F1: &str = "1200002100005E8722000000002400000007201B000000166140000000004C4B406840000000000000147341F6776BAD36C65AD413CF176862567EFEEFDF788947CCD43400EB8312D6E2E3A42BAAF02E793D2AAFEAC357D8F19BB442F51B685C6BABD074F7589C06C7E48F65A281146BBACF18BF9A4ACFE2E58581DD124BADA91C171B83141E5E8D1791A7BA1DD20C41A5F3761DAF7B386499E0FE7647304502210096A36A4DE4A7248BE9C24A1EE258A27B4C3B27BFDABD0AB89A501C9C9E676FE102202103BA763C428C5314253BCBDC3DE418123143FA2520750DF7CD489698CFBD0A70FCC16D7B2274797065223A22776562617574686E2E676574222C226368616C6C656E6765223A2255315259414249414143454141463648496741414141416B414141414279416241414141466D4641414141414146754E67476841414141414141414146484E42396E647272546247577451547A78646F596C5A2D5F755F6665496C487A4E5130414F754445746269343651727176417565543071722D724456396A786D3752433952746F5847757230485433574A7747782D53505A614B42464775367A78695F6D6B72503475574667643053533632704842636267785165586F30586B6165364864494D5161587A64683276657A686B6D51222C226F726967696E223A2268747470733A2F2F77616C6C65742E6578616D706C65222C2263726F73734F726967696E223A66616C73657D70FD25F34F7FB99D0C0E35E4DCD9E337700BBC66BBC64EAD5E3F674968FEAC21034455050000000170FE10A817BAE6BDD3B16ED055FF55AB4B95ABE1";
        const F2: &str = "1200002100005E8722000000002400000007201B000000166140000000004C4B406840000000000000147341F6776BAD36C65AD413CF176862567EFEEFDF788947CCD43400EB8312D6E2E3A42BAAF02E793D2AAFEAC357D8F19BB442F51B685C6BABD074F7589C06C7E48F65A281146BBACF18BF9A4ACFE2E58581DD124BADA91C171B83141E5E8D1791A7BA1DD20C41A5F3761DAF7B386499E0FE7646304402204CAF51138B5C7DAC73012EAA3B8207F152420DEBCD06E8B9D21476419D2818FA02202066426F1100EC0025540F9824E84856464C43781780EE0ED3BF6DF7C56EAF6470FCC1707B2274797065223A22776562617574686E2E637265617465222C226368616C6C656E6765223A2255315259414249414143454141463648496741414141416B414141414279416241414141466D4641414141414145784C51476841414141414141414146484E42396E647272546247577451547A78646F596C5A2D5F755F6665496C487A4E5130414F754445746269343651727176417565543071722D724456396A786D3752433952746F5847757230485433574A7747782D53505A614B42464775367A78695F6D6B72503475574667643053533632704842636267785165586F30586B6165364864494D5161587A64683276657A686B6D51222C226F726967696E223A2268747470733A2F2F77616C6C65742E6578616D706C65222C2263726F73734F726967696E223A66616C73657D70FD25F34F7FB99D0C0E35E4DCD9E337700BBC66BBC64EAD5E3F674968FEAC21034455050000000170FE10A817BAE6BDD3B16ED055FF55AB4B95ABE1";
        const F6: &str = "1200002100005E8722000000002400000007201B000000166140000000004C4B406840000000000000147341F6776BAD36C65AD413CF176862567EFEEFDF788947CCD43400EB8312D6E2E3A42BAAF02E793D2AAFEAC357D8F19BB442F51B685C6BABD074F7589C06C7E48F65A281146BBACF18BF9A4ACFE2E58581DD124BADA91C171B83141E5E8D1791A7BA1DD20C41A5F3761DAF7B386499E0FE76463044022028070CADDD199B101DE7CCB08068F57D698A5B640323CF0B776F76C8A864068C022058AF464EEDE1F22F8AF46114D18A09B76487D8036D25315317CC7F2EDB5F5F9370FCC16D7B2274797065223A22776562617574686E2E676574222C226368616C6C656E6765223A2255315259414249414143454141463648496741414141416B414141414279416241414141466D4641414141414145784C51476841414141414141414146484E42396E647272546247577451547A78646F596C5A2D5F755F6665496C487A4E5130414F754445746269343651727176417565543071722D724456396A786D3752433952746F5847757230485433574A7747782D53505A614B42464775367A78695F6D6B72503475574667643053533632704842636267785165586F30586B6165364864494D5161587A64683276657A686B6D51222C226F726967696E223A2268747470733A2F2F77616C6C65742E6578616D706C65222C2263726F73734F726967696E223A66616C73657D70FD25F34F7FB99D0C0E35E4DCD9E337700BBC66BBC64EAD5E3F674968FEAC21034455050000000170FE10A817BAE6BDD3B16ED055FF55AB4B95ABE1";
        const F7: &str = "1200002100005E8722000000002400000007201B000000166140000000004C4B406840000000000000147341F6776BAD36C65AD413CF176862567EFEEFDF788947CCD43400EB8312D6E2E3A42BAAF02E793D2AAFEAC357D8F19BB442F51B685C6BABD074F7589C06C7E48F65A281146BBACF18BF9A4ACFE2E58581DD124BADA91C171B83141E5E8D1791A7BA1DD20C41A5F3761DAF7B386499E0FE764730450220253D210997A2A3C69B0DDD19706A5CE8B2003CA5B3888CE688CC90F77C625FF7022100C0BCF2EDBDBE7AB18DDE34EB65C23E5C0946214FF695A1603EDD09F2B45B85EB70FCC16D7B2274797065223A22776562617574686E2E676574222C226368616C6C656E6765223A2255315259414249414143454141463648496741414141416B414141414279416241414141466D4641414141414145784C51476841414141414141414146484E42396E647272546247577451547A78646F596C5A2D5F755F6665496C487A4E5130414F754445746269343651727176417565543071722D724456396A786D3752433952746F5847757230485433574A7747782D53505A614B42464775367A78695F6D6B72503475574667643053533632704842636267785165586F30586B6165364864494D5161587A64683276657A686B6D51222C226F726967696E223A2268747470733A2F2F77616C6C65742E6578616D706C65222C2263726F73734F726967696E223A66616C73657D70FD25F34F7FB99D0C0E35E4DCD9E337700BBC66BBC64EAD5E3F674968FEAC21034455050000000170FE10A817BAE6BDD3B16ED055FF55AB4B95ABE1";
        const X1: &str = "1200002100005E8722000000002400000007201B000000166140000000004C4B406840000000000000147341F6776BAD36C65AD413CF176862567EFEEFDF788947CCD43400EB8312D6E2E3A42BAAF02E793D2AAFEAC357D8F19BB442F51B685C6BABD074F7589C06C7E48F65A274473045022100EB1CD12F7A29863A7D44E57E0CF33F9F0FB3CB61908179468B75BBF5A5ADAB8402207596AA7CE884D17E9F14A334B97E4ABD81617B2BB597D89F2D70600046780C5681146BBACF18BF9A4ACFE2E58581DD124BADA91C171B83141E5E8D1791A7BA1DD20C41A5F3761DAF7B386499E0FE764630440220190EF1EFEE94A31540E85B83F2560EAC65494A7C387BA8D7E3C5339051B4D05702201870372998713C159B9D0DCCD3F59937834D574C51CCCE749CA04D9427135E6A70FCC16D7B2274797065223A22776562617574686E2E676574222C226368616C6C656E6765223A2255315259414249414143454141463648496741414141416B414141414279416241414141466D4641414141414145784C51476841414141414141414146484E42396E647272546247577451547A78646F596C5A2D5F755F6665496C487A4E5130414F754445746269343651727176417565543071722D724456396A786D3752433952746F5847757230485433574A7747782D53505A614B42464775367A78695F6D6B72503475574667643053533632704842636267785165586F30586B6165364864494D5161587A64683276657A686B6D51222C226F726967696E223A2268747470733A2F2F77616C6C65742E6578616D706C65222C2263726F73734F726967696E223A66616C73657D70FD25F34F7FB99D0C0E35E4DCD9E337700BBC66BBC64EAD5E3F674968FEAC21034455050000000170FE10A817BAE6BDD3B16ED055FF55AB4B95ABE1";
        const J1: &str = "1200002100005E8722000000002400000008201B000000176140000000000F42406840000000000000147341F6776BAD36C65AD413CF176862567EFEEFDF788947CCD43400EB8312D6E2E3A42BAAF02E793D2AAFEAC357D8F19BB442F51B685C6BABD074F7589C06C7E48F65A281146BBACF18BF9A4ACFE2E58581DD124BADA91C171B83141E5E8D1791A7BA1DD20C41A5F3761DAF7B386499E0FE7646304402206B8B0880FF07519A2E5D810C323A292FE7863FC9D5EB0829403631056CCDDF1202206BAE3072441F99E148165F791EF6074178CDF31832F89B2993FC223A041972AA70FCC17B7B2274797065223A22776562617574686E2E676574222C226368616C6C656E6765223A2255315259414249414143454141463648496741414141416B41414141434341624141414146324641414141414141394351476841414141414141414146484E42396E647272546247577451547A78646F596C5A2D5F755F6665496C487A4E5130414F754445746269343651727176417565543071722D724456396A786D3752433952746F5847757230485433574A7747782D53505A614B42464775367A78695F6D6B72503475574667643053533632704842636267785165586F30586B6165364864494D5161587A64683276657A686B6D51222C226F726967696E223A2268747470733A2F2F77616C6C65742E6578616D706C65222C2263726F73734F726967696E223A66616C73657D20747261696C696E67207465787470FD25F34F7FB99D0C0E35E4DCD9E337700BBC66BBC64EAD5E3F674968FEAC21034455050000000170FE10A817BAE6BDD3B16ED055FF55AB4B95ABE1";
        const J3: &str = "1200002100005E872200000000240000000A201B000000196140000000000F42406840000000000000147341F6776BAD36C65AD413CF176862567EFEEFDF788947CCD43400EB8312D6E2E3A42BAAF02E793D2AAFEAC357D8F19BB442F51B685C6BABD074F7589C06C7E48F65A281146BBACF18BF9A4ACFE2E58581DD124BADA91C171B83141E5E8D1791A7BA1DD20C41A5F3761DAF7B386499E0FE76473045022100800440300AF56EA84F2E3CE894121D375AA4B11FEAEE23806CB6DC8DCAF4687602205DD9AB8308864E12F8BEB68FBA4DF37D44636B8C2199EA597EABA992A918320770FCC16F7B2274797065223A22776562617574686E2E676574222C226368616C6C656E6765223A2255315259414249414143454141463648496741414141416B41414141436941624141414147574641414141414141394351476841414141414141414146484E42396E647272546247577451547A78646F596C5A2B2F752F6665496C487A4E5130414F754445746269343651727176417565543071722B724456396A786D3752433952746F5847757230485433574A7747782B53505A614B42464775367A78692F6D6B72503475574667643053533632704842636267785165586F30586B6165364864494D5161587A64683276657A686B6D513D3D222C226F726967696E223A2268747470733A2F2F77616C6C65742E6578616D706C65222C2263726F73734F726967696E223A66616C73657D70FD25F34F7FB99D0C0E35E4DCD9E337700BBC66BBC64EAD5E3F674968FEAC21034455050000000170FE10A817BAE6BDD3B16ED055FF55AB4B95ABE1";

        fn on_net(args: &[&str]) -> Result<Value> {
            let mut all = NET.to_vec();
            all.extend_from_slice(args);
            call(&all)
        }

        fn ok(args: &[&str]) -> Value {
            on_net(args).unwrap_or_else(|e| panic!("{args:?}: {e}"))
        }

        fn unhex(v: &Value, field: &str) -> Vec<u8> {
            hex::decode(text(v, field)).unwrap()
        }

        fn verifies(blob: &str) -> bool {
            ok(&["verify", blob])["verify"]
                .as_bool()
                .unwrap_or_else(|| panic!("no verdict for {blob}"))
        }

        fn encoded(tx: &Value) -> String {
            text(&ok(&["encode", &tx.to_string()]), "tx_blob")
        }

        fn payment(account: &str) -> Value {
            json!({"TransactionType": "Payment", "Account": account,
                   "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", "Amount": "1000000",
                   "Fee": "20", "Sequence": 5, "Flags": 0, "NetworkID": 24199,
                   "LastLedgerSequence": 99})
        }

        /// Half the P-256 group order, (n - 1) / 2, big-endian.
        const HALF_ORDER: [u8; 32] = [
            0x7F, 0xFF, 0xFF, 0xFF, 0x80, 0x00, 0x00, 0x00, 0x7F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
            0xFF, 0xFF, 0xDE, 0x73, 0x7D, 0x56, 0xD3, 0x8B, 0xCF, 0x42, 0x79, 0xDC, 0xE5, 0x61,
            0x7E, 0x31, 0x92, 0xA8,
        ];

        /// r and s of a DER signature, read here: 30 len, 02 len r, 02 len s, nothing after.
        fn der_rs(sig: &[u8]) -> (Vec<u8>, Vec<u8>) {
            assert_eq!(sig[0], 0x30);
            assert_eq!(usize::from(sig[1]), sig.len() - 2);
            assert_eq!(sig[2], 0x02);
            let r_len = usize::from(sig[3]);
            let r = sig[4..4 + r_len].to_vec();
            assert_eq!(sig[4 + r_len], 0x02);
            let s_len = usize::from(sig[5 + r_len]);
            let s = sig[6 + r_len..6 + r_len + s_len].to_vec();
            assert_eq!(6 + r_len + s_len, sig.len(), "nothing after s");
            (r, s)
        }

        /// Whether `s` (big-endian, perhaps with a leading zero) is at most half the order.
        fn low(s: &[u8]) -> bool {
            let s = if s.first() == Some(&0) { &s[1..] } else { s };
            s.len() < 32 || (s.len() == 32 && s <= &HALF_ORDER[..])
        }

        /// base64url without padding, as a browser writes a WebAuthn challenge.
        fn b64url(bytes: &[u8]) -> String {
            const ALPHABET: &[u8] =
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
            let mut out = String::new();
            for chunk in bytes.chunks(3) {
                let n = chunk
                    .iter()
                    .enumerate()
                    .fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
                for i in 0..=chunk.len() {
                    let index = usize::try_from((n >> (18 - 6 * i)) & 63).unwrap();
                    out.push(char::from(ALPHABET[index]));
                }
            }
            out
        }

        /// A transaction's JSON (decoded from its blob) without its PasskeySignature, and
        /// that object.
        fn split(blob: &str) -> (Value, Value) {
            let mut tx = ok(&["verify", blob])["tx_json"].clone();
            let p = tx
                .as_object_mut()
                .unwrap()
                .remove("PasskeySignature")
                .unwrap();
            (tx, p)
        }

        fn assemble(tx: &Value, p: &Value) -> Result<Value> {
            on_net(&[
                "passkey-assemble",
                &tx.to_string(),
                &text(p, "PasskeyID"),
                &text(p, "AuthenticatorData"),
                &text(p, "ClientDataJSON"),
                &text(p, "Signature"),
            ])
        }

        /// A payment from an account with a signer list, to multi-sign.
        fn to_multisign() -> Value {
            json!({"TransactionType": "Payment", "Account": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
                   "Destination": GENESIS_SECP, "Amount": "1000000", "Fee": "60", "Sequence": 5,
                   "Flags": 0, "NetworkID": 24199, "LastLedgerSequence": 99})
        }

        #[test]
        fn a_p256_seed_derives_xrpld_s_key() {
            for (seed, key, address) in [
                (SEED, SEED_KEY, SEED_ADDRESS),
                (GENESIS, GENESIS_KEY, GENESIS_ADDRESS),
            ] {
                let k = ok(&["keys-as", seed, "p256"]);
                assert_eq!(text(&k, "public_key"), key);
                assert_eq!(text(&k, "address"), address);
                assert_eq!(k["public_key_len"], 65);
            }
            // The type travels apart from the seed: as secp256k1 it is another account.
            assert_eq!(
                text(&ok(&["keys-as", GENESIS, "secp256k1"]), "address"),
                GENESIS_SECP
            );
        }

        #[test]
        fn p256_signs_the_plain_form_der_low_s() {
            let tx = payment(SEED_ADDRESS).to_string();
            let s = ok(&["sign-as", SEED, "p256", &tx]);
            let t = &s["tx_json"];
            assert_eq!(text(t, "SigningPubKey"), SEED_KEY);
            assert!(t.get("PasskeySignature").is_none());
            let (r, s_value) = der_rs(&unhex(t, "TxnSignature"));
            assert!(r.len() <= 33 && low(&s_value), "DER with S low");
            assert!(verifies(&text(&s, "tx_blob")));
            // RFC 6979: the same key and transaction sign the same bytes.
            assert_eq!(ok(&["sign-as", SEED, "p256", &tx])["tx_blob"], s["tx_blob"]);
            // The signature over another amount does not verify.
            let mut changed = t.clone();
            changed["Amount"] = json!("1000001");
            assert!(!verifies(&encoded(&changed)));
        }

        #[test]
        fn transactions_xrpld_judged_verify_as_it_judged_them() {
            for (name, blob, applied) in [
                ("P1", P1, true),
                ("P2", P2, true),
                ("J3", J3, true),
                ("F1", F1, false),
                ("F2", F2, false),
                ("F6", F6, false),
                ("F7", F7, false),
                ("X1", X1, false),
            ] {
                assert_eq!(verifies(blob), applied, "{name}");
            }
            // J1's clientDataJSON has text after its object. xrpld's reader stops at the
            // object's end and applied it; the SDK reads clientDataJSON as strict JSON (a
            // browser writes nothing else) and says false.
            assert!(!verifies(J1));
        }

        #[test]
        fn passkey_sign_is_the_sdk_as_an_authenticator() {
            let tx = payment(SEED_ADDRESS).to_string();
            let c = ok(&["passkey-challenge", SEED_KEY, &tx]);
            let data = unhex(&c, "signing_data");
            assert_eq!(&data[..4], b"STX\0");
            assert_eq!(text(&c, "challenge"), b64url(&data));
            // The signing data: the transaction with its SigningPubKey, encoded for signing.
            let with_key = &c["tx_json"];
            assert_eq!(text(with_key, "SigningPubKey"), SEED_KEY);
            assert_eq!(hex::encode_upper(&data[4..]), encoded(with_key));

            let s = ok(&[
                "passkey-sign",
                SEED,
                &tx,
                "wallet.example",
                "https://wallet.example",
                "0011223344556677",
            ]);
            assert_eq!(s["verify"], true);
            let t = &s["tx_json"];
            assert!(t.get("TxnSignature").is_none());
            assert_eq!(text(t, "SigningPubKey"), SEED_KEY);
            let p = &t["PasskeySignature"];
            assert_eq!(text(p, "PasskeyID"), "0011223344556677");
            let ad = unhex(p, "AuthenticatorData");
            assert_eq!(ad.len(), 37);
            assert_eq!(ad[..32], Sha256::digest(b"wallet.example")[..]);
            assert_eq!(ad[32], 0x05, "user present, user verified");
            let cdj: Value = serde_json::from_slice(&unhex(p, "ClientDataJSON")).unwrap();
            assert_eq!(cdj["type"], "webauthn.get");
            assert_eq!(cdj["challenge"], c["challenge"]);
            assert_eq!(cdj["origin"], "https://wallet.example");
            assert!(low(&der_rs(&unhex(p, "Signature")).1));
            assert!(verifies(&text(&s, "tx_blob")));

            // One byte of the origin changed: the signature covers clientDataJSON whole.
            let mut forged = t.clone();
            let mut cd = unhex(p, "ClientDataJSON");
            let at = cd.windows(6).position(|w| w == b"wallet").unwrap();
            cd[at] ^= 1;
            forged["PasskeySignature"]["ClientDataJSON"] = json!(hex::encode_upper(cd));
            assert!(!verifies(&encoded(&forged)));
        }

        #[test]
        fn passkey_assemble_takes_an_outside_assertion_and_makes_its_s_low() {
            // F7: P2's assertion with S high, as an authenticator may give it. xrpld refused it.
            let (tx, p) = split(F7);
            let a = assemble(&tx, &p).unwrap();
            assert_eq!(a["s_was_high"], true);
            assert_eq!(a["verify"], true);
            let (r_in, _) = der_rs(&unhex(&p, "Signature"));
            let (r_out, s_out) = der_rs(&unhex(&a["tx_json"]["PasskeySignature"], "Signature"));
            assert_eq!(r_out, r_in);
            assert!(low(&s_out));
            assert!(verifies(&text(&a, "tx_blob")));
            // P2's own assertion (S already low) comes back byte for byte.
            let (tx, p) = split(P2);
            let a = assemble(&tx, &p).unwrap();
            assert_eq!(a["s_was_high"], false);
            assert_eq!(text(&a, "tx_blob"), P2);
            // Refused, as xrpld refused them: another transaction's challenge (F1), type
            // "webauthn.create" (F2), another key's assertion (F6).
            for (name, blob) in [("F1", F1), ("F2", F2), ("F6", F6)] {
                let (tx, p) = split(blob);
                assert!(assemble(&tx, &p).is_err(), "{name}");
            }
        }

        #[test]
        fn every_signing_path_takes_a_p256_key() {
            // A P-256 multi-signer beside a secp256k1 one.
            let ms = ok(&[
                "multisign",
                &to_multisign().to_string(),
                &format!("{SEED}:p256:key"),
                &format!("{GENESIS}:secp256k1:key"),
            ]);
            let signers = ms["tx_json"]["Signers"].as_array().unwrap();
            let signer = signers
                .iter()
                .map(|e| &e["Signer"])
                .find(|s| s["SigningPubKey"] == SEED_KEY)
                .unwrap();
            assert_eq!(text(signer, "Account"), SEED_ADDRESS);
            assert!(low(&der_rs(&unhex(signer, "TxnSignature")).1));
            assert!(verifies(&text(&ms, "tx_blob")));

            // A P-256 BatchSigner.
            let inner = |account: &str, seq: u32| {
                json!({"RawTransaction": {"TransactionType": "Payment", "Account": account,
                       "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", "Amount": "1000000",
                       "Sequence": seq, "Fee": "0", "SigningPubKey": "", "Flags": 0x4000_0000u32,
                       "NetworkID": 24199}})
            };
            let batch = json!({"TransactionType": "Batch", "Account": GENESIS_SECP, "Sequence": 5,
                               "Fee": "100", "Flags": 0x0001_0000, "NetworkID": 24199,
                               "LastLedgerSequence": 99,
                               "RawTransactions": [inner(GENESIS_SECP, 6), inner(SEED_ADDRESS, 3)]});
            let with_signer = ok(&[
                "batch-signers",
                &batch.to_string(),
                &format!("{SEED}:p256:{SEED_ADDRESS}:key"),
            ]);
            let signed = ok(&[
                "sign-as",
                GENESIS,
                "secp256k1",
                &with_signer["tx_json"].to_string(),
            ]);
            let bs = &signed["tx_json"]["BatchSigners"][0]["BatchSigner"];
            assert_eq!(text(bs, "SigningPubKey"), SEED_KEY);
            assert!(verifies(&text(&signed, "tx_blob")));

            // A payment channel claim.
            let chan = "5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3";
            let claim = ok(&["channel-claim", SEED, "p256", chan, "1000000"]);
            assert_eq!(text(&claim, "public_key"), SEED_KEY);
            let signature = text(&claim, "signature");
            assert!(low(&der_rs(&hex::decode(&signature).unwrap()).1));
            let check = |drops: &str| ok(&["claim-verify", chan, drops, &signature, SEED_KEY]);
            assert_eq!(check("1000000")["verify"], true);
            assert_eq!(check("1000001")["verify"], false);
        }

        #[test]
        fn misplaced_passkey_signatures_do_not_verify() {
            let (_, p) = split(P2);
            // Beside a secp256k1 TxnSignature (xrpld: temMALFORMED).
            let s = ok(&[
                "sign-as",
                GENESIS,
                "secp256k1",
                &payment(GENESIS_SECP).to_string(),
            ]);
            let mut t = s["tx_json"].clone();
            assert!(verifies(&encoded(&t)));
            t["PasskeySignature"] = p.clone();
            assert!(!verifies(&encoded(&t)));
            // Inside a Signer, whose template has none (xrpld: invalidTransaction).
            let ms = ok(&[
                "multisign",
                &to_multisign().to_string(),
                &format!("{SEED}:p256:key"),
                &format!("{GENESIS}:secp256k1:key"),
            ]);
            let mut t = ms["tx_json"].clone();
            t["Signers"][0]["Signer"]["PasskeySignature"] = p;
            assert!(!verifies(&encoded(&t)));
        }
    }

    /// `bulk-sign` (GAP D, the performance runs): many transactions signed in one process, each seed's keys made
    /// once, on several threads; the seeds come on standard input, the signed blobs go out as lines.
    mod bulk {
        use super::{ok, text};
        use serde_json::{json, Value};
        use xrpl_core::codec::definitions::Definitions;

        const NET: [&str; 4] = ["--profile", "alphanet", "--network-id", "24199"];

        fn on_net(args: &[&str]) -> Value {
            let all: Vec<&str> = NET.iter().chain(args.iter()).copied().collect();
            ok(&all)
        }

        fn payment(from: &str, to: &str, seq: u32) -> Value {
            json!({"TransactionType": "Payment", "Account": from, "Destination": to, "Amount": "1000000",
                   "Fee": "1000", "Sequence": seq, "Flags": 0, "NetworkID": 24199})
        }

        /// A fresh family seed and its address as `key_type`.
        fn account(key_type: &str) -> (String, String) {
            let seed = text(&ok(&["uov-keygen"]), "seed");
            let address = text(&ok(&["keys-as", &seed, key_type]), "address");
            (seed, address)
        }

        /// What `bulk-sign <options...>` writes for `lines`, under AlphaNet's numbering bound to network 24199:
        /// the blob lines and the summary.
        fn bulk(options: &[&str], lines: &[Value]) -> super::Result<(Vec<Value>, Value)> {
            let args: Vec<String> = ["pq_referee", "bulk-sign"]
                .iter()
                .chain(options.iter())
                .map(|a| (*a).to_owned())
                .collect();
            let input: String = lines.iter().map(|l| format!("{l}\n")).collect();
            let mut out = Vec::new();
            // What `--profile alphanet --network-id 24199` chooses, as on_net's commands run.
            let summary = Definitions::alphanet()
                .clone()
                .for_network(24199)
                .scope(|| super::super::bulk_sign(&args, &input, &mut out))?;
            let written = String::from_utf8(out)?
                .lines()
                .map(serde_json::from_str)
                .collect::<Result<Vec<Value>, _>>()?;
            Ok((written, summary))
        }

        fn signed(options: &[&str], lines: &[Value]) -> (Vec<Value>, Value) {
            bulk(options, lines).unwrap_or_else(|e| panic!("bulk-sign {options:?}: {e}"))
        }

        #[test]
        fn each_line_is_signed_as_sign_as_signs_it_in_order() {
            let (a, a_addr) = account("secp256k1");
            let (b, b_addr) = account("secp256k1");
            let txs = [
                payment(&a_addr, &b_addr, 5),
                payment(&b_addr, &a_addr, 9),
                payment(&a_addr, &b_addr, 6),
            ];
            let lines: Vec<Value> = [&a, &b, &a]
                .iter()
                .zip(&txs)
                .map(|(seed, tx)| json!({"seed": seed, "tx": tx}))
                .collect();
            let (out, summary) = signed(&["secp256k1", "--threads", "2"], &lines);
            assert_eq!(out.len(), 3);
            for (i, (line, (seed, tx))) in out.iter().zip([&a, &b, &a].iter().zip(&txs)).enumerate()
            {
                assert_eq!(line["i"], json!(i));
                // secp256k1 signs deterministically (RFC 6979): the same blob as sign-as, byte for byte.
                let one = on_net(&["sign-as", seed, "secp256k1", &tx.to_string()]);
                assert_eq!(line["tx_blob"], one["tx_blob"], "line {i}");
                assert_eq!(line["hash"], one["hash"], "line {i}");
                assert!(line.get("seed").is_none() && !line.to_string().contains(seed.as_str()));
            }
            assert_eq!(summary["signed"], json!(3));
            assert_eq!(summary["keys"], json!(2));
            assert_eq!(summary["threads"], json!(2));
        }

        #[test]
        fn every_key_type_of_the_runs_signs_and_verifies() {
            let types = ["secp256k1", "dilithium", "falcon", "shrincs"];
            for kt in types.into_iter().filter(|kt| match *kt {
                "falcon" => cfg!(feature = "falcon"),
                "shrincs" => cfg!(feature = "shrincs"),
                _ => true,
            }) {
                let (a, a_addr) = account(kt);
                let (_, b_addr) = account("secp256k1");
                let lines = [json!({"seed": a, "tx": payment(&a_addr, &b_addr, 3)})];
                let (out, _) = signed(&[kt, "--verify"], &lines);
                assert_eq!(out[0]["verify"], json!(true), "{kt}");
                let v = on_net(&["verify", &text(&out[0], "tx_blob")]);
                assert_eq!(v["verify"], json!(true), "{kt}: the referee's verify");
                assert_eq!(v["tx_json"]["Account"], json!(a_addr), "{kt}");
            }
        }

        #[test]
        fn a_uov_account_signs_by_reference_and_publishes_its_key() {
            let (u, u_addr) = account("uov");
            let (_, b_addr) = account("secp256k1");
            let publish = json!({"TransactionType": "PQKeySet", "Account": u_addr, "Fee": "46603", "Sequence": 4,
                                 "Flags": 0, "NetworkID": 24199});
            let lines = [
                json!({"seed": u, "op": "uov-pqkeyset-a", "tx": publish}),
                json!({"seed": u, "tx": payment(&u_addr, &b_addr, 5)}),
            ];
            let (out, summary) = signed(&["uov", "--verify", "--threads", "2"], &lines);
            assert_eq!(summary["keys"], json!(1));
            // The PQKeySet: the fields uov-pqkeyset-a writes, its own signature (UOV salts are random).
            let one = on_net(&["uov-pqkeyset-a", &u, &publish.to_string()]);
            let mut mine = on_net(&["verify", &text(&out[0], "tx_blob")])["tx_json"].clone();
            let mut theirs = one["tx_json"].clone();
            for t in [&mut mine, &mut theirs] {
                if let Some(o) = t.as_object_mut() {
                    o.remove("TxnSignature");
                }
            }
            assert_eq!(mine, theirs);
            assert_eq!(out[0]["verify"], json!(true));
            // The payment: by reference, as uov-sign signs it.
            let pay = on_net(&["uov-sign", &u, &payment(&u_addr, &b_addr, 5).to_string()]);
            // Decoded by uov-verify with no entries: `verify` cannot find a key given by reference.
            let decoded = on_net(&["uov-verify", &text(&out[1], "tx_blob")]);
            assert!(
                text(&decoded, "check").starts_with("Unresolved"),
                "{decoded}"
            );
            let got = decoded["tx_json"].clone();
            assert_eq!(got["SigningPubKey"], pay["tx_json"]["SigningPubKey"]);
            assert_eq!(text(&got, "SigningPubKey").len(), 42, "a 21-byte reference");
            assert_eq!(out[1]["verify"], json!(true));
        }

        #[test]
        fn many_lines_on_many_threads_keep_their_order() {
            let accounts: Vec<(String, String)> = (0..4).map(|_| account("secp256k1")).collect();
            let lines: Vec<Value> = (0..40u32)
                .map(|n| {
                    let (seed, from) = &accounts[n as usize % 4];
                    let to = &accounts[(n as usize + 1) % 4].1;
                    json!({"seed": seed, "tx": payment(from, to, 100 + n / 4)})
                })
                .collect();
            let (out, summary) = signed(&["secp256k1", "--threads", "4"], &lines);
            assert_eq!(out.len(), 40);
            for (n, line) in out.iter().enumerate() {
                assert_eq!(line["i"], json!(n));
                let tx = on_net(&["verify", &text(line, "tx_blob")])["tx_json"].clone();
                assert_eq!(tx["Sequence"], lines[n]["tx"]["Sequence"]);
                assert_eq!(tx["Account"], lines[n]["tx"]["Account"]);
            }
            assert_eq!(summary["signed"], json!(40));
            assert_eq!(summary["keys"], json!(4));
        }

        #[test]
        fn a_bad_line_is_an_error_that_names_it_and_shows_no_seed() {
            let (a, a_addr) = account("secp256k1");
            let good = json!({"seed": a, "tx": payment(&a_addr, &a_addr, 1)});
            for (bad, why) in [
                (json!({"tx": payment(&a_addr, &a_addr, 2)}), "seed"),
                (json!({"seed": a}), "tx"),
                (
                    json!({"seed": a, "op": "forge", "tx": payment(&a_addr, &a_addr, 2)}),
                    "op",
                ),
                (
                    json!({"seed": "not a seed", "tx": payment(&a_addr, &a_addr, 2)}),
                    "line 2",
                ),
            ] {
                let e = bulk(&["secp256k1"], &[good.clone(), bad])
                    .expect_err(why)
                    .to_string();
                assert!(e.contains("line 2") && e.contains(why), "{e}");
                assert!(!e.contains(a.as_str()), "the error shows no seed: {e}");
            }
            assert!(bulk(&["rsa"], &[good.clone()]).is_err());
            assert!(bulk(&["secp256k1", "--threads", "0"], &[good]).is_err());
            let (out, summary) = signed(&["secp256k1"], &[]);
            assert!(out.is_empty());
            assert_eq!(summary["signed"], json!(0));
        }
    }

    /// AlphaNet's `c755b98` commands (`rotate-*`, `recover-*`, `migrate-*`):
    /// seeds and secrets on standard input only. XRPLF's own vectors where
    /// they exist: the bindings and accounts of `SeedProof.cpp`, the proof
    /// files of `src/tests/libxrpl/protocol/data/` and the receipt of
    /// `MigrateProofVectors.cpp` (fetched by `scripts/fetch-zk-vectors.sh`,
    /// checked by SHA-256).
    mod c755b98 {
        use super::super::catchup_mode;
        use super::{ok, text, Result};
        use serde_json::{json, Value};
        use sha2::{Digest, Sha256};

        /// XRPLF's public test seed (`SeedProof.cpp`): its secp256k1 key is
        /// rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh, its Ed25519 key
        /// rGWrZyQqhTp9Xu7G5Pkayo7bXjH4k4QYpf.
        const SEED: &str = "snoPBrXtMeMyMHUVTgbuqAfg1SUTb";
        const OWNER: &str = "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh";
        const ACCOUNT: &str = "rhyKhUprSx9a4hNyaEkqnH6Si6Bz8rBt67";
        const ED25519_ACCOUNT: &str = "rGWrZyQqhTp9Xu7G5Pkayo7bXjH4k4QYpf";
        const SECP_BINDING: &str =
            "521BD411451247C984C65C3C1778DDC4C7F5492992E7424978CDE965072C4267";
        const ED_BINDING: &str = "87A1114D52505A264AC204B5A07B80E462E525488208C1DE469416315E36E52D";
        const SECRET_BINDING: &str =
            "A1C2FEEA55B2F5E618906C8418A6A15660AA336E2329A8E94400597E764130BB";

        fn run(args: &[&str], input: &str) -> Result<Value> {
            let argv: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
            xrpl_core::codec::definitions::Definitions::alphanet()
                .scope(|| catchup_mode::run(args[0], &argv, input))
        }

        fn temp(name: &str) -> std::path::PathBuf {
            let p = std::env::temp_dir()
                .join(format!("pq-referee-c755b98-{}-{name}", std::process::id()));
            let _ = std::fs::remove_file(&p);
            p
        }

        /// A recover's fields for a binding: XRPLF's vectors use network 0, sequence 10.
        fn recover_tx(owner: &str, account: &str) -> String {
            json!({"TransactionType": "QuantumRecover", "Owner": owner, "Account": account,
                   "Sequence": 10})
            .to_string()
        }

        #[test]
        fn recover_binding_is_xrplfs() {
            for (owner, account, binding) in [
                (OWNER, ACCOUNT, SECP_BINDING),
                ("rPMh7Pi9ct699iZUTWaytJUoHcJ7cgyziK", ACCOUNT, ED_BINDING),
                (
                    ED25519_ACCOUNT,
                    "rshhxAoaNhfqzBupwXQZZ4AQ5FCcp9W1hx",
                    SECRET_BINDING,
                ),
            ] {
                let tx = recover_tx(owner, account);
                let v = run(&["recover-binding", &tx, "--server-network-id", "0"], "").unwrap();
                assert_eq!(text(&v, "binding"), binding);
            }
            // The network ID is in it: AlphaNet's gives another binding.
            let mut tx: Value = serde_json::from_str(&recover_tx(OWNER, ACCOUNT)).unwrap();
            tx["NetworkID"] = json!(24100);
            let v = run(&["recover-binding", &tx.to_string()], "").unwrap();
            assert_eq!(v["network_id"], json!(24100));
            assert_ne!(text(&v, "binding"), SECP_BINDING);
        }

        #[test]
        fn recover_input_is_the_programs_input_and_shows_no_secret() {
            let tx = recover_tx(OWNER, ACCOUNT);
            for (kt, secret, form, account, len) in [
                ("secp256k1", SEED, 0, OWNER, 49),
                ("ed25519", SEED, 1, ED25519_ACCOUNT, 49),
                (
                    "ed25519-secret",
                    "93D09224D09221B8845E7A9772E0D6259CD01029C557CD95978CC674E0192B25",
                    2,
                    ED25519_ACCOUNT,
                    65,
                ),
            ] {
                let path = temp(&format!("input-{kt}"));
                let p = path.to_str().unwrap();
                let v = run(
                    &[
                        "recover-input",
                        kt,
                        &tx,
                        "--out",
                        p,
                        "--server-network-id",
                        "0",
                    ],
                    secret,
                )
                .unwrap();
                assert!(!v.to_string().contains(secret), "no secret in {v}");
                assert_eq!(text(&v, "proven_account"), account, "{kt}");
                assert_eq!(v["form"], json!(form));
                let bytes = std::fs::read(&path).unwrap();
                assert_eq!(bytes.len(), len);
                assert_eq!(bytes[0], form);
                assert_eq!(hex::encode_upper(&bytes[len - 32..]), SECP_BINDING);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
                    assert_eq!(mode & 0o777, 0o600);
                }
                // Never over an existing file.
                assert!(run(&["recover-input", kt, &tx, "--out", p], secret).is_err());
                std::fs::remove_file(&path).unwrap();
            }
            // The witness of a seed is its 16 bytes of entropy.
            let path = temp("input-entropy");
            run(
                &[
                    "recover-input",
                    "secp256k1",
                    &tx,
                    "--out",
                    path.to_str().unwrap(),
                ],
                SEED,
            )
            .unwrap();
            let seed = xrpl_core::crypto::Seed::from_base58(SEED).unwrap();
            assert_eq!(&std::fs::read(&path).unwrap()[1..17], seed.as_bytes());
            std::fs::remove_file(&path).unwrap();
        }

        #[test]
        fn recover_sign_prices_checks_and_signs_with_accounts_master_key() {
            let seed = text(&ok(&["keygen"]), "seed");
            let address = text(&ok(&["keys-as", &seed, "dilithium"]), "address");
            let proof = temp("proof");
            std::fs::write(&proof, vec![7u8; 1000]).unwrap();
            let tx = json!({"Account": address, "Owner": OWNER, "Sequence": 4,
                            "NetworkID": 24100})
            .to_string();
            let p = proof.to_str().unwrap();
            let v = run(
                &[
                    "recover-sign",
                    "dilithium",
                    &tx,
                    "--proof",
                    p,
                    "--owner-reserve",
                    "200000",
                ],
                &seed,
            )
            .unwrap();
            assert!(!v.to_string().contains(&seed));
            assert_eq!(v["tx_json"]["TransactionType"], "QuantumRecover");
            assert_eq!(v["tx_json"]["Fee"], "200000");
            assert_eq!(v["proof_len"], json!(1000));
            assert_eq!(v["check_with_own_key"], "Valid");
            let binding = text(
                &run(&["recover-binding", &v["tx_json"].to_string()], "").unwrap(),
                "binding",
            );
            assert_eq!(text(&v, "binding"), binding);
            #[cfg(feature = "zk-receipts")]
            assert_eq!(v["proof_check"]["refusal"], "Kind"); // 07 07 07 07 is no receipt
            #[cfg(not(feature = "zk-receipts"))]
            assert!(v["proof_check"].is_null());
            // A classical signer is retired; a key that is not Account's own is not its master.
            let e = run(
                &[
                    "recover-sign",
                    "ed25519",
                    &tx,
                    "--proof",
                    p,
                    "--owner-reserve",
                    "1",
                ],
                SEED,
            )
            .unwrap_err()
            .to_string();
            assert!(e.contains("tefKEY_RETIRED"), "{e}");
            let other = text(&ok(&["keygen"]), "seed");
            let e = run(
                &[
                    "recover-sign",
                    "dilithium",
                    &tx,
                    "--proof",
                    p,
                    "--owner-reserve",
                    "1",
                ],
                &other,
            )
            .unwrap_err()
            .to_string();
            assert!(e.contains("tefBAD_AUTH") && !e.contains(&other), "{e}");
            // Without a Fee, the owner reserve is needed.
            assert!(run(&["recover-sign", "dilithium", &tx, "--proof", p], &seed).is_err());
            std::fs::remove_file(&proof).unwrap();
        }

        #[test]
        fn rotate_sign_checks_and_signs() {
            let tx = json!({"Account": OWNER, "Sequence": 4, "Fee": "10", "NetworkID": 24100,
                "Channel": "5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3",
                "PublicKey": "ED01FA53FA5A7E77798F882ECE20B1ABC00BB358A9E55A202D0D0676BD0CE37A63"});
            let v = run(&["rotate-sign", "secp256k1", &tx.to_string()], SEED).unwrap();
            assert_eq!(v["tx_json"]["TransactionType"], "PaymentChannelRotate");
            assert_eq!(v["check_with_own_key"], "Valid");
            assert!(text(&v, "tx_blob").starts_with("1200C7"));
            assert!(!v.to_string().contains(SEED));
            let mut zero = tx.clone();
            zero["Channel"] = json!("00".repeat(32));
            let e = run(&["rotate-sign", "secp256k1", &zero.to_string()], SEED).unwrap_err();
            assert!(e.to_string().contains("temMALFORMED"), "{e}");
            // The seed comes on standard input, one of it.
            assert!(run(&["rotate-sign", "secp256k1", &tx.to_string()], "").is_err());
        }

        /// The vectors of XRPLF's tests, from `tests/vectors/zk` (fetched by
        /// `scripts/fetch-zk-vectors.sh`), each checked by its SHA-256; `None`
        /// when not fetched, unless `XRPL_ZK_VECTORS=required`.
        #[allow(dead_code)]
        pub(super) fn vector(name: &str) -> Option<Vec<u8>> {
            const SHA256: [(&str, &str); 9] = [
                (
                    "seed-proof-composite.bin",
                    "75b151b48a585ded5790fa6f23d7826337a1dc4d98cd9b934fdf8d6aec2ab403",
                ),
                (
                    "seed-proof-ed25519.bin",
                    "6204688f73a833614acab7d35d8eb679b92e9259df7052eb4d3b107237d305cd",
                ),
                (
                    "seed-proof-ed25519-secret.bin",
                    "44ab826ee0901301d21be0b6e57d9aee6a08d9c7b552088dc9d5a227ee63881a",
                ),
                (
                    "seed-proof-exit-code.bin",
                    "7c45cce9601a7f3cf6b30c9a18f4545024cea9096540fcf3617ab79e0deb49ce",
                ),
                (
                    "seed-proof-fake.bin",
                    "b9a598efa271e2208cc6d9bc31a0502045e3fc9b2cd95985787b2235f54a6186",
                ),
                (
                    "seed-proof-groth16.bin",
                    "214b6481b86c83a5d667406f849e6718c645fe6f06a754a99f0943eec624c62c",
                ),
                (
                    "seed-proof-other-program.bin",
                    "59a2ec366a0227ed6fa127794e79bc1e8d8ba8291c8648b8f7d3a7a86cce265c",
                ),
                (
                    "seed-proof-secp256k1.bin",
                    "f44f7fc9801cd6613c77674887fd1e2e9cb102cd76fb34bb2da6f76239beceb2",
                ),
                (
                    "MigrateProofVectors.cpp",
                    "d2524abacc36fef79002144f98785a8ac86b689fa713eeccfedabc2c239e51e7",
                ),
            ];
            let want = SHA256
                .iter()
                .find(|v| v.0 == name)
                .expect("a known vector")
                .1;
            let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/vectors/zk/");
            match std::fs::read(format!("{path}{name}")) {
                Ok(bytes) => {
                    assert_eq!(
                        hex::encode(Sha256::digest(&bytes)),
                        want,
                        "{name} is XRPLF's"
                    );
                    Some(bytes)
                }
                Err(_) if std::env::var("XRPL_ZK_VECTORS").as_deref() == Ok("required") => {
                    panic!("{name}: run scripts/fetch-zk-vectors.sh")
                }
                Err(_) => {
                    eprintln!("skipped: {name} not fetched (scripts/fetch-zk-vectors.sh)");
                    None
                }
            }
        }

        #[cfg(feature = "zk-receipts")]
        mod zk {
            use super::*;

            /// recover-verify of these bytes against a binding: the check's answer.
            fn verify(proof: &[u8], binding: &str) -> Value {
                let path = temp(&format!(
                    "verify-{}",
                    hex::encode(&Sha256::digest(proof)[..6])
                ));
                std::fs::write(&path, proof).unwrap();
                let v = run(
                    &["recover-verify", binding, "--proof", path.to_str().unwrap()],
                    "",
                )
                .unwrap();
                std::fs::remove_file(&path).unwrap();
                v["proof_check"].clone()
            }

            fn refusal(proof: &[u8], binding: &str) -> String {
                let v = verify(proof, binding);
                assert_eq!(v["verified"], json!(false), "{v}");
                text(&v, "refusal")
            }

            /// SeedProof.cpp, case by case: each accepted proof names its account; each
            /// refused one is refused by the check xrpld's verifier names.
            #[test]
            fn seed_proofs_are_judged_as_xrplf_judges_them() {
                let Some(secp) = vector("seed-proof-secp256k1.bin") else {
                    return;
                };
                for (name, binding, account) in [
                    ("seed-proof-secp256k1.bin", SECP_BINDING, OWNER),
                    ("seed-proof-ed25519.bin", ED_BINDING, ED25519_ACCOUNT),
                    (
                        "seed-proof-ed25519-secret.bin",
                        SECRET_BINDING,
                        ED25519_ACCOUNT,
                    ),
                ] {
                    let mut proof = vector(name).unwrap();
                    let v = verify(&proof, binding);
                    assert_eq!(v["verified"], json!(true), "{name}: {v}");
                    assert_eq!(v["account"], json!(account), "{name}");
                    // One flipped byte in the middle: the seal no longer holds.
                    let mid = proof.len() / 2;
                    proof[mid] ^= 1;
                    assert_eq!(refusal(&proof, binding), "Seal", "{name}");
                }
                assert_eq!(refusal(&secp, ED_BINDING), "Binding");
                assert_eq!(
                    refusal(
                        &vector("seed-proof-other-program.bin").unwrap(),
                        "1F2A0B5F2DB3D0F3E8E5B7A0C2B8B0E8B5B0A0F1A2B3C4D5E6F708192A3B4C5D"
                    ),
                    "Seal"
                );
                // A composite receipt is above the size limit; Groth16 and fake are other kinds.
                assert_eq!(
                    refusal(&vector("seed-proof-composite.bin").unwrap(), SECP_BINDING),
                    "Size"
                );
                assert_eq!(
                    refusal(&vector("seed-proof-groth16.bin").unwrap(), SECP_BINDING),
                    "Kind"
                );
                assert_eq!(
                    refusal(&vector("seed-proof-fake.bin").unwrap(), SECP_BINDING),
                    "Kind"
                );
                assert_eq!(
                    refusal(&vector("seed-proof-exit-code.bin").unwrap(), SECP_BINDING),
                    "ExitCode"
                );
                // The size limit: padded to 245,663 bytes it still verifies, one more does not.
                let mut padded = secp.clone();
                padded.resize(245_663, 0);
                assert_eq!(verify(&padded, SECP_BINDING)["verified"], json!(true));
                padded.push(0);
                assert_eq!(refusal(&padded, SECP_BINDING), "Size");
            }

            /// The cases XRPLF builds in the test itself: no vector needed.
            #[test]
            fn built_refusals_are_xrplfs() {
                // A succinct receipt whose seal claims 2^62 words.
                let mut prefix = vec![0u8; 76];
                prefix[0] = 1;
                prefix[11] = 0x40;
                assert_eq!(refusal(&prefix, SECP_BINDING), "Decode");
                // Composite receipts nested as deep as the limit allows: refused by the kind
                // before the decode, so the stack never overflows.
                let mut level = [0u8; 20];
                level[12] = 1;
                let mut nested = level.repeat(245_663 / 20);
                nested.resize(245_663, 0);
                assert_eq!(refusal(&nested, SECP_BINDING), "Kind");
                assert_eq!(refusal(&[], SECP_BINDING), "Size");
            }

            /// The receipt of MigrateProofVectors.cpp and its binding.
            fn migrate_vector() -> Option<(Vec<u8>, String)> {
                let text = String::from_utf8(vector("MigrateProofVectors.cpp")?).unwrap();
                let quoted = |from: &str| -> String {
                    let start = text.find(from).unwrap();
                    let end = start + text[start..].find(';').unwrap();
                    text[start..end]
                        .split('"')
                        .skip(1)
                        .step_by(2)
                        .collect::<Vec<_>>()
                        .concat()
                };
                let binding = quoted("kMigrateBindingProof =");
                let receipt = super::super::unbase64(&quoted("kMigrateReceiptProof ="));
                Some((receipt, binding))
            }

            fn migrate_verify(receipt: &[u8], binding: &str) -> bool {
                let path = temp(&format!(
                    "receipt-{}",
                    hex::encode(&Sha256::digest(receipt)[..6])
                ));
                std::fs::write(&path, receipt).unwrap();
                let v = run(
                    &[
                        "migrate-verify",
                        binding,
                        "--receipt",
                        path.to_str().unwrap(),
                    ],
                    "",
                )
                .unwrap();
                std::fs::remove_file(&path).unwrap();
                v["receipt_check"]["verified"].as_bool().unwrap()
            }

            /// MigrateProof.cpp, case by case.
            #[test]
            fn the_migrate_receipt_is_judged_as_xrplf_judges_it() {
                let Some((receipt, binding)) = migrate_vector() else {
                    return;
                };
                assert_eq!(receipt.len(), 223_290);
                assert!(migrate_verify(&receipt, &binding));
                for at in [0, 100, receipt.len() / 2, receipt.len() - 1] {
                    let mut bad = receipt.clone();
                    bad[at] ^= 1;
                    assert!(!migrate_verify(&bad, &binding), "byte {at}");
                }
                for at in [0, 31] {
                    let mut other = hex::decode(&binding).unwrap();
                    other[at] ^= 1;
                    assert!(
                        !migrate_verify(&receipt, &hex::encode(other)),
                        "binding byte {at}"
                    );
                }
                let mut shorter = receipt.clone();
                shorter.pop();
                assert!(!migrate_verify(&shorter, &binding));
                let mut longer = receipt.clone();
                longer.push(0);
                assert!(!migrate_verify(&longer, &binding));
                assert!(!migrate_verify(&[], &binding));
                assert!(!migrate_verify(&vec![0u8; 8_134_326], &binding));
                assert!(!migrate_verify(&vec![0u8; 223_290], &binding));
                assert!(!migrate_verify(&vec![0xFFu8; 223_290], &binding));
                let mut level = [0u8; 20];
                level[12] = 1;
                let mut nested = level.repeat(223_290 / 20);
                nested.resize(223_290, 0);
                assert!(!migrate_verify(&nested, &binding));
            }
        }

        #[cfg(feature = "lattice")]
        mod migrate {
            use super::*;
            use k256::elliptic_curve::sec1::ToSec1Point;
            use k256::{ProjectivePoint, Scalar};
            use xrpl_core::lattice::keys::{encrypt_with, Randomness, SecretKey};
            use xrpl_core::lattice::{verify, wire};

            const HOLDER: &str = "rhyKhUprSx9a4hNyaEkqnH6Si6Bz8rBt67";

            fn point(p: ProjectivePoint) -> Vec<u8> {
                k256::PublicKey::from_affine(p.to_affine())
                    .unwrap()
                    .to_sec1_point(true)
                    .as_bytes()
                    .to_vec()
            }

            /// An EC ciphertext of `m` under x·G with the randomness r.
            fn ec_ciphertext(m: u64, x: &Scalar, r: u64) -> String {
                let c1 = ProjectivePoint::GENERATOR * Scalar::from(r);
                let c2 = ProjectivePoint::GENERATOR * Scalar::from(m) + c1 * *x;
                hex::encode_upper([point(c1), point(c2)].concat())
            }

            /// An issuance (sequence 7 of OWNER) with a lattice issuer key, and HOLDER's
            /// MPToken with an EC key and 300 + 200 in EC ciphertexts.
            fn ledger(x: &Scalar, issuer: &SecretKey) -> (Value, Value, Value) {
                let id = xrpl_core::address::decode_account_id(OWNER).unwrap();
                let issuance_id = format!("00000007{}", hex::encode_upper(id));
                let issuance = json!({"LedgerEntryType": "MPTokenIssuance", "Issuer": OWNER,
                    "IssuerEncryptionKey": hex::encode_upper(issuer.public_key().encode())});
                let mptoken = json!({"LedgerEntryType": "MPToken", "Account": HOLDER,
                    "MPTokenIssuanceID": issuance_id,
                    "HolderEncryptionKey": hex::encode_upper(point(ProjectivePoint::GENERATOR * *x)),
                    "ConfidentialBalanceSpending": ec_ciphertext(300, x, 11),
                    "ConfidentialBalanceInbox": ec_ciphertext(200, x, 12),
                    "ConfidentialBalanceVersion": 4});
                let tx = json!({"Account": HOLDER, "MPTokenIssuanceID": issuance_id,
                    "Sequence": 21, "NetworkID": 24100});
                (tx, mptoken, issuance)
            }

            #[test]
            fn migrate_witness_writes_the_input_the_program_checks() {
                let x = Scalar::from(0x1234_5678_9ABC_DEF0u64);
                let x_hex = hex::encode(x.to_bytes());
                let issuer = SecretKey::from_seed(&[3; 32]);
                let (tx, mptoken, issuance) = ledger(&x, &issuer);
                let lattice_secret = "11".repeat(32);
                let secrets = json!({"lattice_secret": lattice_secret, "ec_secret": x_hex,
                                     "spending": 300, "inbox": 200})
                .to_string();
                let out = temp("migrate-input");
                let o = out.to_str().unwrap();
                let (t, m, i) = (tx.to_string(), mptoken.to_string(), issuance.to_string());
                let v = run(&["migrate-witness", &t, &m, &i, "--out", o], &secrets).unwrap();
                let shown = v.to_string();
                assert!(!shown.contains(&x_hex) && !shown.contains(&lattice_secret));
                assert_eq!(v["public_input_len"], json!(28_357));
                assert_eq!(v["secret_input_len"], json!(3_568));
                let input = std::fs::read(&out).unwrap();
                std::fs::remove_file(&out).unwrap();
                assert_eq!(input.len(), 28_357 + 3_568);
                let (public, secret) = input.split_at(28_357);

                // The binding is SHA-256 of the domain and the public part, and the
                // transaction's own (migrate-binding, from the ledger entries).
                let binding = Sha256::new()
                    .chain_update(b"XRPL-ConfidentialMPTMigrate-v1")
                    .chain_update(public)
                    .finalize();
                assert_eq!(text(&v, "binding"), hex::encode_upper(binding));
                let filled = v["tx_json"].to_string();
                let again = run(&["migrate-binding", &filled, &m, &i], "").unwrap();
                assert_eq!(text(&again, "binding"), text(&v, "binding"));

                // The secret part: x, the two amounts, and ternary randomness that makes
                // the transaction's encryption again, byte for byte.
                assert_eq!(&secret[..32], &x.to_bytes()[..]);
                assert_eq!(&secret[32..40], &300u64.to_le_bytes());
                assert_eq!(&secret[40..48], &200u64.to_le_bytes());
                let coefficients: Vec<i64> = secret[48..]
                    .iter()
                    .map(|b| i64::from(i8::from_le_bytes([*b])))
                    .collect();
                assert!(coefficients.iter().all(|c| (-1..=1).contains(c)));
                let (r, rest) = coefficients.split_at(25 * 64);
                let (eu, y) = rest.split_at(28 * 64);
                let holder = SecretKey::from_seed(&[0x11; 32]);
                let mut message = wire::amount_message(500);
                for c in &mut message {
                    *c += 23;
                }
                let again = encrypt_with(
                    &[&holder.public_key(), &issuer.public_key()],
                    &message,
                    &Randomness::new(r.to_vec(), eu.to_vec(), y.to_vec()).unwrap(),
                )
                .unwrap()
                .encode();
                let joined = format!(
                    "{}{}",
                    text(&v["tx_json"], "HolderEncryptedAmount"),
                    text(&v["tx_json"], "IssuerEncryptedAmount")
                );
                assert_eq!(hex::encode_upper(&again), joined);
                // The holder decrypts the whole balance; so does the issuer.
                let enc = wire::decode_encryption(&again, 2).unwrap();
                assert_eq!(
                    holder
                        .decrypt(&wire::part_of(&enc, 0).unwrap())
                        .balance_value(),
                    500
                );
                assert_eq!(
                    issuer
                        .decrypt(&wire::part_of(&enc, 1).unwrap())
                        .balance_value(),
                    500
                );

                // The register proof of the new key, under type 254's context.
                let proof = hex::decode(text(&v, "register_proof")).unwrap();
                let context: [u8; 32] = hex::decode(text(&v, "register_context"))
                    .unwrap()
                    .try_into()
                    .unwrap();
                assert!(verify::register(&proof, &context, &holder.public_key()));

                // Signed with a receipt of the right length (no real one here: the prover is
                // not this SDK's), it is a ConfidentialMPTMigrate the model takes.
                let receipt = temp("receipt");
                std::fs::write(&receipt, vec![0u8; 223_290]).unwrap();
                let s = run(
                    &[
                        "migrate-sign",
                        "secp256k1",
                        &filled,
                        "--receipt",
                        receipt.to_str().unwrap(),
                        "--register-proof",
                        &text(&v, "register_proof"),
                        "--mptoken",
                        &m,
                        "--issuance",
                        &i,
                    ],
                    SEED,
                )
                .unwrap();
                std::fs::remove_file(&receipt).unwrap();
                assert_eq!(s["tx_json"]["TransactionType"], "ConfidentialMPTMigrate");
                assert_eq!(s["fee_drops"], "350");
                assert_eq!(s["receipt_len"], json!(223_290));
                assert_eq!(s["check"]["binding"], v["binding"]);
                #[cfg(feature = "zk-receipts")]
                assert_eq!(s["check"]["receipt"]["verified"], json!(false));
            }

            #[test]
            fn migrate_witness_refuses_what_the_program_would() {
                let x = Scalar::from(77u64);
                let issuer = SecretKey::from_seed(&[3; 32]);
                let (tx, mptoken, issuance) = ledger(&x, &issuer);
                let (t, m, i) = (tx.to_string(), mptoken.to_string(), issuance.to_string());
                let out = temp("migrate-refused");
                let o = out.to_str().unwrap();
                for (secret, why) in [
                    (
                        json!({"lattice_secret": "11".repeat(32), "ec_secret": hex::encode(x.to_bytes()),
                            "spending": 301, "inbox": 200}),
                        "amounts",
                    ),
                    (
                        json!({"lattice_secret": "11".repeat(32),
                            "ec_secret": hex::encode(Scalar::from(78u64).to_bytes()),
                            "spending": 300, "inbox": 200}),
                        "HolderEncryptionKey",
                    ),
                    (
                        json!({"ec_secret": hex::encode(x.to_bytes()), "spending": 300,
                            "inbox": 200}),
                        "lattice_secret",
                    ),
                ] {
                    let e = run(
                        &["migrate-witness", &t, &m, &i, "--out", o],
                        &secret.to_string(),
                    )
                    .unwrap_err()
                    .to_string();
                    assert!(e.contains(why), "{e}");
                    assert!(!out.exists(), "nothing written");
                }
            }
        }
    }
}
