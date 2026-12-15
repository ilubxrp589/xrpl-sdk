//! The context hashes a lattice proof is bound to: SHA-512Half (the first
//! 32 bytes of SHA-512) of the transaction's type, account, issuance and
//! sequence and what the relation adds, as `xrpld` computes them
//! (`ConfidentialTransfer.cpp` at `5f17c29`, and mpt-crypto 1.0.2's
//! `mpt_utility.cpp` for the three it calls).
//!
//! Integers are big-endian; an account is its 20-byte ID and an issuance its
//! 24-byte `MPTokenIssuanceID`. The sequence is the transaction's
//! `Sequence`, or its `TicketSequence` when it uses a ticket (xrpld's
//! `getSeqProxy().value()`). The version is the `ConfidentialBalanceVersion`
//! of the MPToken that proves (0 when it has none).
//!
//! | Relation | Transaction | Bytes hashed |
//! |---|---|---|
//! | register | `MPTokenIssuanceSet` (56), a first `ConfidentialMPTConvert` (85) | type ‖ account ‖ issuance ‖ sequence (50) |
//! | refresh | `ConfidentialMPTMergeInbox` (86) | 86 ‖ account ‖ issuance ‖ sequence ‖ version (54) |
//! | convertback | `ConfidentialMPTConvertBack` (87) | 87 ‖ account ‖ issuance ‖ sequence ‖ account ‖ version (74) |
//! | send | `ConfidentialMPTSend` (88) | 88 ‖ account ‖ issuance ‖ sequence ‖ destination ‖ version (74) |
//! | clawback | `ConfidentialMPTClawback` (89) | 89 ‖ issuer ‖ issuance ‖ sequence ‖ holder ‖ 0 (74) |
//!
//! ```
//! use xrpl_lattice::context;
//!
//! // The issuer's IssuanceSet of AlphaNet's lattice drill (2026-12-11).
//! let issuer: [u8; 20] = [0x91, 0x8B, 0x00, 0xCF, 0xB7, 0x9D, 0x27, 0x7E, 0x49, 0xDE,
//!     0x7D, 0x0C, 0x75, 0x1D, 0x63, 0xC0, 0x08, 0xFE, 0x16, 0xE2];
//! let mut issuance = [0u8; 24];
//! issuance[..4].copy_from_slice(&1_036_314u32.to_be_bytes());
//! issuance[4..].copy_from_slice(&issuer);
//! let hash = context::issuance_set(&issuer, &issuance, 1_036_316);
//! assert_eq!(hash[..4], [0x12, 0x1C, 0xD0, 0xE6]);
//! ```

use sha2::{Digest, Sha512};

/// An account's 20-byte ID.
pub type AccountId = [u8; 20];

/// An `MPTokenIssuanceID`: the issuer's sequence (4 bytes, big-endian) and
/// its account ID.
pub type IssuanceId = [u8; 24];

/// The transaction type codes the contexts start with.
const ISSUANCE_SET: u16 = 56;
const CONVERT: u16 = 85;
const MERGE_INBOX: u16 = 86;
const CONVERT_BACK: u16 = 87;
const SEND: u16 = 88;
const CLAWBACK: u16 = 89;

/// SHA-512Half of type ‖ account ‖ issuance ‖ sequence ‖ `tail`.
fn hash(
    ty: u16,
    account: &AccountId,
    issuance: &IssuanceId,
    sequence: u32,
    tail: &[&[u8]],
) -> [u8; 32] {
    let mut h = Sha512::new();
    h.update(ty.to_be_bytes());
    h.update(account);
    h.update(issuance);
    h.update(sequence.to_be_bytes());
    for part in tail {
        h.update(part);
    }
    let full = h.finalize();
    let mut out = [0u8; 32];
    for (o, b) in out.iter_mut().zip(full.iter()) {
        *o = *b;
    }
    out
}

/// The register context of a first `ConfidentialMPTConvert` by `account`
/// (`getRegisterContextHash(ttCONFIDENTIAL_MPT_CONVERT, …)`).
#[must_use]
pub fn convert(account: &AccountId, issuance: &IssuanceId, sequence: u32) -> [u8; 32] {
    hash(CONVERT, account, issuance, sequence, &[])
}

/// The register context of an `MPTokenIssuanceSet` that sets the issuer's
/// key (`getRegisterContextHash(ttMPTOKEN_ISSUANCE_SET, …)`).
#[must_use]
pub fn issuance_set(issuer: &AccountId, issuance: &IssuanceId, sequence: u32) -> [u8; 32] {
    hash(ISSUANCE_SET, issuer, issuance, sequence, &[])
}

/// The refresh context of a `ConfidentialMPTMergeInbox` with a proof
/// (`getRefreshContextHash`).
#[must_use]
pub fn merge_inbox(
    account: &AccountId,
    issuance: &IssuanceId,
    sequence: u32,
    version: u32,
) -> [u8; 32] {
    hash(
        MERGE_INBOX,
        account,
        issuance,
        sequence,
        &[&version.to_be_bytes()],
    )
}

/// The context of a `ConfidentialMPTConvertBack`
/// (`mpt_get_convert_back_context_hash`).
#[must_use]
pub fn convert_back(
    account: &AccountId,
    issuance: &IssuanceId,
    sequence: u32,
    version: u32,
) -> [u8; 32] {
    hash(
        CONVERT_BACK,
        account,
        issuance,
        sequence,
        &[account, &version.to_be_bytes()],
    )
}

/// The context of a `ConfidentialMPTSend` (`mpt_get_send_context_hash`):
/// `version` is the sender's.
#[must_use]
pub fn send(
    account: &AccountId,
    issuance: &IssuanceId,
    sequence: u32,
    destination: &AccountId,
    version: u32,
) -> [u8; 32] {
    hash(
        SEND,
        account,
        issuance,
        sequence,
        &[destination, &version.to_be_bytes()],
    )
}

/// The context of a `ConfidentialMPTClawback` by the issuer
/// (`mpt_get_clawback_context_hash`).
#[must_use]
pub fn clawback(
    issuer: &AccountId,
    issuance: &IssuanceId,
    sequence: u32,
    holder: &AccountId,
) -> [u8; 32] {
    hash(
        CLAWBACK,
        issuer,
        issuance,
        sequence,
        &[holder, &0u32.to_be_bytes()],
    )
}
