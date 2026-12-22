//! The confidential MPT transactions in their lattice form: XRPLF's
//! `ConfidentialTransferLattice` amendment (`xrpld` `5f17c29`, AlphaNet's
//! build `3.5.0-alphanet.3+5f17c29`), the `lattice` feature.
//!
//! Under that amendment the confidential transactions keep their names and
//! numbers, but carry lattice keys, ciphertexts and proofs (XRPLF/lether)
//! where the EC forms carry ElGamal ciphertexts and Schnorr or Bulletproof
//! proofs, and some fields change from required to optional (AlphaNet's
//! `server_definitions` `42FEACC3…`, and `2E6A6538…` of `c755b98`). The
//! generated models ([`Tx`]) keep the EC forms of `rippled` 3.5.0; these
//! are the lattice forms, read and checked on their own ([`LatticeTx`]):
//!
//! | Type | Code | Struct | Carries |
//! |---|---|---|---|
//! | `MPTokenIssuanceSet` | 56 | [`LatticeIssuanceSet`] | the issuer's key (8,800 bytes) and its register proof |
//! | `ConfidentialMPTConvert` | 85 | [`LatticeConvert`] | a public amount; the first one, the holder's key and its register proof |
//! | `ConfidentialMPTMergeInbox` | 86 | [`LatticeMergeInbox`] | nothing, or a refresh: a 2-part encryption and its proof |
//! | `ConfidentialMPTConvertBack` | 87 | [`LatticeConvertBack`] | a public amount and its proof |
//! | `ConfidentialMPTSend` | 88 | [`LatticeSend`] | a 3-part encryption (sender, destination, issuer) and its proof |
//! | `ConfidentialMPTClawback` | 89 | [`LatticeClawback`] | a public amount; the proof, then the 64-byte message |
//! | `ConfidentialMPTMigrate` | 254 | [`LatticeMigrate`] | the move of an EC balance: a new key, a 2-part encryption, a receipt and a register proof |
//!
//! `ConfidentialMPTMigrate` is AlphaNet's `c755b98` (XRPLF's
//! `xrplf/confidential-balance-move` @`fb83da2288`, the
//! `ConfidentialMPTMigration` amendment, not enabled there on 2026-12-21):
//! it needs `ConfidentialTransferLattice` too, and it is lattice only.
//!
//! `ConfidentialMPTMirrorUpdate` (92) and `ConfidentialMPTHolderKeyUpdate`
//! (93) are disabled under the amendment (`temDISABLED`):
//! [`LatticeTx::from_value`] refuses them.
//!
//! [`LatticeTx::validate`] makes the checks `xrpld`'s preflight makes, each
//! refused with the `tem` code `xrpld` returns ([`TemCode`]), so that what
//! the network would refuse is refused before it is signed: the sizes of
//! keys (8,800 bytes), ciphertexts (10,208), parts (352), joined
//! encryptions (10,912 and 10,560) and messages (64, each byte ≤ 46), every
//! coefficient below q, proofs of 1 to 49,152 bytes, amounts of at most
//! 2³² − 1, a key only with its proof, and no EC field.
//!
//! The JSON these write is what [`autofill`, the signers and the
//! encoder](crate::transaction) take, with AlphaNet's numbers
//! ([`Definitions::alphanet`](crate::codec::Definitions::alphanet)); the
//! fees under the amendment are [`FeeRules`](crate::transaction::cost::FeeRules)'.

use super::{dropped_paths, Common};
use crate::types::{Hash192, Hash256};
use crate::CoreError;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `MPTokenIssuanceSet` (56) in its lattice form: the issuer publishes its
/// lattice key (`IssuerEncryptionKey`) with a register proof (`ZKProof`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LatticeIssuanceSet {
    /// The fields every transaction has.
    #[serde(flatten)]
    pub common: Common,
    /// The issuance (`MPTokenIssuanceID`). Required.
    #[serde(rename = "MPTokenIssuanceID")]
    pub mp_token_issuance_id: Hash192,
    /// `Holder`. Optional.
    #[serde(rename = "Holder", default, skip_serializing_if = "Option::is_none")]
    pub holder: Option<String>,
    /// `DomainID`. Optional.
    #[serde(rename = "DomainID", default, skip_serializing_if = "Option::is_none")]
    pub domain_id: Option<Hash256>,
    /// `MPTokenMetadata` (hex). Optional.
    #[serde(
        rename = "MPTokenMetadata",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub mp_token_metadata: Option<String>,
    /// `MPTokenSchema` (hex; AlphaNet's Blob 251). Optional.
    #[serde(
        rename = "MPTokenSchema",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub mp_token_schema: Option<String>,
    /// `TransferFee`. Optional.
    #[serde(
        rename = "TransferFee",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub transfer_fee: Option<u16>,
    /// `ImmutableFlags`. Optional.
    #[serde(
        rename = "ImmutableFlags",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub immutable_flags: Option<u32>,
    /// The issuer's lattice public key (8,800 bytes, hex). Optional; with
    /// `ZKProof`.
    #[serde(
        rename = "IssuerEncryptionKey",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub issuer_encryption_key: Option<String>,
    /// `AuditorEncryptionKey`: refused under the amendment. Optional.
    #[serde(
        rename = "AuditorEncryptionKey",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub auditor_encryption_key: Option<String>,
    /// The register proof of `IssuerEncryptionKey` (hex). Optional.
    #[serde(rename = "ZKProof", default, skip_serializing_if = "Option::is_none")]
    pub zk_proof: Option<String>,
}

/// `ConfidentialMPTConvert` (85) in its lattice form: `MPTAmount` moves
/// from the public balance into the confidential inbox. The first Convert
/// of a holder registers its lattice key (`HolderEncryptionKey`) with a
/// register proof (`ZKProof`); later ones carry neither.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LatticeConvert {
    /// The fields every transaction has.
    #[serde(flatten)]
    pub common: Common,
    /// The issuance. Required.
    #[serde(rename = "MPTokenIssuanceID")]
    pub mp_token_issuance_id: Hash192,
    /// The amount (base 10, at most 2³² − 1). Required.
    #[serde(rename = "MPTAmount")]
    pub mpt_amount: String,
    /// The holder's lattice public key (8,800 bytes, hex). Optional.
    #[serde(
        rename = "HolderEncryptionKey",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub holder_encryption_key: Option<String>,
    /// An EC field: refused under the amendment.
    #[serde(
        rename = "HolderEncryptedAmount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub holder_encrypted_amount: Option<String>,
    /// An EC field: refused under the amendment.
    #[serde(
        rename = "IssuerEncryptedAmount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub issuer_encrypted_amount: Option<String>,
    /// An EC field: refused under the amendment.
    #[serde(
        rename = "AuditorEncryptedAmount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub auditor_encrypted_amount: Option<String>,
    /// An EC field: refused under the amendment.
    #[serde(
        rename = "BlindingFactor",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub blinding_factor: Option<Hash256>,
    /// The register proof of `HolderEncryptionKey` (hex). Optional.
    #[serde(rename = "ZKProof", default, skip_serializing_if = "Option::is_none")]
    pub zk_proof: Option<String>,
}

/// `ConfidentialMPTMergeInbox` (86) in its lattice form: the inbox joins
/// the spending balance. Plain, it carries nothing more; as a refresh, the
/// holder's and the issuer's fresh ciphertexts of the merged balance
/// (`HolderEncryptedAmount` 10,208 bytes ‖ `IssuerEncryptedAmount` 352, one
/// 2-part encryption) and their proof, all three or none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LatticeMergeInbox {
    /// The fields every transaction has.
    #[serde(flatten)]
    pub common: Common,
    /// The issuance. Required.
    #[serde(rename = "MPTokenIssuanceID")]
    pub mp_token_issuance_id: Hash192,
    /// A refresh's c ‖ holder part (10,208 bytes, hex). Optional.
    #[serde(
        rename = "HolderEncryptedAmount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub holder_encrypted_amount: Option<String>,
    /// A refresh's issuer part (352 bytes, hex). Optional.
    #[serde(
        rename = "IssuerEncryptedAmount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub issuer_encrypted_amount: Option<String>,
    /// A refresh's proof (hex). Optional.
    #[serde(rename = "ZKProof", default, skip_serializing_if = "Option::is_none")]
    pub zk_proof: Option<String>,
}

/// `ConfidentialMPTConvertBack` (87) in its lattice form: `MPTAmount`
/// moves from the confidential spending balance back to the public one,
/// with a proof that the balance holds it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LatticeConvertBack {
    /// The fields every transaction has.
    #[serde(flatten)]
    pub common: Common,
    /// The issuance. Required.
    #[serde(rename = "MPTokenIssuanceID")]
    pub mp_token_issuance_id: Hash192,
    /// The amount (base 10, 1 to 2³² − 1). Required.
    #[serde(rename = "MPTAmount")]
    pub mpt_amount: String,
    /// The proof (hex). Required.
    #[serde(rename = "ZKProof")]
    pub zk_proof: String,
    /// An EC field: refused under the amendment.
    #[serde(
        rename = "HolderEncryptedAmount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub holder_encrypted_amount: Option<String>,
    /// An EC field: refused under the amendment.
    #[serde(
        rename = "IssuerEncryptedAmount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub issuer_encrypted_amount: Option<String>,
    /// An EC field: refused under the amendment.
    #[serde(
        rename = "AuditorEncryptedAmount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub auditor_encrypted_amount: Option<String>,
    /// An EC field: refused under the amendment.
    #[serde(
        rename = "BlindingFactor",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub blinding_factor: Option<Hash256>,
    /// An EC field: refused under the amendment.
    #[serde(
        rename = "BalanceCommitment",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub balance_commitment: Option<String>,
}

/// `ConfidentialMPTSend` (88) in its lattice form: one encryption of the
/// amount to the sender (as −m), the destination and the issuer
/// (`SenderEncryptedAmount` = c ‖ the sender's part, 10,208 bytes;
/// `DestinationEncryptedAmount` and `IssuerEncryptedAmount`, 352 each) and
/// its proof.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LatticeSend {
    /// The fields every transaction has.
    #[serde(flatten)]
    pub common: Common,
    /// The issuance. Required.
    #[serde(rename = "MPTokenIssuanceID")]
    pub mp_token_issuance_id: Hash192,
    /// The destination. Required.
    #[serde(rename = "Destination")]
    pub destination: String,
    /// c ‖ the sender's part (10,208 bytes, hex). Required.
    #[serde(rename = "SenderEncryptedAmount")]
    pub sender_encrypted_amount: String,
    /// The destination's part (352 bytes, hex). Required.
    #[serde(rename = "DestinationEncryptedAmount")]
    pub destination_encrypted_amount: String,
    /// The issuer's part (352 bytes, hex). Required.
    #[serde(rename = "IssuerEncryptedAmount")]
    pub issuer_encrypted_amount: String,
    /// The proof (hex). Required.
    #[serde(rename = "ZKProof")]
    pub zk_proof: String,
    /// `DestinationTag`. Optional.
    #[serde(
        rename = "DestinationTag",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub destination_tag: Option<u32>,
    /// `CredentialIDs`. Optional.
    #[serde(
        rename = "CredentialIDs",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub credential_ids: Option<Vec<Hash256>>,
    /// An EC field: refused under the amendment.
    #[serde(
        rename = "AuditorEncryptedAmount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub auditor_encrypted_amount: Option<String>,
    /// An EC field: refused under the amendment.
    #[serde(
        rename = "AmountCommitment",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub amount_commitment: Option<String>,
    /// An EC field: refused under the amendment.
    #[serde(
        rename = "BalanceCommitment",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub balance_commitment: Option<String>,
}

/// `ConfidentialMPTClawback` (89) in its lattice form: the issuer takes
/// `MPTAmount` from `Holder`'s confidential balance. `ZKProof` is the proof
/// followed by the 64-byte message the holder's mirror decrypts to, whose
/// value is the amount.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LatticeClawback {
    /// The fields every transaction has.
    #[serde(flatten)]
    pub common: Common,
    /// The issuance. Required.
    #[serde(rename = "MPTokenIssuanceID")]
    pub mp_token_issuance_id: Hash192,
    /// The holder. Required.
    #[serde(rename = "Holder")]
    pub holder: String,
    /// The amount (base 10, 1 to 2³² − 1). Required.
    #[serde(rename = "MPTAmount")]
    pub mpt_amount: String,
    /// The proof ‖ the 64-byte message (hex). Required.
    #[serde(rename = "ZKProof")]
    pub zk_proof: String,
}

/// `ConfidentialMPTMigrate` (254): a holder moves its EC-ElGamal
/// confidential balance (an EC key, spending and inbox) to a lattice one: a
/// new lattice key and one fresh encryption of the whole balance to it and
/// to the issuer's lattice key. `ZKProof` is a RISC Zero receipt of exactly
/// 223,290 bytes that the encryption holds the EC balance
/// ([`migrate`](crate::transaction::migrate)), then the register proof of
/// the new key (context: 254 ‖ account ‖ issuance ‖ sequence). It costs 35
/// base fees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LatticeMigrate {
    /// The fields every transaction has.
    #[serde(flatten)]
    pub common: Common,
    /// The issuance. Required.
    #[serde(rename = "MPTokenIssuanceID")]
    pub mp_token_issuance_id: Hash192,
    /// The holder's new lattice public key (8,800 bytes, hex). Required.
    #[serde(rename = "HolderEncryptionKey")]
    pub holder_encryption_key: String,
    /// The encryption's shared part and the holder's part (10,208 bytes,
    /// hex). Required.
    #[serde(rename = "HolderEncryptedAmount")]
    pub holder_encrypted_amount: String,
    /// The issuer's part (352 bytes, hex). Required.
    #[serde(rename = "IssuerEncryptedAmount")]
    pub issuer_encrypted_amount: String,
    /// The receipt ‖ the register proof (hex). Required.
    #[serde(rename = "ZKProof")]
    pub zk_proof: String,
}

/// A confidential transaction in its lattice form.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum LatticeTx {
    /// `MPTokenIssuanceSet` (56).
    IssuanceSet(LatticeIssuanceSet),
    /// `ConfidentialMPTConvert` (85).
    Convert(LatticeConvert),
    /// `ConfidentialMPTMergeInbox` (86).
    MergeInbox(LatticeMergeInbox),
    /// `ConfidentialMPTConvertBack` (87).
    ConvertBack(LatticeConvertBack),
    /// `ConfidentialMPTSend` (88).
    Send(LatticeSend),
    /// `ConfidentialMPTClawback` (89).
    Clawback(LatticeClawback),
    /// `ConfidentialMPTMigrate` (254).
    Migrate(LatticeMigrate),
}

/// The `tem` code `xrpld` refuses a malformed lattice transaction with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TemCode {
    /// `temMALFORMED`.
    Malformed,
    /// `temBAD_AMOUNT`.
    BadAmount,
    /// `temBAD_CIPHERTEXT`.
    BadCiphertext,
    /// `temDISABLED`.
    Disabled,
}

impl TemCode {
    /// The code as `xrpld` names it (`"temMALFORMED"`, …).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            TemCode::Malformed => "temMALFORMED",
            TemCode::BadAmount => "temBAD_AMOUNT",
            TemCode::BadCiphertext => "temBAD_CIPHERTEXT",
            TemCode::Disabled => "temDISABLED",
        }
    }
}

impl core::fmt::Display for TemCode {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Why a lattice transaction is refused: the `tem` code and the rule.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct LatticeRefusal {
    /// The transaction type.
    pub transaction_type: &'static str,
    /// The code `xrpld` refuses it with.
    pub code: TemCode,
    /// The rule broken.
    pub message: String,
}

impl core::fmt::Display for LatticeRefusal {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "{}: {} ({})",
            self.transaction_type, self.message, self.code
        )
    }
}

impl std::error::Error for LatticeRefusal {}

impl From<LatticeRefusal> for CoreError {
    fn from(refusal: LatticeRefusal) -> Self {
        CoreError::ValidationError(refusal.to_string())
    }
}

/// The largest MPT amount (`kMaxMpTokenAmount`).
const MAX_MPT_AMOUNT: u64 = 0x7FFF_FFFF_FFFF_FFFF;

/// The transaction types 92 and 93, which the lattice amendment disables.
const DISABLED: [&str; 2] = [
    "ConfidentialMPTMirrorUpdate",
    "ConfidentialMPTHolderKeyUpdate",
];

/// Checks of one transaction, refusing with its type's name.
struct Check(&'static str);

impl Check {
    fn refuse<T>(&self, code: TemCode, message: impl Into<String>) -> Result<T, LatticeRefusal> {
        Err(LatticeRefusal {
            transaction_type: self.0,
            code,
            message: message.into(),
        })
    }

    /// Refuse with `code` when `bad`.
    fn ensure(&self, ok: bool, code: TemCode, message: &str) -> Result<(), LatticeRefusal> {
        if ok {
            Ok(())
        } else {
            self.refuse(code, message)
        }
    }

    fn account(&self, address: &str, field: &str) -> Result<[u8; 20], LatticeRefusal> {
        crate::address::decode_account_id(address)
            .or_else(|_| self.refuse(TemCode::Malformed, format!("{field} is not an address")))
    }

    fn bytes(&self, hex_text: &str, field: &str) -> Result<Vec<u8>, LatticeRefusal> {
        hex::decode(hex_text)
            .or_else(|_| self.refuse(TemCode::Malformed, format!("{field} is not hex")))
    }

    /// `MPTAmount`, base 10: at most `kMaxMpTokenAmount`, then at most
    /// 2³² − 1 (`kLatticeMaxAmount`); 0 refused when `nonzero`.
    fn amount(&self, text: &str, nonzero: bool) -> Result<u64, LatticeRefusal> {
        let amount: u64 = match text.parse() {
            Ok(a) => a,
            Err(_) => return self.refuse(TemCode::Malformed, "MPTAmount is not a base-10 number"),
        };
        self.ensure(
            !(nonzero && amount == 0) && amount <= MAX_MPT_AMOUNT,
            TemCode::BadAmount,
            "MPTAmount is 0 or over the largest MPT amount",
        )?;
        self.ensure(
            amount <= xrpl_lattice::params::MAX_AMOUNT,
            TemCode::BadAmount,
            "MPTAmount is over 2^32 - 1, the largest lattice amount",
        )?;
        Ok(amount)
    }

    /// No field of `present` (the EC ones) is set (`refuseFields`).
    fn none_of(&self, present: &[(&str, bool)]) -> Result<(), LatticeRefusal> {
        match present.iter().find(|(_, set)| *set) {
            Some((name, _)) => self.refuse(
                TemCode::Malformed,
                format!("{name} is an EC field, which the lattice form does not have"),
            ),
            None => Ok(()),
        }
    }

    /// A lattice public key and its register proof (`readLatticeKey`,
    /// `isLatticeProofLength`).
    fn key_and_proof(&self, key: &str, key_field: &str, proof: &str) -> Result<(), LatticeRefusal> {
        let key = self.bytes(key, key_field)?;
        self.ensure(
            xrpl_lattice::wire::decode_public_key(&key).is_some(),
            TemCode::Malformed,
            &format!(
                "{key_field} is not a lattice public key (8,800 bytes, every coefficient below q)"
            ),
        )?;
        self.proof(proof)
    }

    /// A proof of 1 to 49,152 bytes (`isLatticeProofLength`).
    fn proof(&self, proof: &str) -> Result<(), LatticeRefusal> {
        let proof = self.bytes(proof, "ZKProof")?;
        self.ensure(
            xrpl_lattice::params::is_proof_length(proof.len()),
            TemCode::Malformed,
            "ZKProof is not of 1 to 49,152 bytes",
        )
    }

    /// The joined encryption of `fields` (hex) with one part per field
    /// (`readLatticeEncryption`): the parts after the first are 352 bytes,
    /// and the whole decodes.
    fn encryption(&self, fields: &[(&str, &str)]) -> Result<(), LatticeRefusal> {
        let mut joined = Vec::new();
        for (k, (name, text)) in fields.iter().enumerate() {
            let bytes = self.bytes(text, name)?;
            if k > 0 && bytes.len() != xrpl_lattice::params::POLY_BYTES {
                return self.refuse(
                    TemCode::BadCiphertext,
                    format!("{name} is not of 352 bytes"),
                );
            }
            joined.extend_from_slice(&bytes);
        }
        self.ensure(
            xrpl_lattice::wire::decode_encryption(&joined, fields.len()).is_some(),
            TemCode::BadCiphertext,
            "the encryption is not of its size or has a coefficient not below q",
        )
    }
}

/// The issuer of an issuance: the account in its last 20 bytes
/// (`MPTIssue::getIssuer`).
fn issuer_of(issuance: &Hash192) -> [u8; 20] {
    let mut issuer = [0u8; 20];
    if let Some(tail) = issuance.as_bytes().get(4..) {
        for (o, b) in issuer.iter_mut().zip(tail) {
            *o = *b;
        }
    }
    issuer
}

impl LatticeIssuanceSet {
    /// `"MPTokenIssuanceSet"`.
    pub const TRANSACTION_TYPE: &'static str = "MPTokenIssuanceSet";

    /// The lattice checks of `MPTokenIssuanceSet`'s preflight
    /// (`MPTokenIssuanceSet.cpp:150-170` at `5f17c29`): no `Holder` with a
    /// key, no `AuditorEncryptionKey`, the issuer key with its register proof
    /// and only with it, the key a lattice key and the proof of a length a
    /// verifier reads. The checks every `MPTokenIssuanceSet` has (flags,
    /// transfer fee, metadata) are the EC model's.
    ///
    /// # Errors
    ///
    /// A [`LatticeRefusal`] with the code `xrpld` refuses with.
    pub fn validate(&self) -> Result<(), LatticeRefusal> {
        let check = Check(Self::TRANSACTION_TYPE);
        let has_key = self.issuer_encryption_key.is_some();
        check.ensure(
            !(self.holder.is_some() && (has_key || self.auditor_encryption_key.is_some())),
            TemCode::Malformed,
            "Holder with an encryption key",
        )?;
        check.ensure(
            self.auditor_encryption_key.is_none(),
            TemCode::Malformed,
            "AuditorEncryptionKey: there is no lattice auditor",
        )?;
        match (&self.issuer_encryption_key, &self.zk_proof) {
            (None, None) => Ok(()),
            (Some(key), Some(proof)) => check.key_and_proof(key, "IssuerEncryptionKey", proof),
            _ => check.refuse(
                TemCode::Malformed,
                "IssuerEncryptionKey and ZKProof (its register proof) come together",
            ),
        }
    }
}

impl LatticeConvert {
    /// `"ConfidentialMPTConvert"`.
    pub const TRANSACTION_TYPE: &'static str = "ConfidentialMPTConvert";

    /// The checks of `ConfidentialMPTConvert`'s preflight under the
    /// amendment (`ConfidentialMPTConvert.cpp:119-151`): not by the issuer,
    /// an amount of at most 2³² − 1 (0 allowed), no EC field, the holder key
    /// with its register proof and only with it.
    ///
    /// # Errors
    ///
    /// A [`LatticeRefusal`] with the code `xrpld` refuses with.
    pub fn validate(&self) -> Result<(), LatticeRefusal> {
        let check = Check(Self::TRANSACTION_TYPE);
        let account = check.account(&self.common.account, "Account")?;
        check.ensure(
            account != issuer_of(&self.mp_token_issuance_id),
            TemCode::Malformed,
            "the issuer cannot convert",
        )?;
        check.amount(&self.mpt_amount, false)?;
        check.none_of(&[
            (
                "HolderEncryptedAmount",
                self.holder_encrypted_amount.is_some(),
            ),
            (
                "IssuerEncryptedAmount",
                self.issuer_encrypted_amount.is_some(),
            ),
            (
                "AuditorEncryptedAmount",
                self.auditor_encrypted_amount.is_some(),
            ),
            ("BlindingFactor", self.blinding_factor.is_some()),
        ])?;
        match (&self.holder_encryption_key, &self.zk_proof) {
            (None, None) => Ok(()),
            (Some(key), Some(proof)) => check.key_and_proof(key, "HolderEncryptionKey", proof),
            _ => check.refuse(
                TemCode::Malformed,
                "HolderEncryptionKey and ZKProof (its register proof) come together",
            ),
        }
    }
}

impl LatticeMergeInbox {
    /// `"ConfidentialMPTMergeInbox"`.
    pub const TRANSACTION_TYPE: &'static str = "ConfidentialMPTMergeInbox";

    /// The checks of `ConfidentialMPTMergeInbox`'s preflight under the
    /// amendment: not by the issuer; `HolderEncryptedAmount`,
    /// `IssuerEncryptedAmount` and `ZKProof` all or none; a refresh's
    /// encryption 10,560 bytes with every coefficient below q, its proof of
    /// a length a verifier reads.
    ///
    /// # Errors
    ///
    /// A [`LatticeRefusal`] with the code `xrpld` refuses with.
    pub fn validate(&self) -> Result<(), LatticeRefusal> {
        let check = Check(Self::TRANSACTION_TYPE);
        let account = check.account(&self.common.account, "Account")?;
        check.ensure(
            account != issuer_of(&self.mp_token_issuance_id),
            TemCode::Malformed,
            "the issuer cannot merge",
        )?;
        match (&self.holder_encrypted_amount, &self.issuer_encrypted_amount, &self.zk_proof) {
            (None, None, None) => Ok(()),
            (Some(holder), Some(issuer), Some(proof)) => {
                check.encryption(&[("HolderEncryptedAmount", holder), ("IssuerEncryptedAmount", issuer)])?;
                check.proof(proof)
            }
            _ => check.refuse(
                TemCode::Malformed,
                "a refresh carries HolderEncryptedAmount, IssuerEncryptedAmount and ZKProof; a merge none",
            ),
        }
    }
}

impl LatticeConvertBack {
    /// `"ConfidentialMPTConvertBack"`.
    pub const TRANSACTION_TYPE: &'static str = "ConfidentialMPTConvertBack";

    /// The checks of `ConfidentialMPTConvertBack`'s preflight under the
    /// amendment: not by the issuer, an amount of 1 to 2³² − 1, no EC field,
    /// a proof of a length a verifier reads.
    ///
    /// # Errors
    ///
    /// A [`LatticeRefusal`] with the code `xrpld` refuses with.
    pub fn validate(&self) -> Result<(), LatticeRefusal> {
        let check = Check(Self::TRANSACTION_TYPE);
        let account = check.account(&self.common.account, "Account")?;
        check.ensure(
            account != issuer_of(&self.mp_token_issuance_id),
            TemCode::Malformed,
            "the issuer cannot convert back",
        )?;
        check.amount(&self.mpt_amount, true)?;
        check.none_of(&[
            (
                "HolderEncryptedAmount",
                self.holder_encrypted_amount.is_some(),
            ),
            (
                "IssuerEncryptedAmount",
                self.issuer_encrypted_amount.is_some(),
            ),
            (
                "AuditorEncryptedAmount",
                self.auditor_encrypted_amount.is_some(),
            ),
            ("BlindingFactor", self.blinding_factor.is_some()),
            ("BalanceCommitment", self.balance_commitment.is_some()),
        ])?;
        check.proof(&self.zk_proof)
    }
}

impl LatticeSend {
    /// `"ConfidentialMPTSend"`.
    pub const TRANSACTION_TYPE: &'static str = "ConfidentialMPTSend";

    /// The checks of `ConfidentialMPTSend`'s preflight under the amendment:
    /// neither the sender nor the destination the issuer, not to itself; no
    /// EC field; the joined encryption (10,208 + 352 + 352 bytes) decodes;
    /// a proof of a length a verifier reads. (`CredentialIDs`' own checks,
    /// `credentials::checkFields`, are not repeated here.)
    ///
    /// # Errors
    ///
    /// A [`LatticeRefusal`] with the code `xrpld` refuses with.
    pub fn validate(&self) -> Result<(), LatticeRefusal> {
        let check = Check(Self::TRANSACTION_TYPE);
        let account = check.account(&self.common.account, "Account")?;
        let destination = check.account(&self.destination, "Destination")?;
        let issuer = issuer_of(&self.mp_token_issuance_id);
        check.ensure(
            account != issuer,
            TemCode::Malformed,
            "the issuer cannot send",
        )?;
        check.ensure(
            account != destination,
            TemCode::Malformed,
            "a send to itself",
        )?;
        check.ensure(
            destination != issuer,
            TemCode::Malformed,
            "a send to the issuer",
        )?;
        check.none_of(&[
            (
                "AuditorEncryptedAmount",
                self.auditor_encrypted_amount.is_some(),
            ),
            ("AmountCommitment", self.amount_commitment.is_some()),
            ("BalanceCommitment", self.balance_commitment.is_some()),
        ])?;
        check.encryption(&[
            ("SenderEncryptedAmount", &self.sender_encrypted_amount),
            (
                "DestinationEncryptedAmount",
                &self.destination_encrypted_amount,
            ),
            ("IssuerEncryptedAmount", &self.issuer_encrypted_amount),
        ])?;
        check.proof(&self.zk_proof)
    }
}

impl LatticeClawback {
    /// `"ConfidentialMPTClawback"`.
    pub const TRANSACTION_TYPE: &'static str = "ConfidentialMPTClawback";

    /// The checks of `ConfidentialMPTClawback`'s preflight under the
    /// amendment: by the issuer, not from itself; an amount of 1 to
    /// 2³² − 1; `ZKProof` a proof of a length a verifier reads followed by a
    /// 64-byte message, each byte at most 46, whose value is the amount.
    ///
    /// # Errors
    ///
    /// A [`LatticeRefusal`] with the code `xrpld` refuses with.
    pub fn validate(&self) -> Result<(), LatticeRefusal> {
        let check = Check(Self::TRANSACTION_TYPE);
        let account = check.account(&self.common.account, "Account")?;
        check.ensure(
            account == issuer_of(&self.mp_token_issuance_id),
            TemCode::Malformed,
            "only the issuer claws back",
        )?;
        let holder = check.account(&self.holder, "Holder")?;
        check.ensure(
            account != holder,
            TemCode::Malformed,
            "a clawback from itself",
        )?;
        let amount = check.amount(&self.mpt_amount, true)?;
        let field = check.bytes(&self.zk_proof, "ZKProof")?;
        let message_bytes = xrpl_lattice::params::MESSAGE_BYTES;
        let split = field.len().saturating_sub(message_bytes);
        let (proof, message) = field.split_at(split.min(field.len()));
        check.ensure(
            field.len() > message_bytes && xrpl_lattice::params::is_proof_length(proof.len()),
            TemCode::Malformed,
            "ZKProof is not a proof of 1 to 49,152 bytes followed by a 64-byte message",
        )?;
        let Some(message) = xrpl_lattice::wire::decode_message(message) else {
            return check.refuse(TemCode::Malformed, "a message byte is over 2t = 46");
        };
        check.ensure(
            xrpl_lattice::wire::message_value(&message) == i64::try_from(amount).ok(),
            TemCode::BadAmount,
            "the message's value is not MPTAmount",
        )
    }
}

impl LatticeMigrate {
    /// `"ConfidentialMPTMigrate"`.
    pub const TRANSACTION_TYPE: &'static str = "ConfidentialMPTMigrate";

    /// The checks of `ConfidentialMPTMigrate`'s preflight
    /// (`ConfidentialMPTMigrate.cpp:58-80` at `fb83da2288`), in its order:
    /// not by the issuer (`temMALFORMED`); `HolderEncryptionKey` a lattice
    /// key (`temMALFORMED`); `IssuerEncryptedAmount` 352 bytes and the joined
    /// encryption (10,208 + 352) decoding (`temBAD_CIPHERTEXT`); `ZKProof`
    /// longer than the 223,290-byte receipt by 1 to 49,152 bytes
    /// (`temMALFORMED`). The receipt and the register proof themselves are
    /// checked in `preclaim`, against the ledger.
    ///
    /// # Errors
    ///
    /// A [`LatticeRefusal`] with the code `xrpld` refuses with.
    pub fn validate(&self) -> Result<(), LatticeRefusal> {
        let check = Check(Self::TRANSACTION_TYPE);
        let account = check.account(&self.common.account, "Account")?;
        check.ensure(
            account != issuer_of(&self.mp_token_issuance_id),
            TemCode::Malformed,
            "the issuer holds no confidential balance",
        )?;
        let key = check.bytes(&self.holder_encryption_key, "HolderEncryptionKey")?;
        check.ensure(
            xrpl_lattice::wire::decode_public_key(&key).is_some(),
            TemCode::Malformed,
            "HolderEncryptionKey is not a lattice public key (8,800 bytes, every coefficient below q)",
        )?;
        check.encryption(&[
            ("HolderEncryptedAmount", &self.holder_encrypted_amount),
            ("IssuerEncryptedAmount", &self.issuer_encrypted_amount),
        ])?;
        let proof = check.bytes(&self.zk_proof, "ZKProof")?;
        check.ensure(
            crate::transaction::migrate::split_proof(&proof).is_some(),
            TemCode::Malformed,
            "ZKProof is not the 223,290-byte receipt followed by a register proof of 1 to 49,152 bytes",
        )
    }
}

impl LatticeTx {
    /// Read a confidential transaction (JSON) in its lattice form,
    /// strictly: a field the lattice form does not have, a field of the
    /// wrong shape or a required one missing is an error, as
    /// [`Tx::from_value`](super::Tx::from_value) is for the other forms.
    ///
    /// ```
    /// use serde_json::json;
    /// use xrpl_core::transaction::models::lattice::LatticeTx;
    ///
    /// let merge = json!({"TransactionType": "ConfidentialMPTMergeInbox",
    ///     "Account": "rNtceTV9Q8xeNTCU4Gkcx8SCDHF2H1DtJN", "Fee": "100", "Sequence": 1036318,
    ///     "MPTokenIssuanceID": "000FD01A918B00CFB79D277E49DE7D0C751D63C008FE16E2"});
    /// let tx = LatticeTx::from_value(merge.clone())?;
    /// assert!(matches!(tx, LatticeTx::MergeInbox(_)));
    /// assert_eq!(tx.to_value()?, merge);
    /// tx.validate()?; // a plain merge
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::ValidationError`] for a type that is not one of the
    /// seven (`ConfidentialMPTMirrorUpdate` and
    /// `ConfidentialMPTHolderKeyUpdate`: disabled, `temDISABLED`);
    /// [`CoreError::CodecError`] for a field of the wrong shape or a
    /// required one missing; [`CoreError::UnknownField`] for a field the
    /// lattice form does not have.
    pub fn from_value(v: Value) -> Result<Self, CoreError> {
        let kind = v
            .get("TransactionType")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        fn read<T: serde::de::DeserializeOwned>(v: &Value, kind: &str) -> Result<T, CoreError> {
            serde_json::from_value(v.clone())
                .map_err(|e| CoreError::CodecError(format!("{kind}: {e}")))
        }
        let tx = match kind.as_str() {
            LatticeIssuanceSet::TRANSACTION_TYPE => LatticeTx::IssuanceSet(read(&v, &kind)?),
            LatticeConvert::TRANSACTION_TYPE => LatticeTx::Convert(read(&v, &kind)?),
            LatticeMergeInbox::TRANSACTION_TYPE => LatticeTx::MergeInbox(read(&v, &kind)?),
            LatticeConvertBack::TRANSACTION_TYPE => LatticeTx::ConvertBack(read(&v, &kind)?),
            LatticeSend::TRANSACTION_TYPE => LatticeTx::Send(read(&v, &kind)?),
            LatticeClawback::TRANSACTION_TYPE => LatticeTx::Clawback(read(&v, &kind)?),
            LatticeMigrate::TRANSACTION_TYPE => LatticeTx::Migrate(read(&v, &kind)?),
            k => {
                if let Some(name) = DISABLED.iter().find(|d| **d == k) {
                    return Err(LatticeRefusal {
                        transaction_type: name,
                        code: TemCode::Disabled,
                        message: "disabled under ConfidentialTransferLattice".into(),
                    }
                    .into());
                }
                return Err(CoreError::ValidationError(format!(
                    "{k:?} is not a confidential transaction of ConfidentialTransferLattice"
                )));
            }
        };
        let back = tx.to_value()?;
        let dropped = dropped_paths(&v, &back);
        if dropped.is_empty() {
            Ok(tx)
        } else {
            Err(CoreError::UnknownField(format!(
                "{} (lattice form): {}",
                tx.transaction_type(),
                dropped.join(", ")
            )))
        }
    }

    /// The `TransactionType`.
    #[must_use]
    pub fn transaction_type(&self) -> &'static str {
        match self {
            LatticeTx::IssuanceSet(_) => LatticeIssuanceSet::TRANSACTION_TYPE,
            LatticeTx::Convert(_) => LatticeConvert::TRANSACTION_TYPE,
            LatticeTx::MergeInbox(_) => LatticeMergeInbox::TRANSACTION_TYPE,
            LatticeTx::ConvertBack(_) => LatticeConvertBack::TRANSACTION_TYPE,
            LatticeTx::Send(_) => LatticeSend::TRANSACTION_TYPE,
            LatticeTx::Clawback(_) => LatticeClawback::TRANSACTION_TYPE,
            LatticeTx::Migrate(_) => LatticeMigrate::TRANSACTION_TYPE,
        }
    }

    /// The fields every transaction has.
    #[must_use]
    pub fn common(&self) -> &Common {
        match self {
            LatticeTx::IssuanceSet(t) => &t.common,
            LatticeTx::Convert(t) => &t.common,
            LatticeTx::MergeInbox(t) => &t.common,
            LatticeTx::ConvertBack(t) => &t.common,
            LatticeTx::Send(t) => &t.common,
            LatticeTx::Clawback(t) => &t.common,
            LatticeTx::Migrate(t) => &t.common,
        }
    }

    /// `xrpld`'s JSON for the transaction, `TransactionType` included: what
    /// autofill, the signers and the encoder take.
    ///
    /// # Errors
    ///
    /// [`CoreError::CodecError`] if a field does not serialize.
    pub fn to_value(&self) -> Result<Value, CoreError> {
        let v = match self {
            LatticeTx::IssuanceSet(t) => serde_json::to_value(t),
            LatticeTx::Convert(t) => serde_json::to_value(t),
            LatticeTx::MergeInbox(t) => serde_json::to_value(t),
            LatticeTx::ConvertBack(t) => serde_json::to_value(t),
            LatticeTx::Send(t) => serde_json::to_value(t),
            LatticeTx::Clawback(t) => serde_json::to_value(t),
            LatticeTx::Migrate(t) => serde_json::to_value(t),
        };
        let mut v = v.map_err(|e| CoreError::CodecError(e.to_string()))?;
        if let Some(obj) = v.as_object_mut() {
            obj.insert(
                "TransactionType".into(),
                Value::String(self.transaction_type().into()),
            );
        }
        Ok(v)
    }

    /// The checks `xrpld`'s preflight makes under
    /// `ConfidentialTransferLattice`, so that what it would refuse (`tem…`)
    /// is refused before signing: sizes, coefficients below q, proof
    /// lengths, amounts, a key only with its proof, no EC field. See each
    /// type's `validate`.
    ///
    /// # Errors
    ///
    /// A [`LatticeRefusal`]: the code `xrpld` refuses with, and the rule.
    pub fn validate(&self) -> Result<(), LatticeRefusal> {
        match self {
            LatticeTx::IssuanceSet(t) => t.validate(),
            LatticeTx::Convert(t) => t.validate(),
            LatticeTx::MergeInbox(t) => t.validate(),
            LatticeTx::ConvertBack(t) => t.validate(),
            LatticeTx::Send(t) => t.validate(),
            LatticeTx::Clawback(t) => t.validate(),
            LatticeTx::Migrate(t) => t.validate(),
        }
    }
}
