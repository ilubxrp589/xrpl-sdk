//! The receipt of `ConfidentialMPTMigrate` (254, the
//! `ConfidentialMPTMigration` amendment; XRPLF's
//! `xrplf/confidential-balance-move` @`fb83da2288`): its binding, the input
//! of the program that proves it, and (the `zk-receipts` feature) its check.
//!
//! The transaction moves a holder's EC-ElGamal confidential balance to a
//! lattice one. Its `ZKProof` is a RISC Zero succinct receipt of exactly
//! [`RECEIPT_BYTES`] bytes, then the register proof of the new lattice key
//! (1 to 49,152 bytes; its context is [`register_context`]). The receipt is
//! of the program in XRPLF's `crates/migrate/guest` (image ID
//! [`IMAGE_ID`]), which checks that the new Lether ciphertext holds the sum
//! of the stored spending and inbox amounts, and writes one output: the
//! 32-byte binding ([`binding`], `getMigrateBinding` of
//! `ConfidentialTransfer.cpp`).
//!
//! The binding is SHA-256 of [`DOMAIN`] and the program's public input
//! ([`public_input`], 28,357 bytes): the context (SHA-512Half of type 254 ‖
//! `Account` ‖ the issuance ‖ the sequence ‖ the MPToken's
//! `ConfidentialBalanceVersion`), the MPToken's stored EC key, spending and
//! inbox (33, 66, 66 bytes), the transaction's new `HolderEncryptionKey`
//! (8,800), the issuance's lattice `IssuerEncryptionKey` (8,800), the
//! transaction's `HolderEncryptedAmount` (10,208: the shared part c and the
//! holder's part) and `IssuerEncryptedAmount` (352). The program's secret
//! input follows the public one ([`SECRET_INPUT_BYTES`], 3,568 bytes): the
//! EC private key x (32, big-endian), the two amounts (8 and 8,
//! little-endian), and the encryption's ternary randomness r, e_u and y
//! (25, 28 and 2 polynomials of 64 signed bytes).

use crate::CoreError;
use serde_json::Value;
use sha2::{Digest, Sha256};

/// The 30 bytes the binding's hash starts with.
pub const DOMAIN: &[u8; 30] = b"XRPL-ConfidentialMPTMigrate-v1";

/// `ttCONFIDENTIAL_MPT_MIGRATE`.
pub const TRANSACTION_TYPE_CODE: u16 = 254;

/// The length of every serialized receipt of the program
/// (`kMigrateReceiptLength`); a receipt of another length is refused before
/// anything is decoded.
pub const RECEIPT_BYTES: usize = 223_290;

/// The largest register proof (`kLatticeMaxProofLength`).
pub const MAX_REGISTER_PROOF_BYTES: usize = 49_152;

/// The image ID of XRPLF's program (`crates/migrate/src/lib.rs`).
pub const IMAGE_ID: [u8; 32] = [
    0x6b, 0xad, 0x08, 0x94, 0x81, 0x5e, 0x8f, 0xd6, 0xac, 0x79, 0x38, 0x8a, 0x59, 0x77, 0xa5, 0xc8,
    0x22, 0x8c, 0x67, 0xe6, 0x71, 0x51, 0x5c, 0x3b, 0x4c, 0x6b, 0xdf, 0x29, 0x94, 0xe3, 0xcc, 0x6b,
];

/// The length of the program's public input.
pub const PUBLIC_INPUT_BYTES: usize = 28_357;

/// The length of the program's secret input (it follows the public one).
pub const SECRET_INPUT_BYTES: usize = 3_568;

/// The lengths of the fields the binding hashes after the context, in order.
const FIELD_BYTES: [(&str, usize); 7] = [
    ("the MPToken's HolderEncryptionKey", 33),
    ("the MPToken's ConfidentialBalanceSpending", 66),
    ("the MPToken's ConfidentialBalanceInbox", 66),
    ("the transaction's HolderEncryptionKey", 8_800),
    ("the issuance's IssuerEncryptionKey", 8_800),
    ("the transaction's HolderEncryptedAmount", 10_208),
    ("the transaction's IssuerEncryptedAmount", 352),
];

/// The bytes a binding hashes after its context: the stored EC values of
/// the MPToken, the new lattice key, the issuer's lattice key and the new
/// encryption.
#[derive(Debug, Clone, Copy)]
pub struct MigrateFields<'a> {
    /// The MPToken's `HolderEncryptionKey` (the EC key, 33 bytes).
    pub stored_key: &'a [u8],
    /// The MPToken's `ConfidentialBalanceSpending` (66 bytes).
    pub spending: &'a [u8],
    /// The MPToken's `ConfidentialBalanceInbox` (66 bytes).
    pub inbox: &'a [u8],
    /// The transaction's `HolderEncryptionKey` (the lattice key, 8,800 bytes).
    pub new_key: &'a [u8],
    /// The issuance's `IssuerEncryptionKey` (a lattice key, 8,800 bytes).
    pub issuer_key: &'a [u8],
    /// The transaction's `HolderEncryptedAmount` (10,208 bytes).
    pub holder_amount: &'a [u8],
    /// The transaction's `IssuerEncryptedAmount` (352 bytes).
    pub issuer_amount: &'a [u8],
}

impl MigrateFields<'_> {
    fn in_order(&self) -> [&[u8]; 7] {
        [
            self.stored_key,
            self.spending,
            self.inbox,
            self.new_key,
            self.issuer_key,
            self.holder_amount,
            self.issuer_amount,
        ]
    }
}

/// The context of a migrate: SHA-512Half of 254 (2 bytes) ‖ `account` ‖
/// `issuance` ‖ `sequence` ‖ `version` (the MPToken's
/// `ConfidentialBalanceVersion`, 0 when absent), big-endian: 54 bytes.
#[must_use]
pub fn context(account: &[u8; 20], issuance: &[u8; 24], sequence: u32, version: u32) -> [u8; 32] {
    let mut message = Vec::with_capacity(54);
    message.extend_from_slice(&TRANSACTION_TYPE_CODE.to_be_bytes());
    message.extend_from_slice(account);
    message.extend_from_slice(issuance);
    message.extend_from_slice(&sequence.to_be_bytes());
    message.extend_from_slice(&version.to_be_bytes());
    crate::crypto::sha512_half(&message)
}

/// The context of the register proof of the new key
/// (`getRegisterContextHash(ttCONFIDENTIAL_MPT_MIGRATE, …)`): SHA-512Half of
/// 254 ‖ `account` ‖ `issuance` ‖ `sequence` (50 bytes), as a first
/// Convert's with its own type.
#[must_use]
pub fn register_context(account: &[u8; 20], issuance: &[u8; 24], sequence: u32) -> [u8; 32] {
    let mut message = Vec::with_capacity(50);
    message.extend_from_slice(&TRANSACTION_TYPE_CODE.to_be_bytes());
    message.extend_from_slice(account);
    message.extend_from_slice(issuance);
    message.extend_from_slice(&sequence.to_be_bytes());
    crate::crypto::sha512_half(&message)
}

/// The program's public input: `context` and the seven fields, each of its
/// length (`getMigrateBinding` hashes no length, so each is checked here).
///
/// # Errors
///
/// [`CoreError::ValidationError`] naming the first field of another length.
pub fn public_input(context: &[u8; 32], fields: &MigrateFields<'_>) -> Result<Vec<u8>, CoreError> {
    let mut input = Vec::with_capacity(PUBLIC_INPUT_BYTES);
    input.extend_from_slice(context);
    for (bytes, (name, len)) in fields.in_order().into_iter().zip(FIELD_BYTES) {
        if bytes.len() != len {
            return Err(CoreError::ValidationError(format!(
                "ConfidentialMPTMigrate: {name} has {} bytes, not {len}",
                bytes.len()
            )));
        }
        input.extend_from_slice(bytes);
    }
    Ok(input)
}

/// The binding: SHA-256 of [`DOMAIN`] and [`public_input`].
///
/// # Errors
///
/// As [`public_input`].
pub fn binding(context: &[u8; 32], fields: &MigrateFields<'_>) -> Result<[u8; 32], CoreError> {
    let input = public_input(context, fields)?;
    let mut hasher = Sha256::new();
    hasher.update(DOMAIN);
    hasher.update(&input);
    Ok(hasher.finalize().into())
}

/// The ledger and transaction values a binding reads, from JSON.
fn hex_field(v: &Value, name: &str, what: &str) -> Result<Vec<u8>, CoreError> {
    let text = v
        .get(name)
        .and_then(Value::as_str)
        .ok_or_else(|| CoreError::ValidationError(format!("{what} has no {name}")))?;
    hex::decode(text).map_err(|_| CoreError::ValidationError(format!("{what}: {name} is not hex")))
}

fn u32_field(v: &Value, name: &str) -> Option<u32> {
    v.get(name).and_then(|x| {
        x.as_u64()
            .or_else(|| x.as_str().and_then(|s| s.parse().ok()))
            .and_then(|n| u32::try_from(n).ok())
    })
}

/// [`binding`] of a `ConfidentialMPTMigrate` (JSON) against the holder's
/// `MPToken` and the `MPTokenIssuance` (ledger entries, JSON), as `xrpld`
/// computes it in `preclaim`.
///
/// # Errors
///
/// [`CoreError::ValidationError`] for a missing or malformed field; the
/// address errors of `Account`.
pub fn binding_for(tx: &Value, issuance: &Value, mptoken: &Value) -> Result<[u8; 32], CoreError> {
    let account = crate::address::decode_account_id(
        tx.get("Account")
            .and_then(Value::as_str)
            .ok_or_else(|| CoreError::ValidationError("the transaction has no Account".into()))?,
    )?;
    let issuance_id: [u8; 24] = hex_field(tx, "MPTokenIssuanceID", "the transaction")?
        .try_into()
        .map_err(|_| CoreError::ValidationError("MPTokenIssuanceID is 24 bytes".into()))?;
    let sequence = match (u32_field(tx, "Sequence"), u32_field(tx, "TicketSequence")) {
        (Some(s), _) if s != 0 => s,
        (_, Some(t)) => t,
        _ => {
            return Err(CoreError::ValidationError(
                "the binding takes the transaction's Sequence or TicketSequence".into(),
            ))
        }
    };
    let version = u32_field(mptoken, "ConfidentialBalanceVersion").unwrap_or(0);
    let ctx = context(&account, &issuance_id, sequence, version);
    let stored_key = hex_field(mptoken, "HolderEncryptionKey", "the MPToken")?;
    let spending = hex_field(mptoken, "ConfidentialBalanceSpending", "the MPToken")?;
    let inbox = hex_field(mptoken, "ConfidentialBalanceInbox", "the MPToken")?;
    let new_key = hex_field(tx, "HolderEncryptionKey", "the transaction")?;
    let issuer_key = hex_field(issuance, "IssuerEncryptionKey", "the MPTokenIssuance")?;
    let holder_amount = hex_field(tx, "HolderEncryptedAmount", "the transaction")?;
    let issuer_amount = hex_field(tx, "IssuerEncryptedAmount", "the transaction")?;
    binding(
        &ctx,
        &MigrateFields {
            stored_key: &stored_key,
            spending: &spending,
            inbox: &inbox,
            new_key: &new_key,
            issuer_key: &issuer_key,
            holder_amount: &holder_amount,
            issuer_amount: &issuer_amount,
        },
    )
}

/// `ZKProof` split as `xrpld` splits it: the receipt (the first
/// [`RECEIPT_BYTES`]) and the register proof (the rest, 1 to 49,152
/// bytes). `None` for another length (`temMALFORMED`).
#[must_use]
pub fn split_proof(zk_proof: &[u8]) -> Option<(&[u8], &[u8])> {
    let rest = zk_proof.len().checked_sub(RECEIPT_BYTES)?;
    if rest == 0 || rest > MAX_REGISTER_PROOF_BYTES {
        return None;
    }
    Some(zk_proof.split_at(RECEIPT_BYTES))
}

/// Check a receipt against `binding` as `xrpld` does (XRPLF's
/// `crates/migrate`, `verify`): exactly [`RECEIPT_BYTES`] bytes and a
/// 32-byte binding before any decode; the succinct kind read from the first
/// four bytes before the decode; decoded with `bincode`'s fixed-width
/// integers under a byte limit with no byte after the receipt; a journal
/// that is the binding; exit code 0; and a seal that proves it for
/// [`IMAGE_ID`] with a context that reads no environment variable and holds
/// the succinct parameters only. A panic inside is a no.
#[cfg(feature = "zk-receipts")]
#[cfg_attr(docsrs, doc(cfg(feature = "zk-receipts")))]
#[must_use]
pub fn verify_receipt(receipt: &[u8], binding: &[u8]) -> bool {
    use super::recover::zk;
    zk::no_panic(|| check(receipt, binding)).unwrap_or(false)
}

#[cfg(feature = "zk-receipts")]
fn check(receipt: &[u8], binding: &[u8]) -> bool {
    use super::recover::zk;
    use bincode::Options;
    use risc0_zkvm::{ExitCode, Receipt};
    if receipt.len() != RECEIPT_BYTES || binding.len() != 32 {
        return false;
    }
    if !receipt.starts_with(&zk::SUCCINCT_KIND) {
        return false;
    }
    let Ok(receipt) = bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .reject_trailing_bytes()
        .with_limit(u64::try_from(RECEIPT_BYTES).unwrap_or(u64::MAX))
        .deserialize::<Receipt>(receipt)
    else {
        return false;
    };
    if receipt.journal.bytes != binding {
        return false;
    }
    let Ok(claim) = receipt.claim() else {
        return false;
    };
    if !matches!(claim.as_value(), Ok(claim) if claim.exit_code == ExitCode::Halted(0)) {
        return false;
    }
    receipt
        .verify_with_context(
            &zk::succinct_context(),
            risc0_zkvm::sha::Digest::from(IMAGE_ID),
        )
        .is_ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn fields<'a>(parts: &'a [Vec<u8>; 7]) -> MigrateFields<'a> {
        MigrateFields {
            stored_key: &parts[0],
            spending: &parts[1],
            inbox: &parts[2],
            new_key: &parts[3],
            issuer_key: &parts[4],
            holder_amount: &parts[5],
            issuer_amount: &parts[6],
        }
    }

    fn parts() -> [Vec<u8>; 7] {
        FIELD_BYTES.map(|(_, len)| vec![u8::try_from(len % 251).unwrap(); len])
    }

    /// The program's layout: 32 + 33 + 66 + 66 + 8,800 + 8,800 + 10,208 + 352.
    #[test]
    fn the_public_input_is_the_programs() {
        let p = parts();
        let ctx = [7u8; 32];
        let input = public_input(&ctx, &fields(&p)).unwrap();
        assert_eq!(input.len(), PUBLIC_INPUT_BYTES);
        assert_eq!(&input[..32], &ctx);
        assert_eq!(&input[32..65], &p[0][..]);
        assert_eq!(&input[28_357 - 352..], &p[6][..]);
        let want: [u8; 32] = Sha256::new()
            .chain_update(DOMAIN)
            .chain_update(&input)
            .finalize()
            .into();
        assert_eq!(binding(&ctx, &fields(&p)).unwrap(), want);
        // A field of another length is refused: no length is hashed.
        for i in 0..7 {
            let mut q = parts();
            q[i].pop();
            assert!(public_input(&ctx, &fields(&q)).is_err(), "field {i}");
        }
        // 32 + 8 + 8 + (25 + 28 + 2) × 64.
        assert_eq!(SECRET_INPUT_BYTES, 32 + 8 + 8 + 55 * 64);
    }

    #[test]
    fn the_contexts_are_their_hashes() {
        let (a, i) = ([1u8; 20], [2u8; 24]);
        let mut m = vec![0x00, 0xFE];
        m.extend_from_slice(&a);
        m.extend_from_slice(&i);
        m.extend_from_slice(&5u32.to_be_bytes());
        assert_eq!(register_context(&a, &i, 5), crate::crypto::sha512_half(&m));
        m.extend_from_slice(&9u32.to_be_bytes());
        assert_eq!(context(&a, &i, 5, 9), crate::crypto::sha512_half(&m));
    }

    #[test]
    fn zk_proof_splits_after_the_receipt() {
        assert!(split_proof(&vec![0; RECEIPT_BYTES]).is_none());
        assert_eq!(split_proof(&vec![0; RECEIPT_BYTES + 1]).unwrap().1.len(), 1);
        assert!(split_proof(&vec![0; RECEIPT_BYTES + MAX_REGISTER_PROOF_BYTES]).is_some());
        assert!(split_proof(&vec![0; RECEIPT_BYTES + MAX_REGISTER_PROOF_BYTES + 1]).is_none());
        assert!(split_proof(&[]).is_none());
    }

    /// A binding that is not 32 bytes is refused before anything is read.
    #[cfg(feature = "zk-receipts")]
    #[test]
    fn a_binding_of_another_length_is_refused() {
        assert!(!verify_receipt(&vec![0; RECEIPT_BYTES], &[0; 31]));
        assert!(!verify_receipt(&vec![0; RECEIPT_BYTES], &[]));
    }
}
