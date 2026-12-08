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
//! Under the `OnChainManifests` amendment of that branch, `submit
//! {"manifest": <hex>}` puts a manifest on the ledger
//! (`Client::submit_manifest` in `xrpl-client`): `xrpld` builds the
//! `SetManifest` envelope itself and stores the manifest in two `Manifest`
//! entries, at
//! [`keylet::manifest`](crate::hashes::keylet::manifest)(master) and
//! (unless it is a revocation) at `keylet::manifest`(signing key).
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
use crate::CoreError;
use serde_json::{json, Map, Value};

/// The sequence that revokes a master key (`Manifest::revoked`,
/// `Manifest.cpp:255-261`).
pub const REVOKED_SEQUENCE: u32 = u32::MAX;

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
/// then holds its full 1312 bytes (a manifest never holds a reference).
/// With the `falcon` feature either may be a Falcon-512 key (897 bytes).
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
/// (see [`revoke_master_key`]) or two keys that are the same; the keys' own
/// errors ([`CoreError::SigningKeyFailed`] for a public key that is not one
/// the XRP Ledger takes).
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
    let master_key = manifest_key(master.public_key())?;
    let signing_key = manifest_key(signing.public_key())?;
    if master_key == signing_key {
        return Err(CoreError::ValidationError(
            "a manifest's signing key must differ from its master key".into(),
        ));
    }
    let mut fields = Map::new();
    fields.insert("PublicKey".into(), json!(hex::encode_upper(master_key)));
    fields.insert("SigningPubKey".into(), json!(hex::encode_upper(signing_key)));
    fields.insert("Sequence".into(), json!(sequence));
    if let Some(domain) = domain {
        fields.insert("Domain".into(), json!(hex::encode_upper(domain)));
    }
    let data = manifest_signing_data(&Value::Object(fields.clone()))?;
    let signature = sign_with(signing, &data)?;
    fields.insert("Signature".into(), json!(hex::encode_upper(signature)));
    let master_signature = sign_with(master, &data)?;
    fields.insert("MasterSignature".into(), json!(hex::encode_upper(master_signature)));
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
    let master_key = manifest_key(master.public_key())?;
    let mut fields = Map::new();
    fields.insert("PublicKey".into(), json!(hex::encode_upper(master_key)));
    fields.insert("Sequence".into(), json!(REVOKED_SEQUENCE));
    let data = manifest_signing_data(&Value::Object(fields.clone()))?;
    let master_signature = sign_with(master, &data)?;
    fields.insert("MasterSignature".into(), json!(hex::encode_upper(master_signature)));
    encode_transaction_json(&Value::Object(fields))
}

/// A key a manifest may hold: one the XRP Ledger takes, never a reference
/// (`F1` or `F2`): manifests always carry full keys (`isKeyAllowed` matches
/// only real key algorithms, `KeyAlgorithm.cpp:31-53`).
fn manifest_key(public_key: &[u8]) -> Result<&[u8], CoreError> {
    let key = checked_public_key(public_key)?;
    if key.len() == 21 && key.first() == Some(&0xF1) {
        return Err(CoreError::SigningKeyFailed(
            "a manifest holds full keys, never an account reference".into(),
        ));
    }
    Ok(key)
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
