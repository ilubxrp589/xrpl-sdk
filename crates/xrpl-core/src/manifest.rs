//! Validator manifests: the signed statement with which a validator's
//! long-lived **master** key names its current **signing** (ephemeral) key,
//! as `xrpld` reads and checks one (`deserializeManifest` and
//! `Manifest::verify`, `src/libxrpl/server/Manifest.cpp:65-234` of XRPLF's
//! `xrplf/quantum` branch at `683bd971f0`; the format is the same in every
//! `rippled` release).
//!
//! A manifest is an object of these fields, in canonical field order:
//!
//! | Field | Type | Required |
//! |---|---|---|
//! | `PublicKey` | Blob | the master key |
//! | `MasterSignature` | Blob | the master key's signature |
//! | `Sequence` | UInt32 | yes; `u32::MAX` revokes the master key |
//! | `Version` | UInt16 | default 0, the only version read |
//! | `Domain` | Blob | optional |
//! | `SigningPubKey` | Blob | yes, unless it is a revocation |
//! | `Signature` | Blob | the signing key's signature, unless it is a revocation |
//!
//! Both keys sign the same bytes, `"MAN\0"` ‖ the manifest without its two
//! signature fields (which are not signing fields), each as it signs any XRPL
//! data: secp256k1 over SHA-512Half of them, Ed25519, ML-DSA-44 and
//! Falcon-512 over the bytes themselves. A master key may be secp256k1,
//! Ed25519 or (with the `pq` feature, where `Quantum` is enabled) ML-DSA-44;
//! a validator's signing key secp256k1 or ML-DSA-44 (`KeyAlgorithm.h`,
//! `isKeyAllowed`). With the `falcon` feature, either key may also be a
//! Falcon-512 key (where `QuantumFalcon` is enabled; Falcon may play every
//! role, `key_algorithms.macro:54-64` of `xrplf/falcon`): two Falcon keys
//! make a 3,144-byte manifest, 3,168 with a 22-byte `Domain`, the sizes of
//! AlphaNet's list publisher and validator manifests. The two keys must
//! differ.
//!
//! On AlphaNet (`alphanet` @`a867de5e6`), with the `slhdsa` feature, either
//! key may be an SLH-DSA-SHA2-128s key (33 bytes, `F5` first; where
//! `QuantumSphincs` is enabled): two of them make a manifest of about 15.8
//! KB, within the bound `xrpld` sets for a manifest in a validator list when
//! `QuantumSphincs` is enabled (`kMaxSphincsManifestBytes`, 15,928 bytes;
//! the whole manifest stays within [`MAX_MANIFEST_LEN`]). An ML-DSA-65 key (the
//! `mldsa65` feature) is an account key only: `xrpld` reads no manifest that
//! names one (`manifestKey`, `Manifest.cpp:83-85`), so [`sign_manifest`]
//! refuses one and [`verify_manifest`] answers `false`.
//!
//! With the `shrincs` feature, either key may be a SHRINCS key (49 bytes,
//! `F7` first; where `QuantumShrincs` is enabled; `manifestKeysEnabled`,
//! `Manifest.cpp:218-228`). Like a secp256k1 key it signs SHA-512Half of the
//! bytes below, and the SDK signs statelessly (5,777 bytes): two SHRINCS keys
//! make a manifest of 11,668 bytes, 11,798 with a 128-byte `Domain`, within
//! the 11,802 bytes `xrpld` allows a manifest in a validator list while
//! `QuantumShrincs` is enabled
//! ([`shrincs::MAX_LISTED_MANIFEST_LEN`](crate::crypto::shrincs::MAX_LISTED_MANIFEST_LEN)).
//! [`verify_manifest`] also takes the stateful master signatures XRPLF's
//! validator-keys tool makes (AlphaNet's validators' manifests, 6,511 bytes).
//!
//! Under the `OnChainManifests` amendment of that branch, `submit
//! {"manifest": <hex>}` puts a manifest on the ledger
//! (`Client::submit_manifest` in `xrpl-client`): `xrpld` builds the
//! `SetManifest` envelope itself and stores the manifest in two `Manifest`
//! entries, at
//! [`keylet::manifest`](crate::hashes::keylet::manifest)(master) and
//! (unless it is a revocation) at `keylet::manifest`(signing key).
//!
//! # UOV validator keys
//!
//! On XRPLF's UOV branches (AlphaNet's `xrplf/alphanet-uov-falcon`
//! @`8b755aec22`, and `xrplf/uov` @`666fc1d9d2`) either key may be a UOV key
//! (with the `pq` feature). A manifest then holds the key's 46,593-byte key
//! form `F0 01` ‖ key, never a reference, and the key signs `"MAN\0"` ‖ the
//! fields (key forms included, so about 46.7 to 93.5 KB) with a 135-byte
//! signature (`Manifest.cpp:269-299` at the 12-05 `xrplf/uov` pin). A UOV
//! master key needs a UOV signing key; a secp256k1, Ed25519 or ML-DSA-44
//! master may name a UOV signing key (`manifestKeysEnabled`,
//! `Manifest.cpp:212-232` at `8b755aec22`). The largest manifest `xrpld` takes is
//! [`MAX_MANIFEST_LEN`] (96,000 bytes) under `QuantumUOV`.
//!
//! `xrpld` names a UOV key by its 33-byte validator reference `F2` ‖
//! SHA-512Half(key form) ([`manifest_key_name`]): in validator lists, in
//! `[validators]`, as a validation's signing key, and as the ledger key of
//! its `Manifest` entries. A `SetManifest` of a UOV master is paid by the
//! account of that reference ([`set_manifest_account`];
//! `SetManifest.cpp:111-118, 166-171` at `8b755aec22`), the account no key
//! can sign for, whose ID equals the validator's NodeID.
//!
//! The `Manifest` entries differ by network: on AlphaNet each copy holds the
//! key forms in `PublicKey` and `SigningPubKey`; on `xrplf/uov` it holds the
//! references there and the forms in `MasterKeyForm` and `SigningKeyForm`
//! (`ledger_entries.macro:643-661`, `SetManifest.cpp:443-516` at
//! `666fc1d9d2`). [`manifest_from_entry`] rebuilds the signed manifest from
//! either.
//!
//! ```
//! use xrpl_core::crypto::{Keypair, Seed};
//! use xrpl_core::manifest;
//!
//! let master = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
//! let signing = Keypair::from_seed(&Seed::from_bytes([4; 16], xrpl_core::crypto::KeyType::Secp256k1))?;
//! let bytes = manifest::sign_manifest(&master, &signing, 1, None)?;
//! assert!(manifest::verify_manifest(&bytes)?);
//! let json = manifest::decode_manifest(&bytes)?;
//! assert_eq!(json["Sequence"], 1);
//! assert_eq!(json["PublicKey"], hex::encode_upper(master.public_key()));
//! # Ok::<(), xrpl_core::CoreError>(())
//! ```

use crate::codec::{decode_transaction_binary, encode_for_signing, encode_transaction_json};
use crate::crypto::signing_key::{checked_public_key, sign_with};
use crate::crypto::{verify_signing_data, SigningKey};
use crate::types::AccountId;
use crate::CoreError;
use serde_json::{json, Map, Value};

/// The sequence that revokes a master key (`Manifest::revoked`,
/// `Manifest.cpp:255-261`).
pub const REVOKED_SEQUENCE: u32 = u32::MAX;

/// The largest manifest `xrpld` takes where `QuantumUOV` is enabled
/// (`kMaxManifestBytes`, `Manifest.h:302` at `8b755aec22`): room for a UOV
/// master and a UOV signing key (93,474 bytes; 93,608 with a `Version` and a
/// 128-byte `Domain`). Without it, 358 bytes (classical keys) or 7,616 with
/// `Quantum` (ML-DSA-44 keys).
pub const MAX_MANIFEST_LEN: usize = 96_000;

/// The bytes both keys of a manifest sign: `"MAN\0"` (`HashPrefix::Manifest`,
/// `HashPrefix.h:84`) ‖ the manifest's fields without `MasterSignature` and
/// `Signature` (`xrpl::verify(st, HashPrefix::Manifest, …)`,
/// `Manifest.cpp:216-234`).
///
/// ```
/// use serde_json::json;
/// use xrpl_core::manifest::manifest_signing_data;
///
/// let fields = json!({"PublicKey": "0330E7FC9D56BB25D6893BA3F317AE5BCF33B3291BD63DB32654A313222F7FD020",
///     "Sequence": 2, "MasterSignature": "AB"});
/// let data = manifest_signing_data(&fields)?;
/// assert!(data.starts_with(b"MAN\0"));
/// assert!(!data.windows(2).any(|w| w == [0x71, 0x12])); // no MasterSignature
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// The codec's errors for fields that do not encode.
pub fn manifest_signing_data(manifest: &Value) -> Result<Vec<u8>, CoreError> {
    let fields = encode_for_signing(manifest)?;
    let mut data = b"MAN\0".to_vec();
    data.extend_from_slice(fields.get(4..).unwrap_or_default());
    Ok(data)
}

/// A manifest in which `master` names `signing` as its signing key at
/// `sequence` (above the last one it published), with an optional `domain`,
/// signed by both keys. Returns its bytes, as `xrpld` reads them (`submit
/// {"manifest": hex}`, a `[validator_token]`, `TMManifests`).
///
/// With the `pq` feature either key may be an ML-DSA-44 key; the manifest
/// then holds its full 1312 bytes (a manifest never holds a reference). A
/// UOV key (a UOV [`Keypair`](crate::crypto::Keypair), whose public key is a
/// reference) goes in as its key form, its verifying key; a UOV master key
/// needs a UOV signing key. With the `falcon` feature either may be a
/// Falcon-512 key (897 bytes).
///
/// ```
/// use xrpl_core::crypto::{KeyType, Keypair, Seed};
/// use xrpl_core::manifest;
///
/// let master = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Ed25519))?;
/// let signing = Keypair::from_seed(&Seed::from_bytes([2; 16], KeyType::Secp256k1))?;
/// let bytes = manifest::sign_manifest(&master, &signing, 7, Some("example.com"))?;
/// assert!(manifest::verify_manifest(&bytes)?);
/// assert_eq!(manifest::decode_manifest(&bytes)?["Domain"], hex::encode_upper("example.com"));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::ValidationError`] for a `sequence` of [`REVOKED_SEQUENCE`]
/// (see [`revoke_master_key`]), two keys that are the same, or a UOV master
/// with a signing key that is not UOV; the keys' own errors
/// ([`CoreError::SigningKeyFailed`] for a public key that is not one the XRP
/// Ledger takes).
pub fn sign_manifest<M: SigningKey + ?Sized, S: SigningKey + ?Sized>(
    master: &M,
    signing: &S,
    sequence: u32,
    domain: Option<&str>,
) -> Result<Vec<u8>, CoreError> {
    if sequence == REVOKED_SEQUENCE {
        return Err(CoreError::ValidationError(
            "a manifest at sequence u32::MAX revokes the master key: use revoke_master_key".into(),
        ));
    }
    let master_key = manifest_key(master)?;
    let signing_key = manifest_key(signing)?;
    if master_key == signing_key {
        return Err(CoreError::ValidationError(
            "a manifest's signing key must differ from its master key".into(),
        ));
    }
    if is_uov_key_form(master_key) && !is_uov_key_form(signing_key) {
        return Err(CoreError::ValidationError(
            "a UOV master key signs only for a UOV signing key (manifestKeysEnabled)".into(),
        ));
    }
    let mut fields = Map::new();
    fields.insert("PublicKey".into(), json!(hex::encode_upper(master_key)));
    fields.insert(
        "SigningPubKey".into(),
        json!(hex::encode_upper(signing_key)),
    );
    fields.insert("Sequence".into(), json!(sequence));
    if let Some(domain) = domain {
        fields.insert("Domain".into(), json!(hex::encode_upper(domain)));
    }
    let data = manifest_signing_data(&Value::Object(fields.clone()))?;
    let signature = sign_with(signing, &data)?;
    fields.insert("Signature".into(), json!(hex::encode_upper(signature)));
    let master_signature = sign_with(master, &data)?;
    fields.insert(
        "MasterSignature".into(),
        json!(hex::encode_upper(master_signature)),
    );
    encode_transaction_json(&Value::Object(fields))
}

/// The manifest that revokes `master` for good: [`REVOKED_SEQUENCE`], no
/// signing key, and the master key's signature only (`Manifest.cpp:140-149`).
///
/// ```
/// use xrpl_core::crypto::{KeyType, Keypair, Seed};
/// use xrpl_core::manifest;
///
/// let master = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Ed25519))?;
/// let bytes = manifest::revoke_master_key(&master)?;
/// assert!(manifest::verify_manifest(&bytes)?);
/// assert_eq!(manifest::decode_manifest(&bytes)?["Sequence"], u32::MAX);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// The key's own errors.
pub fn revoke_master_key<M: SigningKey + ?Sized>(master: &M) -> Result<Vec<u8>, CoreError> {
    let master_key = manifest_key(master)?;
    let mut fields = Map::new();
    fields.insert("PublicKey".into(), json!(hex::encode_upper(master_key)));
    fields.insert("Sequence".into(), json!(REVOKED_SEQUENCE));
    let data = manifest_signing_data(&Value::Object(fields.clone()))?;
    let master_signature = sign_with(master, &data)?;
    fields.insert(
        "MasterSignature".into(),
        json!(hex::encode_upper(master_signature)),
    );
    encode_transaction_json(&Value::Object(fields))
}

/// A key a manifest may hold: one the XRP Ledger takes, never a reference
/// (`F1` or `F2`): manifests always carry full keys (`isKeyAllowed` matches
/// only real key algorithms, `KeyAlgorithm.cpp:31-53`). A UOV key, whose
/// public key is a reference, is held as its key form (its verifying key).
fn manifest_key<K: SigningKey + ?Sized>(key: &K) -> Result<&[u8], CoreError> {
    let public_key = checked_public_key(key.public_key())?;
    #[cfg(feature = "mldsa65")]
    if crate::crypto::mldsa65::is_public_key(public_key) {
        return Err(CoreError::SigningKeyFailed(
            "an ML-DSA-65 key is an account key: no manifest holds one (Manifest.cpp:83-85)".into(),
        ));
    }
    if public_key.len() == 21 && public_key.first() == Some(&0xF1) {
        #[cfg(feature = "pq")]
        {
            let form = key.verifying_key();
            let id = crate::crypto::pq_key::account_reference_key_id(public_key);
            if is_uov_key_form(form) && crate::crypto::pq_key::key_id(form).ok() == id {
                return Ok(form);
            }
        }
        return Err(CoreError::SigningKeyFailed(
            "a manifest holds full keys, never an account reference".into(),
        ));
    }
    Ok(public_key)
}

/// The length of a UOV key form: `F0 01` and the 46,591-byte key.
const UOV_KEY_FORM_LEN: usize = 2 + 46_591;

/// Whether `key` is a UOV key form (`F0 01` and 46,591 bytes;
/// `inlineKeyType`, `PQPublicKey.cpp:374-382` at `8b755aec22`). Its shape
/// only, so it answers without the `pq` feature too.
fn is_uov_key_form(key: &[u8]) -> bool {
    key.len() == UOV_KEY_FORM_LEN && key.starts_with(&[0xF0, 0x01])
}

/// The name `xrpld` gives a key a manifest holds (`manifestMasterKey`,
/// `SetManifest.cpp:111-118` at `8b755aec22`; `deserializeManifest`): a UOV
/// key form is named by its 33-byte validator reference `F2` ‖
/// SHA-512Half(key form); any other key by itself. The name is what a
/// validator list, `[validators]` and a validation carry, and what
/// [`keylet::manifest`](crate::hashes::keylet::manifest) takes. Naming
/// needs only a hash, not UOV's arithmetic, so it holds without the `pq`
/// feature too: a build without it reads AlphaNet's UOV manifests (their
/// `SetManifest` account, their `Manifest` entries' keys) as `xrpld` does.
///
/// ```
/// use xrpl_core::crypto::sha512_half;
/// use xrpl_core::manifest::manifest_key_name;
///
/// let secp256k1 = hex::decode("0330E7FC9D56BB25D6893BA3F317AE5BCF33B3291BD63DB32654A313222F7FD020")?;
/// assert_eq!(manifest_key_name(&secp256k1), secp256k1);
/// // A UOV key form (F0 01 and 46,591 bytes): F2 and the SHA-512Half of the form.
/// let mut form = vec![0xF0, 0x01];
/// form.extend([5u8; 46_591]);
/// let name = manifest_key_name(&form);
/// assert_eq!((name.len(), name[0]), (33, 0xF2));
/// assert_eq!(name[1..], sha512_half(&form));
/// # Ok::<(), hex::FromHexError>(())
/// ```
#[must_use]
pub fn manifest_key_name(key: &[u8]) -> Vec<u8> {
    if is_uov_key_form(key) {
        let mut name = Vec::with_capacity(33);
        name.push(0xF2);
        name.extend_from_slice(&crate::crypto::sha512_half(key));
        return name;
    }
    key.to_vec()
}

/// The account of a manifest's `SetManifest` envelope, which pays its fee:
/// the account ID of the master key's [name](manifest_key_name)
/// (`calcAccountID(masterKey)`, `SetManifest.cpp:166-171` at `8b755aec22`;
/// `canonicalSetManifest`). For a UOV master key that is RIPEMD-160(SHA-256)
/// of its 33-byte validator reference, the same 20 bytes as the validator's
/// NodeID; no key can sign transactions for that account.
///
/// ```
/// use xrpl_core::crypto::{Keypair, Seed};
/// use xrpl_core::manifest;
///
/// let master = Keypair::from_seed(&Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?)?;
/// let signing = Keypair::from_seed(&Seed::from_bytes([4; 16], xrpl_core::crypto::KeyType::Secp256k1))?;
/// let bytes = manifest::sign_manifest(&master, &signing, 1, None)?;
/// assert_eq!(manifest::set_manifest_account(&bytes)?, master.account_id());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// A codec error for bytes that do not decode;
/// [`CoreError::ValidationError`] for a manifest without a master key.
pub fn set_manifest_account(manifest: &[u8]) -> Result<AccountId, CoreError> {
    let json = decode_manifest(manifest)?;
    let master = json
        .get("PublicKey")
        .and_then(Value::as_str)
        .ok_or_else(|| CoreError::ValidationError("a manifest without PublicKey".into()))?;
    let master = hex::decode(master).map_err(|e| CoreError::InvalidHex(e.to_string()))?;
    Ok(AccountId::from_bytes(
        crate::crypto::signing::public_key_to_account_id(&manifest_key_name(&master)),
    ))
}

/// The canonical `Fee` of a manifest's `SetManifest`: `base_fee` × (100 +
/// 10 × the manifest's bytes) drops (`canonicalSetManifestFee`,
/// `SetManifest.cpp:184-212` at `8b755aec22`; the same rule on the develop
/// numbers), where `base_fee` is the voted reference fee. `None` where
/// `xrpld` has none: a zero base fee, an empty manifest, or a fee that
/// overflows or exceeds 100 billion XRP.
///
/// ```
/// use xrpl_core::manifest::set_manifest_fee_drops;
///
/// // An Ed25519/Ed25519 manifest of 208 bytes (SetManifest_test.cpp:965-992).
/// assert_eq!(set_manifest_fee_drops(10, 208), Some(21_800));
/// // A UOV master and a UOV signing key: 93,474 bytes.
/// assert_eq!(set_manifest_fee_drops(10, 93_474), Some(9_348_400));
/// assert_eq!(set_manifest_fee_drops(0, 208), None);
/// ```
#[must_use]
pub fn set_manifest_fee_drops(base_fee: u64, manifest_len: usize) -> Option<u64> {
    const MAX_DROPS: u64 = 100_000_000_000_000_000;
    let bytes = u64::try_from(manifest_len).ok().filter(|b| *b > 0)?;
    let units = bytes.checked_mul(10)?.checked_add(100)?;
    let fee = units.checked_mul(base_fee).filter(|f| *f > 0)?;
    (fee <= MAX_DROPS && i64::try_from(fee).is_ok()).then_some(fee)
}

/// The manifest a `Manifest` ledger entry holds, as `xrpld` rebuilds it
/// (`manifestFromLedgerEntry`, `Manifest.cpp:548-568` at `8b755aec22`;
/// `manifestFromSLE`, `Manifest.cpp:600-617` at `666fc1d9d2`): `Sequence`,
/// `PublicKey`, `MasterSignature`, and when present `SigningPubKey`,
/// `Signature`, `Domain` and `Version`, serialized canonically. Where the
/// entry has `MasterKeyForm` or `SigningKeyForm` (`xrplf/uov`, a UOV key
/// stored by its reference), the key form takes the reference's place, as
/// in the bytes the keys signed. The signatures are not checked here:
/// [`verify_manifest`] checks them. `entry` is the entry's JSON (the `node`
/// of `ledger_entry`).
///
/// ```
/// use serde_json::json;
/// use xrpl_core::crypto::{KeyType, Keypair, Seed};
/// use xrpl_core::manifest;
///
/// let master = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Ed25519))?;
/// let signing = Keypair::from_seed(&Seed::from_bytes([2; 16], KeyType::Secp256k1))?;
/// let bytes = manifest::sign_manifest(&master, &signing, 7, None)?;
/// let mut entry = manifest::decode_manifest(&bytes)?;
/// entry["LedgerEntryType"] = json!("Manifest");
/// entry["Account"] = json!(master.classic_address());
/// entry["Flags"] = json!(0);
/// assert_eq!(manifest::manifest_from_entry(&entry)?, bytes);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::ValidationError`] for an entry without `Sequence`,
/// `PublicKey` or `MasterSignature`; the codec's errors.
pub fn manifest_from_entry(entry: &Value) -> Result<Vec<u8>, CoreError> {
    let mut fields = Map::new();
    let copy = |fields: &mut Map<String, Value>, to: &str, from: &[&str]| {
        if let Some(value) = from.iter().find_map(|name| entry.get(*name)) {
            fields.insert(to.to_string(), value.clone());
        }
    };
    copy(&mut fields, "Sequence", &["Sequence"]);
    copy(&mut fields, "PublicKey", &["MasterKeyForm", "PublicKey"]);
    copy(&mut fields, "MasterSignature", &["MasterSignature"]);
    copy(
        &mut fields,
        "SigningPubKey",
        &["SigningKeyForm", "SigningPubKey"],
    );
    copy(&mut fields, "Signature", &["Signature"]);
    copy(&mut fields, "Domain", &["Domain"]);
    copy(&mut fields, "Version", &["Version"]);
    for required in ["Sequence", "PublicKey", "MasterSignature"] {
        if !fields.contains_key(required) {
            return Err(CoreError::ValidationError(format!(
                "a Manifest entry without {required}"
            )));
        }
    }
    encode_transaction_json(&Value::Object(fields))
}

/// A manifest's fields as JSON (hex for the keys, signatures and domain).
///
/// # Errors
///
/// A codec error for bytes that do not decode.
pub fn decode_manifest(bytes: &[u8]) -> Result<Value, CoreError> {
    decode_transaction_binary(bytes)
}

/// Whether a manifest is one `xrpld` accepts as signed (`Manifest::verify`,
/// `Manifest.cpp:216-234`, with the shape rules of `deserializeManifest`):
/// version 0, a master key, a sequence, and either a revocation (no signing
/// key, no `Signature`) or a different signing key with its `Signature`;
/// both signatures over [`manifest_signing_data`]. Whether a key type is
/// allowed under a ledger's rules (ML-DSA-44 needs `Quantum`, Falcon-512
/// `QuantumFalcon`) is not checked
/// here.
///
/// ```
/// use xrpl_core::crypto::{KeyType, Keypair, Seed};
/// use xrpl_core::manifest;
///
/// let master = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Ed25519))?;
/// let signing = Keypair::from_seed(&Seed::from_bytes([2; 16], KeyType::Secp256k1))?;
/// let mut bytes = manifest::sign_manifest(&master, &signing, 7, None)?;
/// let last = bytes.len() - 1;
/// bytes[last] ^= 1; // a byte of the master signature
/// assert!(!manifest::verify_manifest(&bytes)?);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// A codec error for bytes that do not decode; [`CoreError::InvalidHex`]
/// for a field that is not hex.
pub fn verify_manifest(bytes: &[u8]) -> Result<bool, CoreError> {
    let manifest = decode_manifest(bytes)?;
    let field = |name: &str| -> Result<Option<Vec<u8>>, CoreError> {
        manifest
            .get(name)
            .and_then(Value::as_str)
            .map(|s| hex::decode(s).map_err(|e| CoreError::InvalidHex(format!("{name}: {e}"))))
            .transpose()
    };
    let version = manifest.get("Version").and_then(Value::as_u64).unwrap_or(0);
    let sequence = manifest.get("Sequence").and_then(Value::as_u64);
    let (Some(master), Some(master_signature), Some(sequence), 0) = (
        field("PublicKey")?,
        field("MasterSignature")?,
        sequence,
        version,
    ) else {
        return Ok(false);
    };
    // xrpld reads no manifest that names an ML-DSA-65 key (Manifest.cpp:83-85).
    #[cfg(feature = "mldsa65")]
    if crate::crypto::mldsa65::is_public_key(&master)
        || field("SigningPubKey")?.is_some_and(|k| crate::crypto::mldsa65::is_public_key(&k))
    {
        return Ok(false);
    }
    let data = manifest_signing_data(&manifest)?;
    let revoked = sequence == u64::from(REVOKED_SEQUENCE);
    match (field("SigningPubKey")?, field("Signature")?) {
        (None, None) if revoked => {}
        (Some(signing), Some(signature)) if !revoked && signing != master => {
            if !verify_signing_data(&signing, &data, &signature)? {
                return Ok(false);
            }
        }
        _ => return Ok(false),
    }
    verify_signing_data(&master, &data, &master_signature)
}
