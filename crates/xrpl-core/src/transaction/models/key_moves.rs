//! Two transactions that move authority off a key, from XRPLF's public
//! branches that AlphaNet's build `c755b98` adds (both amendments supported
//! and not enabled there on 2026-12-21). Like the post-quantum ones, they are
//! not in `rippled` 3.5.0's definitions, so they are written here by hand;
//! the numbers come from the active definitions
//! ([`Definitions::alphanet`](crate::codec::Definitions::alphanet) has both):
//!
//! | Type | Code | Amendment | Branch |
//! |---|---|---|---|
//! | [`PaymentChannelRotate`] | 199 | `PaymentChannelRotate` | `xrplf/paychan-key-move` @`502f5027a2` |
//! | [`QuantumRecover`] | 198 | `QuantumSunset` | `xrplf/quantum-sunset` @`49dc7caf65` |
//!
//! [`TxModel::validate`] makes the checks of each one's `preflight` that need
//! neither the ledger nor the amendments, and the stateless check of
//! `QuantumRecover`'s `preclaim` (the master key of `Account` signs). The
//! message of each refusal ends with the code `xrpld` gives.

use super::*;
use crate::codec::definitions::Definitions;

fn invalid(tx: &str, message: impl core::fmt::Display) -> CoreError {
    CoreError::ValidationError(format!("{tx}: {message}"))
}

/// Refuse a model whose transaction type the active definitions do not have:
/// it could not be encoded.
fn check_defined(kind: &str) -> Result<(), CoreError> {
    let definitions = Definitions::active();
    if definitions.transaction_type_code(kind).is_ok() {
        return Ok(());
    }
    Err(invalid(
        kind,
        format!(
            "the active definitions ({}) have no {kind} transaction; AlphaNet's \
             (Definitions::alphanet) have it",
            definitions.name()
        ),
    ))
}

/// The key types `xrpld`'s `publicKeyType` tells apart by a key's bytes
/// (`PublicKey.cpp:280-318` of AlphaNet's tree), whatever the SDK's
/// features: the type a key would be on the ledger, not one the SDK signs
/// with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum KeyShape {
    /// 33 bytes starting `0x02` or `0x03`.
    Secp256k1,
    /// 33 bytes starting `0xED`.
    Ed25519,
    /// 1312 bytes (ML-DSA-44, `Quantum`).
    Dilithium,
    /// 65 bytes starting `0xF6` (`Passkey`).
    P256,
    /// 897 bytes starting `0x09` (`QuantumFalcon`).
    Falcon,
    /// 49 bytes starting `0xF7` (`QuantumShrincs`).
    Shrincs,
    /// 33 bytes starting `0xF5` (`QuantumSphincs`).
    Sphincs,
    /// 1952 bytes (`QuantumMLDSA65`).
    MlDsa65,
    /// A UOV reference: 21 bytes starting `0xF1` (an account's key) or 33
    /// bytes starting `0xF2` (a validator's). Never a full key.
    UovReference,
}

impl KeyShape {
    /// The type of `key` as `publicKeyType` reads it; `None` for bytes it
    /// does not take.
    ///
    /// ```
    /// use xrpl_core::transaction::models::KeyShape;
    ///
    /// let mut p256 = vec![0xF6];
    /// p256.extend([1u8; 64]);
    /// assert_eq!(KeyShape::of(&p256), Some(KeyShape::P256));
    /// assert_eq!(KeyShape::of(&[0xF1; 21]), Some(KeyShape::UovReference));
    /// assert_eq!(KeyShape::of(&[0x04; 33]), None);
    /// ```
    #[must_use]
    pub fn of(key: &[u8]) -> Option<KeyShape> {
        let first = key.first().copied();
        match (key.len(), first) {
            (33, Some(0xED)) => Some(KeyShape::Ed25519),
            (33, Some(0x02 | 0x03)) => Some(KeyShape::Secp256k1),
            (33, Some(0xF2)) | (21, Some(0xF1)) => Some(KeyShape::UovReference),
            (33, Some(0xF5)) => Some(KeyShape::Sphincs),
            (1312, _) => Some(KeyShape::Dilithium),
            (65, Some(0xF6)) => Some(KeyShape::P256),
            (897, Some(0x09)) => Some(KeyShape::Falcon),
            (49, Some(0xF7)) => Some(KeyShape::Shrincs),
            (1952, _) => Some(KeyShape::MlDsa65),
            _ => None,
        }
    }

    /// Whether `QuantumSunset` retires this type: secp256k1 and Ed25519
    /// (`pq::signsWithClassical`). P-256, also an elliptic curve, is not
    /// named there, and keeps signing.
    #[must_use]
    pub fn is_retired_by_sunset(self) -> bool {
        matches!(self, KeyShape::Secp256k1 | KeyShape::Ed25519)
    }
}

/// `PaymentChannelRotate` (199, the `PaymentChannelRotate` amendment): the
/// source of an open payment channel replaces the key that signs its claims
/// (`xrplf/paychan-key-move` @`502f5027a2`, `PaymentChannelRotate.cpp`).
///
/// The channel keeps the old key as `PreviousPublicKey` until
/// `PreviousKeyExpiration` (the parent ledger's close time plus the
/// channel's `SettleDelay`), and a claim signed by it is paid until then.
/// `xrpld` refuses it in `preflight` for a zero `Channel` or a `PublicKey`
/// of a type the network does not take (`temMALFORMED`; a UOV reference
/// never), and in `doApply` for a missing channel (`tecNO_ENTRY`), a
/// sender that is not the channel's source (`tecNO_PERMISSION`), the key
/// the channel has (`tecDUPLICATE`) and a previous key whose time is not
/// over (`tecTOO_SOON`); an expired channel is closed instead.
///
/// ```
/// use xrpl_core::codec::Definitions;
/// use xrpl_core::transaction::models::{PaymentChannelRotate, TxModel};
/// use xrpl_core::types::Hash256;
///
/// let channel = Hash256::from_hex("5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3")?;
/// let key = "ED01FA53FA5A7E77798F882ECE20B1ABC00BB358A9E55A202D0D0676BD0CE37A63";
/// let tx = PaymentChannelRotate::new("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", channel, key);
/// Definitions::alphanet().scope(|| tx.validate())?;
/// assert!(tx.validate().is_err()); // the develop numbers have no PaymentChannelRotate
/// assert_eq!(tx.to_json()?["TransactionType"], "PaymentChannelRotate");
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PaymentChannelRotate {
    /// The fields every transaction has (`Account`, `Fee`, `Sequence`, `Flags`, `Memos`, …).
    #[serde(flatten)]
    pub common: Common,
    /// The payment channel's ID (`Channel`). Required.
    #[serde(rename = "Channel")]
    pub channel: Hash256,
    /// The new key that signs the channel's claims (`PublicKey`, hex). Required.
    #[serde(rename = "PublicKey")]
    pub public_key: String,
}

impl PaymentChannelRotate {
    /// `"PaymentChannelRotate"`.
    pub const TRANSACTION_TYPE: &'static str = "PaymentChannelRotate";

    /// A `PaymentChannelRotate` of `channel` from `account` to the key
    /// `public_key` (hex).
    pub fn new(
        account: impl Into<String>,
        channel: Hash256,
        public_key: impl Into<String>,
    ) -> Self {
        Self {
            common: Common::new(account),
            channel,
            public_key: public_key.into(),
        }
    }
}

impl TxModel for PaymentChannelRotate {
    const TRANSACTION_TYPE: &'static str = "PaymentChannelRotate";
    type Flags = UniversalFlags;
    /// `PaymentChannelRotate::preflight`: a `Channel` that is not zero, and
    /// a `PublicKey` of a type `enabledPublicKeyType` can take (which types
    /// the network takes depends on its amendments: a UOV reference never).
    fn validate(&self) -> Result<(), CoreError> {
        let kind = Self::TRANSACTION_TYPE;
        check_defined(kind)?;
        if self.channel.as_bytes().iter().all(|b| *b == 0) {
            return Err(invalid(kind, "Channel is zero (temMALFORMED)"));
        }
        let key = hex::decode(&self.public_key)
            .map_err(|_| invalid(kind, "PublicKey must be hex (temMALFORMED)"))?;
        match KeyShape::of(&key) {
            None | Some(KeyShape::UovReference) => Err(invalid(
                kind,
                "PublicKey is not a full public key of a type xrpld takes \
                 (enabledPublicKeyType; a UOV reference never) (temMALFORMED)",
            )),
            Some(_) => Ok(()),
        }
    }
    fn common(&self) -> &Common {
        &self.common
    }
    fn common_mut(&mut self) -> &mut Common {
        &mut self.common
    }
}

impl From<PaymentChannelRotate> for Tx {
    fn from(tx: PaymentChannelRotate) -> Self {
        Tx::PaymentChannelRotate(tx)
    }
}

/// `QuantumRecover` (198, the `QuantumSunset` amendment): `Account` becomes
/// the regular key of `Owner`, by a zero-knowledge proof that its holder
/// knows the seed of a secp256k1 or Ed25519 key with authority over `Owner`
/// (`xrplf/quantum-sunset` @`49dc7caf65`, `QuantumRecover.cpp`).
///
/// `ZKProof` is a RISC Zero succinct receipt of XRPLF's program
/// (`crates/recover/guest`, image ID `b5d987b4…a49d`) whose output is the
/// proven `AccountID` and the 32-byte binding of this transaction
/// ([`recover::binding`](crate::transaction::recover::binding)); the
/// `zk-receipts` feature checks one as `xrpld` does. It costs one owner
/// reserve, as `AccountDelete` does. With the proof for `Owner`'s master
/// key, `xrpld` also disables that key.
///
/// `xrpld`'s `preflight` refuses an `Owner` that is `Account`
/// (`temMALFORMED`), a `ZKProof` of 0 or more than 245,663 bytes
/// (`temMALFORMED`) and a `SigningPubKey` that is not a full public key of
/// a type the network takes (`temBAD_SIGNATURE`: no multi-signing, no
/// account reference); `preflight1` refuses a secp256k1 or Ed25519 signer
/// (`tefKEY_RETIRED`), since `QuantumSunset` enables this transaction; its
/// `preclaim` refuses a signer that is not the master key of `Account`
/// (`tefBAD_AUTH`), then a missing `Owner` (`tecNO_TARGET`), a proof that
/// does not decode (`tecBAD_PROOF`), a proven account with no authority
/// over `Owner` (`tefMASTER_DISABLED` or `tefBAD_AUTH`) and a seal or
/// binding that does not hold (`tecBAD_PROOF`).
///
/// ```
/// use xrpl_core::codec::Definitions;
/// use xrpl_core::transaction::models::{QuantumRecover, TxModel};
///
/// let tx = QuantumRecover::new(
///     "rhyKhUprSx9a4hNyaEkqnH6Si6Bz8rBt67",
///     "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     &[1u8; 100],
/// );
/// Definitions::alphanet().scope(|| tx.validate())?;
/// let same = QuantumRecover::new("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", &[1u8; 100]);
/// assert!(Definitions::alphanet().scope(|| same.validate()).is_err()); // Owner is Account
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct QuantumRecover {
    /// The fields every transaction has (`Account`, `Fee`, `Sequence`, `Flags`, `Memos`, …).
    #[serde(flatten)]
    pub common: Common,
    /// The account recovered (`Owner`). Required.
    #[serde(rename = "Owner")]
    pub owner: String,
    /// The seed proof (`ZKProof`, hex): a serialized succinct receipt. Required.
    #[serde(rename = "ZKProof")]
    pub zk_proof: String,
}

impl QuantumRecover {
    /// `"QuantumRecover"`.
    pub const TRANSACTION_TYPE: &'static str = "QuantumRecover";

    /// A `QuantumRecover` of `owner` by `account` with the proof `proof`.
    pub fn new(account: impl Into<String>, owner: impl Into<String>, proof: &[u8]) -> Self {
        Self {
            common: Common::new(account),
            owner: owner.into(),
            zk_proof: hex::encode_upper(proof),
        }
    }
}

impl TxModel for QuantumRecover {
    const TRANSACTION_TYPE: &'static str = "QuantumRecover";
    type Flags = UniversalFlags;
    /// `QuantumRecover::preflight` and `preflight1`'s `QuantumSunset`
    /// check, and `preclaim`'s first check, which needs no ledger: see the
    /// type. A `SigningPubKey` not yet set is not checked.
    fn validate(&self) -> Result<(), CoreError> {
        let kind = Self::TRANSACTION_TYPE;
        check_defined(kind)?;
        let account = crate::address::decode_account_id(&self.common.account)?;
        let owner = crate::address::decode_account_id(&self.owner)?;
        if owner == account {
            return Err(invalid(kind, "Owner is Account (temMALFORMED)"));
        }
        let proof = hex::decode(&self.zk_proof)
            .map_err(|_| invalid(kind, "ZKProof must be hex (temMALFORMED)"))?;
        if proof.is_empty() || proof.len() > crate::transaction::recover::MAX_PROOF_BYTES {
            return Err(invalid(
                kind,
                format!(
                    "ZKProof has {} bytes; a seed proof has 1 to 245,663 (temMALFORMED)",
                    proof.len()
                ),
            ));
        }
        if self.common.signers.is_some() {
            return Err(invalid(
                kind,
                "a multi-signed QuantumRecover has an empty SigningPubKey, which names no key \
                 (temBAD_SIGNATURE)",
            ));
        }
        let Some(signing) = &self.common.signing_pub_key else {
            return Ok(());
        };
        let key = hex::decode(signing)
            .map_err(|_| invalid(kind, "SigningPubKey must be hex (temBAD_SIGNATURE)"))?;
        match KeyShape::of(&key) {
            None | Some(KeyShape::UovReference) => Err(invalid(
                kind,
                "SigningPubKey is not a full public key (an empty key or an account reference \
                 names no key the authority can go to) (temBAD_SIGNATURE)",
            )),
            Some(shape) if shape.is_retired_by_sunset() => Err(invalid(
                kind,
                "SigningPubKey is a secp256k1 or Ed25519 key, which QuantumSunset retires \
                 (tefKEY_RETIRED)",
            )),
            Some(_) if crate::types::AccountId::from_public_key(&key).as_bytes() != &account => {
                Err(invalid(
                    kind,
                    "SigningPubKey is not the master key of Account: the authority goes to \
                     Account's master key, so that key signs (tefBAD_AUTH)",
                ))
            }
            Some(_) => Ok(()),
        }
    }
    fn common(&self) -> &Common {
        &self.common
    }
    fn common_mut(&mut self) -> &mut Common {
        &mut self.common
    }
}

impl From<QuantumRecover> for Tx {
    fn from(tx: QuantumRecover) -> Self {
        Tx::QuantumRecover(tx)
    }
}
