//! The ledger entries of XRPLF's post-quantum branches of `xrpld`, typed:
//! [`PQPublicKey`] (`xrplf/quantum` and AlphaNet), [`PublishedKey`] (the
//! same entry under `xrplf/uov`'s names) and [`Manifest`] (the
//! `OnChainManifests` amendment, in every layout). They are not in `rippled`
//! 3.5.0's definitions, which `formats.rs` is generated from, so they are
//! written here by hand, in the same style. Like every entry they read from
//! `xrpld`'s JSON (`ledger_entry`, `account_objects`, `ledger_data`) by
//! name, so one struct serves every numbering that uses its names.

use crate::types::{AccountId, Hash256};
use serde::{Deserialize, Serialize};

/// `PQPublicKey` ledger entry: a post-quantum public key that a `PQKeySet`
/// published, stored once, so that any signature can name it by its 21-byte
/// account reference `F1` ‖ key id. It sits at
/// [`keylet::pq_public_key`](crate::hashes::keylet::pq_public_key)(key id);
/// its `Owner` published it, holds one owner reserve for it and alone may
/// delete it.
///
/// | | develop (`xrplf/quantum` @`683bd971f0`) | AlphaNet (`8b755aec22`) |
/// |---|---|---|
/// | entry type | 0x0092 | 0x0214 |
/// | ledger key | SHA-512Half(`00 6B` ‖ key id) | SHA-512Half(`00 38` ‖ key id) |
/// | `PQPublicKeyType` | 2 (ML-DSA-44) | 1 (UOV) |
/// | `PQPublicKeyData` | the 1312-byte key | the 46,591-byte key |
/// | key id | RIPEMD-160(SHA-256(the key)) | RIPEMD-160(SHA-256(`F0 01` ‖ the key)) |
/// | `PQPublicKeyData` in metadata | never | in full |
///
/// (`ledger_entries.macro:660-678` at `683bd971f0`, `653-668` at
/// `8b755aec22`; `Indexes.cpp:120`; `sfields.macro:340`.) A signature by
/// reference verifies with this key only if the entry holds the type the
/// network publishes and a key whose key id is the reference's
/// (`STTx.cpp:476-490`); with the `pq` feature, `to_entry` gives the
/// `PqPublicKeyEntry` the verification functions take, which checks
/// exactly that.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::LedgerObject;
///
/// // As xrpld 683bd971f0 answers ledger_entry (the key shortened here).
/// let node = json!({
///     "LedgerEntryType": "PQPublicKey", "Flags": 0,
///     "Owner": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "PQPublicKeyType": 2, "PQPublicKeyData": "AB".repeat(8),
///     "OwnerNode": "0", "PreviousTxnLgrSeq": 5,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99",
///     "index": "2A000DC511A7ED1F5BC863AFBE6C4A93EDE052BC32318DF066B59C17AE6270F1"
/// });
/// let LedgerObject::PQPublicKey(entry) = LedgerObject::from_value(node.clone())? else {
///     panic!("not typed")
/// };
/// assert_eq!(entry.pq_public_key_type, 2);
/// assert_eq!(entry.key_bytes()?, vec![0xAB; 8]);
/// assert_eq!(serde_json::to_value(LedgerObject::PQPublicKey(entry))?, node);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PQPublicKey {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number; none are defined). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The key's algorithm (`PQPublicKeyType`): 2 for ML-DSA-44, 1 for UOV.
    /// Required.
    #[serde(rename = "PQPublicKeyType")]
    pub pq_public_key_type: u8,
    /// The key, hex, without the key form's `F0` ‖ type prefix
    /// (`PQPublicKeyData`). Required.
    #[serde(rename = "PQPublicKeyData")]
    pub pq_public_key_data: String,
    /// The account that published the key, holds its reserve and alone may
    /// delete it (`Owner`). Required.
    #[serde(rename = "Owner")]
    pub owner: AccountId,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a
    /// 64-bit number as rippled writes it, hex). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// The last transaction that changed this entry (`PreviousTxnID`). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry
    /// (`PreviousTxnLgrSeq`). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
}

impl PQPublicKey {
    /// The key's bytes (`PQPublicKeyData`): 1312 for ML-DSA-44, 46,591 for
    /// UOV.
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidHex`](crate::CoreError::InvalidHex) for data that
    /// is not hex.
    pub fn key_bytes(&self) -> Result<Vec<u8>, crate::CoreError> {
        key_bytes(&self.pq_public_key_data)
    }

    /// The key form `F0` ‖ `PQPublicKeyType` ‖ the key: what the `PQKeySet`
    /// that published it carried.
    ///
    /// ```
    /// # use serde_json::json;
    /// # use xrpl_core::types::ledger_object::PQPublicKey;
    /// # let entry: PQPublicKey = serde_json::from_value(json!({
    /// #     "Flags": 0, "Owner": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
    /// #     "PQPublicKeyType": 2, "PQPublicKeyData": "ABCD", "OwnerNode": "0", "PreviousTxnLgrSeq": 5,
    /// #     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
    /// # }))?;
    /// // `entry`: a PQPublicKey of type 2 holding AB CD.
    /// assert_eq!(entry.key_form()?, [0xF0, 0x02, 0xAB, 0xCD]);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`key_bytes`](Self::key_bytes).
    pub fn key_form(&self) -> Result<Vec<u8>, crate::CoreError> {
        key_form(self.pq_public_key_type, &self.pq_public_key_data)
    }

    /// The key id the entry answers for: its ledger key's input, and the
    /// account a reference to the key names (the `pq` feature;
    /// `crypto::pq_key::key_id`: of the raw ML-DSA-44 key, of a UOV key's
    /// key form).
    ///
    /// # Errors
    ///
    /// As [`key_bytes`](Self::key_bytes), and
    /// [`CoreError::InvalidKeyLength`](crate::CoreError::InvalidKeyLength)
    /// for data that is no post-quantum key.
    #[cfg(feature = "pq")]
    pub fn key_id(&self) -> Result<[u8; 20], crate::CoreError> {
        crate::crypto::pq_key::key_id(&self.key_bytes()?)
    }

    /// The entry as the signature checks take it
    /// (`crypto::pq_key::PqPublicKeyEntry`, for a `PqKeyLookup`): its type
    /// and key, which they check against each reference before they trust
    /// it. The `pq` feature.
    ///
    /// ```
    /// use serde_json::json;
    /// use xrpl_core::crypto::pq_key::key_id;
    /// use xrpl_core::types::ledger_object::PQPublicKey;
    ///
    /// let key = [4u8; 1312];
    /// let entry: PQPublicKey = serde_json::from_value(json!({
    ///     "Flags": 0, "Owner": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
    ///     "PQPublicKeyType": 2, "PQPublicKeyData": hex::encode_upper(key),
    ///     "OwnerNode": "0", "PreviousTxnLgrSeq": 5,
    ///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
    /// }))?;
    /// assert_eq!(entry.key_id()?, key_id(&key)?);
    /// assert_eq!(entry.to_entry()?.key_for(&key_id(&key)?), Some(&key[..]));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As [`key_bytes`](Self::key_bytes).
    #[cfg(feature = "pq")]
    pub fn to_entry(&self) -> Result<crate::crypto::pq_key::PqPublicKeyEntry, crate::CoreError> {
        Ok(crate::crypto::pq_key::PqPublicKeyEntry {
            key_type: self.pq_public_key_type,
            key: self.key_bytes()?,
        })
    }
}

/// `PublishedKey` ledger entry: XRPLF's `xrplf/uov` branch (@`666fc1d9d2`)
/// names [`PQPublicKey`] so (0x0092, ledger key SHA-512Half(`00 6B` ‖ key
/// id)), and its fields `PublicKeyType` (1, UOV) and `PublicKeyData` (the
/// 46,591-byte key) (`ledger_entries.macro:662-680` at `666fc1d9d2`). A
/// `PublicKeySet` publishes it.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::LedgerObject;
///
/// let node = json!({
///     "LedgerEntryType": "PublishedKey", "Flags": 0,
///     "Owner": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "PublicKeyType": 1, "PublicKeyData": "CD".repeat(8),
///     "OwnerNode": "0", "PreviousTxnLgrSeq": 5,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// });
/// let LedgerObject::PublishedKey(entry) = LedgerObject::from_value(node)? else {
///     panic!("not typed")
/// };
/// assert_eq!(entry.public_key_type, 1);
/// assert_eq!(entry.key_form()?[..3], [0xF0, 0x01, 0xCD]);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PublishedKey {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number; none are defined). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The key's algorithm (`PublicKeyType`): 1, UOV. Required.
    #[serde(rename = "PublicKeyType")]
    pub public_key_type: u8,
    /// The key, hex, without the key form's prefix (`PublicKeyData`). Required.
    #[serde(rename = "PublicKeyData")]
    pub public_key_data: String,
    /// The account that published the key (`Owner`). Required.
    #[serde(rename = "Owner")]
    pub owner: AccountId,
    /// Which page of the owner's directory lists this entry (`OwnerNode`). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// The last transaction that changed this entry (`PreviousTxnID`). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry
    /// (`PreviousTxnLgrSeq`). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
}

impl PublishedKey {
    /// The key's bytes (`PublicKeyData`).
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidHex`](crate::CoreError::InvalidHex) for data that
    /// is not hex.
    pub fn key_bytes(&self) -> Result<Vec<u8>, crate::CoreError> {
        key_bytes(&self.public_key_data)
    }

    /// The key form `F0` ‖ `PublicKeyType` ‖ the key.
    ///
    /// # Errors
    ///
    /// As [`key_bytes`](Self::key_bytes).
    pub fn key_form(&self) -> Result<Vec<u8>, crate::CoreError> {
        key_form(self.public_key_type, &self.public_key_data)
    }

    /// The key id the entry answers for (the `pq` feature): RIPEMD-160(SHA-256)
    /// of the key form.
    ///
    /// # Errors
    ///
    /// As [`PQPublicKey::key_id`].
    #[cfg(feature = "pq")]
    pub fn key_id(&self) -> Result<[u8; 20], crate::CoreError> {
        crate::crypto::pq_key::key_id(&self.key_bytes()?)
    }

    /// The entry as the signature checks take it (the `pq` feature).
    ///
    /// # Errors
    ///
    /// As [`key_bytes`](Self::key_bytes).
    #[cfg(feature = "pq")]
    pub fn to_entry(&self) -> Result<crate::crypto::pq_key::PqPublicKeyEntry, crate::CoreError> {
        Ok(crate::crypto::pq_key::PqPublicKeyEntry {
            key_type: self.public_key_type,
            key: self.key_bytes()?,
        })
    }
}

/// `Manifest` ledger entry (the `OnChainManifests` amendment): a validator
/// manifest that a `SetManifest` put in the ledger, field by field, with its
/// two signatures, so that any node can rebuild the signed bytes, verify
/// them and serve them to peers. One manifest is stored twice: at
/// [`keylet::manifest`](crate::hashes::keylet::manifest) of its master
/// key's name and of its signing key's, each copy naming the other in
/// `ManifestID`; the master key's account holds `ManifestID` too.
///
/// Three layouts, all read by this struct:
///
/// | | develop (`xrplf/quantum` @`683bd971f0`) | AlphaNet (`8b755aec22`) | `xrplf/uov` (`666fc1d9d2`) |
/// |---|---|---|---|
/// | entry type, key space | 0x004D, `'M'` | 0x021A, `'&'` | 0x004D, `'M'` |
/// | `PublicKey`, `SigningPubKey` | the keys | the keys; a UOV key as its key form | the keys; a UOV key as its `F2` reference |
/// | `MasterKeyForm`, `SigningKeyForm` | — | — | a UOV key's key form |
/// | `Version` | — | when the manifest has one | — |
/// | `OwnerNode` (an owner reserve) | yes | — | yes |
///
/// (`ledger_entries.macro:643-658` at `683bd971f0`, `633-651` at
/// `8b755aec22`, `643-660` at `666fc1d9d2`.)
/// [`manifest_bytes`](Self::manifest_bytes) rebuilds the signed manifest
/// from any of them, as `xrpld` does.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::crypto::{KeyType, Keypair, Seed};
/// use xrpl_core::manifest;
/// use xrpl_core::types::LedgerObject;
///
/// let master = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Ed25519))?;
/// let signing = Keypair::from_seed(&Seed::from_bytes([2; 16], KeyType::Secp256k1))?;
/// let bytes = manifest::sign_manifest(&master, &signing, 7, None)?;
/// // The copy at the master key, as xrpld 683bd971f0 writes it.
/// let mut node = manifest::decode_manifest(&bytes)?;
/// node["LedgerEntryType"] = json!("Manifest");
/// node["Flags"] = json!(0);
/// node["Account"] = json!(master.classic_address());
/// node["OwnerNode"] = json!("0");
/// node["PreviousTxnLgrSeq"] = json!(9);
/// node["PreviousTxnID"] = json!("ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99");
/// let LedgerObject::Manifest(entry) = LedgerObject::from_value(node)? else { panic!("not typed") };
/// assert_eq!(entry.sequence, 7);
/// assert_eq!(entry.manifest_bytes()?, bytes);
/// assert!(manifest::verify_manifest(&entry.manifest_bytes()?)?);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Manifest {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number; none are defined). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The master key's account, which paid for the `SetManifest`
    /// (`Account`). Required.
    #[serde(rename = "Account")]
    pub account: AccountId,
    /// The master key, hex (`PublicKey`): on `xrplf/uov` a UOV key's `F2`
    /// reference, its form then in `MasterKeyForm`. Required.
    #[serde(rename = "PublicKey")]
    pub public_key: String,
    /// The signing key, hex (`SigningPubKey`); absent after a revocation.
    #[serde(
        rename = "SigningPubKey",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub signing_pub_key: Option<String>,
    /// A UOV master key's key form, hex (`MasterKeyForm`; `xrplf/uov` only).
    #[serde(
        rename = "MasterKeyForm",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub master_key_form: Option<String>,
    /// A UOV signing key's key form, hex (`SigningKeyForm`; `xrplf/uov` only).
    #[serde(
        rename = "SigningKeyForm",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub signing_key_form: Option<String>,
    /// The manifest's sequence (`Sequence`); `u32::MAX` for a revocation.
    /// Required.
    #[serde(rename = "Sequence")]
    pub sequence: u32,
    /// The manifest's format version (`Version`; AlphaNet keeps it when the
    /// manifest has one).
    #[serde(rename = "Version", default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u16>,
    /// The validator's domain, hex (`Domain`).
    #[serde(rename = "Domain", default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// The master key's signature, hex (`MasterSignature`). Required.
    #[serde(rename = "MasterSignature")]
    pub master_signature: String,
    /// The signing key's signature, hex (`Signature`); absent after a
    /// revocation.
    #[serde(rename = "Signature", default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    /// The other copy of the manifest (`ManifestID`).
    #[serde(
        rename = "ManifestID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub manifest_id: Option<Hash256>,
    /// Which page of the account's directory lists this copy (`OwnerNode`;
    /// the develop numbers, where each copy holds an owner reserve).
    #[serde(rename = "OwnerNode", default, skip_serializing_if = "Option::is_none")]
    pub owner_node: Option<String>,
    /// The last transaction that changed this entry (`PreviousTxnID`). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry
    /// (`PreviousTxnLgrSeq`). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
}

impl Manifest {
    /// The signed manifest the entry holds, rebuilt as `xrpld` rebuilds it
    /// from either layout (`manifest::manifest_from_entry`;
    /// `manifestFromLedgerEntry`, `Manifest.cpp:548-568` at `8b755aec22`;
    /// `manifestFromSLE`, `Manifest.cpp:600-617` at `666fc1d9d2`): the bytes
    /// both keys signed, which `manifest::verify_manifest` checks.
    ///
    /// # Errors
    ///
    /// The errors of `manifest::manifest_from_entry` (a codec error for a
    /// field that does not encode).
    pub fn manifest_bytes(&self) -> Result<Vec<u8>, crate::CoreError> {
        let json =
            serde_json::to_value(self).map_err(|e| crate::CoreError::CodecError(e.to_string()))?;
        crate::manifest::manifest_from_entry(&json)
    }

    /// Whether the entry records a revocation of its master key (sequence
    /// `u32::MAX`).
    #[must_use]
    pub fn is_revocation(&self) -> bool {
        self.sequence == crate::manifest::REVOKED_SEQUENCE
    }
}

fn key_bytes(hex_key: &str) -> Result<Vec<u8>, crate::CoreError> {
    hex::decode(hex_key).map_err(|e| crate::CoreError::InvalidHex(e.to_string()))
}

fn key_form(key_type: u8, hex_key: &str) -> Result<Vec<u8>, crate::CoreError> {
    let key = key_bytes(hex_key)?;
    let mut form = Vec::with_capacity(2 + key.len());
    form.extend_from_slice(&[0xF0, key_type]);
    form.extend_from_slice(&key);
    Ok(form)
}

/// The post-quantum ledger entry types modelled beside `rippled`'s
/// ([`NAMES`](super::NAMES)), by `LedgerEntryType`.
///
/// ```
/// use xrpl_core::types::ledger_object::POST_QUANTUM_NAMES;
///
/// assert_eq!(POST_QUANTUM_NAMES, ["Manifest", "PQPublicKey", "PublishedKey"]);
/// ```
pub const POST_QUANTUM_NAMES: &[&str] = &["Manifest", "PQPublicKey", "PublishedKey"];
