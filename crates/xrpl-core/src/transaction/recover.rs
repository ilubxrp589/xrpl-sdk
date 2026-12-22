//! The seed proof of [`QuantumRecover`](super::models::QuantumRecover)
//! (XRPLF's `xrplf/quantum-sunset` @`49dc7caf65`): its binding, the input of
//! the program that proves it, and (the `zk-receipts` feature) its check.
//!
//! A proof is a RISC Zero succinct receipt (`risc0-zkvm` 3.2.0) of the
//! program in XRPLF's `crates/recover/guest`, image ID
//! [`IMAGE_ID`]. The program reads one form byte, the secret witness and a
//! 32-byte binding; it derives the witness's XRPL account and writes 52
//! bytes as its public output (the journal): that `AccountID` (20 bytes),
//! then the binding. The witness is a 16-byte family seed read as a
//! secp256k1 seed (form 0) or as an Ed25519 seed (form 1), or a 32-byte
//! Ed25519 secret that came from no seed (form 2) ([`guest_input`]). It is
//! never in the journal.
//!
//! The binding ties a proof to one transaction ([`binding`]):
//! SHA-512Half of `"XRPL-QuantumRecover-v1"` ‖ the server's network ID
//! (4 bytes, big-endian) ‖ `Owner` ‖ `Account` ‖ the transaction's sequence
//! or ticket (4 bytes, big-endian) (`QuantumRecover.cpp`, `bindingOf`).
//!
//! ```
//! use xrpl_core::address::decode_account_id;
//! use xrpl_core::transaction::recover;
//!
//! // XRPLF's vector of seed-proof-secp256k1.bin (SeedProof.cpp): network 0,
//! // sequence 10.
//! let owner = decode_account_id("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh")?;
//! let account = decode_account_id("rhyKhUprSx9a4hNyaEkqnH6Si6Bz8rBt67")?;
//! let binding = recover::binding(0, &owner, &account, 10);
//! assert_eq!(
//!     hex::encode_upper(binding),
//!     "521BD411451247C984C65C3C1778DDC4C7F5492992E7424978CDE965072C4267"
//! );
//! # Ok::<(), xrpl_core::CoreError>(())
//! ```

use crate::CoreError;
use serde_json::Value;

/// The largest proof `xrpld` decodes, in bytes (`kMaxRecoveryProofBytes`:
/// a succinct receipt of the program is 223,330 bytes; the limit is that
/// plus 10%).
pub const MAX_PROOF_BYTES: usize = 245_663;

/// The image ID of XRPLF's program (`crates/recover/src/lib.rs`): the
/// statement a proof proves. A receipt of any other program is refused.
pub const IMAGE_ID: [u8; 32] = [
    0xb5, 0xd9, 0x87, 0xb4, 0x0e, 0x17, 0x70, 0x1a, 0x50, 0xff, 0x49, 0x91, 0x96, 0x2e, 0xbb, 0x85,
    0x3d, 0x79, 0x03, 0xa1, 0x9d, 0x31, 0x24, 0xfc, 0xa0, 0xe3, 0xaf, 0x19, 0xff, 0xf2, 0xa4, 0x9d,
];

/// The first bytes of the message the binding hashes.
pub const BINDING_PREFIX: &[u8] = b"XRPL-QuantumRecover-v1";

/// The length of the journal: the `AccountID` and the binding.
pub const JOURNAL_BYTES: usize = 52;

/// The binding of a `QuantumRecover` from `account` for `owner` with
/// sequence (or ticket) `sequence`, on a server whose network ID is
/// `network_id` (0 on mainnet, 1 Testnet, 2 Devnet, 24100 AlphaNet: the
/// server's, which a transaction carries in `NetworkID` only above 1024).
#[must_use]
pub fn binding(network_id: u32, owner: &[u8; 20], account: &[u8; 20], sequence: u32) -> [u8; 32] {
    let mut message = Vec::with_capacity(BINDING_PREFIX.len() + 48);
    message.extend_from_slice(BINDING_PREFIX);
    message.extend_from_slice(&network_id.to_be_bytes());
    message.extend_from_slice(owner);
    message.extend_from_slice(account);
    message.extend_from_slice(&sequence.to_be_bytes());
    crate::crypto::sha512_half(&message)
}

/// [`binding`] of a `QuantumRecover` (JSON): its `Owner`, `Account`, and
/// `Sequence`, or `TicketSequence` when `Sequence` is 0 or absent.
///
/// # Errors
///
/// [`CoreError::ValidationError`] when a field is missing or not an
/// address; the address errors of [`decode_account_id`](crate::address::decode_account_id).
pub fn binding_for(tx: &Value, network_id: u32) -> Result<[u8; 32], CoreError> {
    let address = |name: &str| -> Result<[u8; 20], CoreError> {
        let text = tx
            .get(name)
            .and_then(Value::as_str)
            .ok_or_else(|| CoreError::ValidationError(format!("QuantumRecover: no {name}")))?;
        crate::address::decode_account_id(text)
    };
    let number = |name: &str| {
        tx.get(name)
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
    };
    let sequence = match (number("Sequence"), number("TicketSequence")) {
        (Some(s), _) if s != 0 => s,
        (_, Some(t)) => t,
        _ => {
            return Err(CoreError::ValidationError(
                "QuantumRecover: the binding takes Sequence or TicketSequence".into(),
            ))
        }
    };
    Ok(binding(
        network_id,
        &address("Owner")?,
        &address("Account")?,
        sequence,
    ))
}

/// The witness of a seed proof: what the program derives the account from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum WitnessForm {
    /// A 16-byte family seed, its secp256k1 key (form 0).
    Secp256k1Seed,
    /// A 16-byte family seed, its Ed25519 key (form 1).
    Ed25519Seed,
    /// A 32-byte Ed25519 secret that came from no seed (form 2).
    Ed25519Secret,
}

impl WitnessForm {
    /// The form byte.
    #[must_use]
    pub fn byte(self) -> u8 {
        match self {
            WitnessForm::Secp256k1Seed => 0,
            WitnessForm::Ed25519Seed => 1,
            WitnessForm::Ed25519Secret => 2,
        }
    }

    /// The witness's length in bytes.
    #[must_use]
    pub fn witness_len(self) -> usize {
        match self {
            WitnessForm::Secp256k1Seed | WitnessForm::Ed25519Seed => 16,
            WitnessForm::Ed25519Secret => 32,
        }
    }
}

/// The program's input (its private input, all of it secret: never
/// published): the form byte, the witness, then the binding; 49 or 65
/// bytes, as `crates/recover/guest/src/main.rs` reads it.
///
/// # Errors
///
/// [`CoreError::ValidationError`] for a witness of another length than the
/// form's.
pub fn guest_input(
    form: WitnessForm,
    witness: &[u8],
    binding: &[u8; 32],
) -> Result<zeroize::Zeroizing<Vec<u8>>, CoreError> {
    if witness.len() != form.witness_len() {
        return Err(CoreError::ValidationError(format!(
            "a {form:?} witness has {} bytes",
            form.witness_len()
        )));
    }
    let mut input = zeroize::Zeroizing::new(Vec::with_capacity(1 + witness.len() + 32));
    input.push(form.byte());
    input.extend_from_slice(witness);
    input.extend_from_slice(binding);
    Ok(input)
}

/// The check that refused a proof, in the order `xrpld`'s verifier makes
/// them (`crates/recover/src/lib.rs`, `Refusal`).
#[cfg(feature = "zk-receipts")]
#[cfg_attr(docsrs, doc(cfg(feature = "zk-receipts")))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Refusal {
    /// Empty, or longer than the limit.
    Size,
    /// The bytes are not a receipt, or a length in them passes the limit.
    Decode,
    /// A composite, Groth16 or development-mode receipt (read from the first
    /// four bytes before anything is decoded, and again after).
    Kind,
    /// The program did not end with exit code 0.
    ExitCode,
    /// The output is not 52 bytes.
    Journal,
    /// The output does not end with the binding.
    Binding,
    /// The seal does not prove the output for the image ID.
    Seal,
}

#[cfg(feature = "zk-receipts")]
pub(crate) mod zk {
    //! The receipt checks both verifiers share, as XRPLF's crates make them.

    use risc0_zkvm::{SuccinctReceiptVerifierParameters, VerifierContext};

    /// The variant index of `InnerReceipt::Succinct` in a receipt's
    /// encoding, as `bincode` writes it with a fixed width: a receipt that
    /// does not start with these four bytes is not decoded, so a composite
    /// receipt nested thousands deep never reaches the decoder's recursion.
    pub(crate) const SUCCINCT_KIND: [u8; 4] = 1u32.to_le_bytes();

    /// A context that reads no environment variable
    /// (`VerifierContext::default()` reads `RISC0_DEV_MODE`) and holds the
    /// parameters of the succinct receipt only.
    pub(crate) fn succinct_context() -> VerifierContext {
        VerifierContext::empty()
            .with_suites(VerifierContext::default_hash_suites())
            .with_succinct_verifier_parameters(SuccinctReceiptVerifierParameters::default())
    }

    /// `f`, or `None` when it panics: a panic is an answer of no.
    pub(crate) fn no_panic<T>(f: impl FnOnce() -> T) -> Option<T> {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).ok()
    }
}

/// The receipt in `proof`, or the first check that refuses it: XRPLF's
/// `decode` (succinct, exit code 0, a 52-byte journal; the seal not
/// checked), with `limit` the largest proof decoded.
#[cfg(feature = "zk-receipts")]
fn decode(proof: &[u8], limit: usize) -> Result<risc0_zkvm::Receipt, Refusal> {
    use bincode::Options;
    use risc0_zkvm::{ExitCode, InnerReceipt, Receipt};
    if proof.is_empty() || proof.len() > limit {
        return Err(Refusal::Size);
    }
    if proof.get(..4) != Some(zk::SUCCINCT_KIND.as_slice()) {
        return Err(Refusal::Kind);
    }
    let receipt: Receipt = bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .allow_trailing_bytes()
        .with_limit(u64::try_from(limit).unwrap_or(u64::MAX))
        .deserialize(proof)
        .map_err(|_| Refusal::Decode)?;
    if !matches!(receipt.inner, InnerReceipt::Succinct(_)) {
        return Err(Refusal::Kind);
    }
    let claim = receipt.claim().map_err(|_| Refusal::Seal)?;
    let claim = claim.as_value().map_err(|_| Refusal::Seal)?;
    if claim.exit_code != ExitCode::Halted(0) {
        return Err(Refusal::ExitCode);
    }
    if receipt.journal.bytes.len() != JOURNAL_BYTES {
        return Err(Refusal::Journal);
    }
    Ok(receipt)
}

/// XRPLF's `check`: the account `proof` carries, or the first check that
/// refuses it.
#[cfg(feature = "zk-receipts")]
fn check(proof: &[u8], binding: &[u8; 32], limit: usize) -> Result<[u8; 20], Refusal> {
    let receipt = decode(proof, limit)?;
    let (found, bound) = receipt.journal.bytes.split_at(20);
    if bound != binding {
        return Err(Refusal::Binding);
    }
    receipt
        .verify_with_context(
            &zk::succinct_context(),
            risc0_zkvm::sha::Digest::from(IMAGE_ID),
        )
        .map_err(|_| Refusal::Seal)?;
    let mut account = [0u8; 20];
    account.copy_from_slice(found);
    Ok(account)
}

/// The account a seed proof names, its seal not checked (`read_account` of
/// XRPLF's verifier, which `xrpld`'s `preclaim` reads first): what the
/// proof claims, not that the claim holds.
///
/// # Errors
///
/// The [`Refusal`] of the first check that refuses it (never `Binding` or
/// `Seal`). A panic inside the decoder is `Decode`.
#[cfg(feature = "zk-receipts")]
#[cfg_attr(docsrs, doc(cfg(feature = "zk-receipts")))]
pub fn read_account(proof: &[u8]) -> Result<[u8; 20], Refusal> {
    let receipt =
        zk::no_panic(|| decode(proof, MAX_PROOF_BYTES)).unwrap_or(Err(Refusal::Decode))?;
    let mut account = [0u8; 20];
    account.copy_from_slice(receipt.journal.bytes.get(..20).ok_or(Refusal::Journal)?);
    Ok(account)
}

/// Check a seed proof against `binding` as `xrpld` does (XRPLF's
/// `crates/recover`, `verify`): a succinct receipt of at most
/// [`MAX_PROOF_BYTES`] bytes (bytes after the receipt allowed), its kind
/// read before it is decoded, decoded with `bincode`'s fixed-width
/// integers under a byte limit, exit code 0, a 52-byte journal that ends
/// with `binding`, and a seal that proves it for [`IMAGE_ID`], with a
/// context that reads no environment variable. Returns the proven
/// `AccountID`.
///
/// # Errors
///
/// The [`Refusal`] of the first check that refuses it. A panic inside
/// `risc0-zkvm` is `Seal` (`xrpld` answers false either way).
#[cfg(feature = "zk-receipts")]
#[cfg_attr(docsrs, doc(cfg(feature = "zk-receipts")))]
pub fn verify(proof: &[u8], binding: &[u8; 32]) -> Result<[u8; 20], Refusal> {
    zk::no_panic(|| check(proof, binding, MAX_PROOF_BYTES)).unwrap_or(Err(Refusal::Seal))
}

/// [`verify`] with another size limit: XRPLF's own tests decode a
/// composite receipt (268,342 bytes) under twice the limit, so that its
/// kind, not its size, refuses it.
///
/// # Errors
///
/// As [`verify`].
#[cfg(feature = "zk-receipts")]
#[cfg_attr(docsrs, doc(cfg(feature = "zk-receipts")))]
pub fn verify_with_limit(
    proof: &[u8],
    binding: &[u8; 32],
    limit: usize,
) -> Result<[u8; 20], Refusal> {
    zk::no_panic(|| check(proof, binding, limit)).unwrap_or(Err(Refusal::Seal))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::address::decode_account_id;

    /// SeedProof.cpp's three vectors: network 0, sequence 10.
    #[test]
    fn bindings_are_xrplfs() {
        for (owner, account, want) in [
            (
                "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
                "rhyKhUprSx9a4hNyaEkqnH6Si6Bz8rBt67",
                "521BD411451247C984C65C3C1778DDC4C7F5492992E7424978CDE965072C4267",
            ),
            (
                "rPMh7Pi9ct699iZUTWaytJUoHcJ7cgyziK",
                "rhyKhUprSx9a4hNyaEkqnH6Si6Bz8rBt67",
                "87A1114D52505A264AC204B5A07B80E462E525488208C1DE469416315E36E52D",
            ),
            (
                "rGWrZyQqhTp9Xu7G5Pkayo7bXjH4k4QYpf",
                "rshhxAoaNhfqzBupwXQZZ4AQ5FCcp9W1hx",
                "A1C2FEEA55B2F5E618906C8418A6A15660AA336E2329A8E94400597E764130BB",
            ),
        ] {
            let (o, a) = (
                decode_account_id(owner).unwrap(),
                decode_account_id(account).unwrap(),
            );
            assert_eq!(hex::encode_upper(binding(0, &o, &a, 10)), want);
            let tx = serde_json::json!({"Owner": owner, "Account": account, "Sequence": 10});
            assert_eq!(hex::encode_upper(binding_for(&tx, 0).unwrap()), want);
            // A ticket stands for the sequence.
            let tx = serde_json::json!({"Owner": owner, "Account": account, "Sequence": 0,
                                        "TicketSequence": 10});
            assert_eq!(hex::encode_upper(binding_for(&tx, 0).unwrap()), want);
        }
    }

    #[test]
    fn the_guest_input_is_form_witness_binding() {
        let b = [9u8; 32];
        let input = guest_input(WitnessForm::Ed25519Seed, &[1; 16], &b).unwrap();
        assert_eq!(input.len(), 49);
        assert_eq!(input[0], 1);
        assert_eq!(&input[17..], &b);
        assert_eq!(
            guest_input(WitnessForm::Ed25519Secret, &[1; 32], &b)
                .unwrap()
                .len(),
            65
        );
        assert!(guest_input(WitnessForm::Secp256k1Seed, &[1; 32], &b).is_err());
    }

    /// XRPLF's crate's own tests that need its internals, on its vectors
    /// (when fetched: scripts/fetch-zk-vectors.sh).
    #[cfg(feature = "zk-receipts")]
    mod zk_receipts {
        use super::*;

        fn vector(name: &str) -> Option<Vec<u8>> {
            let path = format!("{}/tests/vectors/zk/{name}", env!("CARGO_MANIFEST_DIR"));
            let read = std::fs::read(path).ok();
            if read.is_none() && std::env::var("XRPL_ZK_VECTORS").as_deref() == Ok("required") {
                panic!("{name}: run scripts/fetch-zk-vectors.sh");
            }
            read
        }

        const SECP_BINDING: [u8; 32] = [
            0x52, 0x1B, 0xD4, 0x11, 0x45, 0x12, 0x47, 0xC9, 0x84, 0xC6, 0x5C, 0x3C, 0x17, 0x78,
            0xDD, 0xC4, 0xC7, 0xF5, 0x49, 0x29, 0x92, 0xE7, 0x42, 0x49, 0x78, 0xCD, 0xE9, 0x65,
            0x07, 0x2C, 0x42, 0x67,
        ];

        // Under twice the limit, the composite receipt is refused by its kind.
        #[test]
        fn composite_receipt_is_refused_by_its_kind_under_a_higher_limit() {
            let Some(proof) = vector("seed-proof-composite.bin") else {
                return;
            };
            assert_eq!(verify(&proof, &SECP_BINDING), Err(Refusal::Size));
            assert_eq!(
                verify_with_limit(&proof, &SECP_BINDING, 2 * MAX_PROOF_BYTES),
                Err(Refusal::Kind)
            );
        }

        #[test]
        fn output_of_another_length_is_refused() {
            let Some(proof) = vector("seed-proof-secp256k1.bin") else {
                return;
            };
            let mut receipt: risc0_zkvm::Receipt = bincode::deserialize(&proof).unwrap();
            receipt.journal.bytes.push(0);
            let longer = bincode::serialize(&receipt).unwrap();
            assert_eq!(verify(&longer, &SECP_BINDING), Err(Refusal::Journal));
        }

        // read_account says what a proof claims; only verify says it holds.
        #[test]
        fn read_account_checks_no_seal() {
            let Some(mut proof) = vector("seed-proof-secp256k1.bin") else {
                return;
            };
            let owner = decode_account_id("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh").unwrap();
            assert_eq!(read_account(&proof), Ok(owner));
            assert_eq!(verify(&proof, &SECP_BINDING), Ok(owner));
            proof[100] ^= 1;
            assert_eq!(read_account(&proof), Ok(owner));
            assert_eq!(verify(&proof, &SECP_BINDING), Err(Refusal::Seal));
            for name in [
                "seed-proof-fake.bin",
                "seed-proof-composite.bin",
                "seed-proof-groth16.bin",
                "seed-proof-exit-code.bin",
            ] {
                assert!(read_account(&vector(name).unwrap()).is_err(), "{name}");
            }
            assert!(read_account(&[]).is_err());
        }

        // RISC0_DEV_MODE makes the vendor's default verifier take a fake receipt; this
        // verifier reads no environment.
        #[test]
        fn dev_mode_variable_changes_no_answer() {
            let (Some(fake), Some(secp)) = (
                vector("seed-proof-fake.bin"),
                vector("seed-proof-secp256k1.bin"),
            ) else {
                return;
            };
            let saved = std::env::var("RISC0_DEV_MODE").ok();
            for value in [None, Some("1")] {
                match value {
                    Some(v) => std::env::set_var("RISC0_DEV_MODE", v),
                    None => std::env::remove_var("RISC0_DEV_MODE"),
                }
                assert_eq!(verify(&fake, &SECP_BINDING), Err(Refusal::Kind));
                assert!(verify(&secp, &SECP_BINDING).is_ok());
            }
            match saved {
                Some(v) => std::env::set_var("RISC0_DEV_MODE", v),
                None => std::env::remove_var("RISC0_DEV_MODE"),
            }
        }

        #[test]
        fn eight_threads_agree() {
            let Some(proof) = vector("seed-proof-secp256k1.bin") else {
                return;
            };
            let owner = decode_account_id("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh").unwrap();
            std::thread::scope(|s| {
                let handles: Vec<_> = (0..8)
                    .map(|_| s.spawn(|| verify(&proof, &SECP_BINDING)))
                    .collect();
                for h in handles {
                    assert_eq!(h.join().unwrap(), Ok(owner));
                }
            });
        }
    }
}
