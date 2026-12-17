//! P-256 (NIST secp256r1) keys and signatures, as `xrpld` 5f17c29 (AlphaNet)
//! takes them behind its `Passkey` amendment: [`KeyType::P256`](crate::address::KeyType::P256),
//! the `passkey` feature.
//!
//! - **The key** is 65 bytes, `F6 ‖ x ‖ y` (`PublicKey.h:60`): the `F6`
//!   prefix in place of SEC1's `04`. Its account is RIPEMD-160(SHA-256(the
//!   65 bytes)), as for every key.
//! - **A signature** is ECDSA over SHA-256 of the message, in strict DER,
//!   with S at most half the group order (`PublicKey.cpp:594-606`): xrpld
//!   refuses the high-S twin. [`sign`] makes S low; [`low_s`] makes another
//!   signer's S low.
//! - **A seed** derives the key as xrpld's `generateKeyPair(KeyType::P256,
//!   seed)` does (`SecretKey.cpp:928-934`, `:1181-1184`): the seed's
//!   secp256k1 root key, the first SHA-512Half(seed ‖ n), n = 0 to 127, that
//!   is a secp256k1 secret, is the P-256 scalar. No RPC of xrpld makes such a
//!   key ("P256 keys live in passkey authenticators", `KeyType.h:20`): a real
//!   passkey's key never leaves its authenticator, and
//!   [`transaction::passkey`](crate::transaction::passkey) takes what the
//!   authenticator returns. A seed-derived key is for tests, drills and
//!   software authenticators.
//!
//! ```
//! use xrpl_core::address::{decode_seed, KeyType};
//! use xrpl_core::crypto::{p256, Keypair, Seed};
//!
//! // A family seed read as a P-256 seed.
//! let (bytes, _) = decode_seed("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
//! let seed = Seed::from_bytes(bytes, KeyType::P256);
//! let keys = Keypair::from_seed(&seed)?;
//! assert_eq!(keys.public_key().len(), 65);
//! assert_eq!(keys.public_key()[0], 0xF6);
//! let signature = keys.sign_message(b"STX\0...")?;
//! assert!(p256::is_low_s(&signature)?);
//! assert!(p256::verify(keys.public_key(), b"STX\0...", &signature)?);
//! assert!(!p256::verify(keys.public_key(), b"STX\0..!", &signature)?);
//! # Ok::<(), xrpl_core::CoreError>(())
//! ```

use crate::CoreError;
use ::p256::ecdsa::signature::hazmat::PrehashVerifier;
use ::p256::ecdsa::{Signature, VerifyingKey};
use ::p256::elliptic_curve::sec1::ToSec1Point;
use ::p256::{FieldBytes, NistP256, SecretKey};
use ecdsa::hazmat::sign_prehashed_rfc6979;
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, Zeroizing};

/// A P-256 public key's length: `F6 ‖ x ‖ y`.
pub const PUBLIC_KEY_LEN: usize = 65;

/// The first byte of a P-256 public key as the XRP Ledger writes it.
pub const PREFIX: u8 = 0xF6;

/// Half the P-256 group order, `(n - 1) / 2`, big-endian: a low-S signature
/// has S at most this (`kP256HalfOrder`, `PublicKey.cpp:491-495`).
const HALF_ORDER: [u8; 32] = [
    0x7F, 0xFF, 0xFF, 0xFF, 0x80, 0x00, 0x00, 0x00, 0x7F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xDE, 0x73, 0x7D, 0x56, 0xD3, 0x8B, 0xCF, 0x42, 0x79, 0xDC, 0xE5, 0x61, 0x7E, 0x31, 0x92, 0xA8,
];

/// Whether `public_key` has a P-256 key's shape: 65 bytes starting `F6`.
/// The shape only, as xrpld's `publicKeyType` reads it: the point is
/// checked when a signature is verified.
#[must_use]
pub fn is_public_key(public_key: &[u8]) -> bool {
    public_key.len() == PUBLIC_KEY_LEN && public_key.first() == Some(&PREFIX)
}

/// Derive a P-256 key pair from a 16-byte seed as xrpld 5f17c29 does: the
/// seed's secp256k1 root key is the P-256 scalar. Returns the 32-byte
/// secret, in a buffer wiped on drop, and the 65-byte public key.
///
/// ```
/// use xrpl_core::crypto::{p256, Seed};
///
/// let seed = Seed::from_base58("sp5fghtJtpUorTwvof1NpDXAzNwf5")?;
/// let (secret, public_key) = p256::derive_keypair(seed.as_bytes())?;
/// assert_eq!(secret.len(), 32);
/// // Computed apart with OpenSSL, as xrpld's SecretKey.cpp builds it.
/// assert_eq!(
///     hex::encode_upper(&public_key),
///     "F674913F01155C6CCE4EF87B7C417E72FB6573D932B06679ED8BD239E5717CB6A5\
///      71FDC842B41DA0BF0E795C95F6FFF7CACE96B7898DD09BA4AA28A8117C9FFDAC",
/// );
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::KeyDerivationFailed`] if none of the 128 candidates is a
/// secp256k1 secret (xrpld fails there too), or if the root key is at or
/// above P-256's order. xrpld would load that number into OpenSSL as it is;
/// the SDK refuses it rather than guess what OpenSSL then signs with. About
/// one seed in 2^32 has such a root key.
pub fn derive_keypair(seed: &[u8; 16]) -> Result<(Zeroizing<Vec<u8>>, Vec<u8>), CoreError> {
    let root = (0u32..128)
        .map(|n| super::secret_sha512_half(&[seed, &n.to_be_bytes()]))
        .find(|candidate| k256::SecretKey::from_slice(candidate.as_slice()).is_ok())
        .ok_or(CoreError::KeyDerivationFailed)?;
    let secret =
        SecretKey::from_slice(root.as_slice()).map_err(|_| CoreError::KeyDerivationFailed)?;
    let public_key = xrpl_public_key(&secret.public_key());
    Ok((Zeroizing::new(secret.to_bytes().to_vec()), public_key))
}

/// The 65-byte public key (`F6 ‖ x ‖ y`) of a 32-byte P-256 secret.
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `private_key` is not 32 bytes;
/// [`CoreError::SigningFailed`] if it is zero or not below the group order.
pub fn public_key(private_key: &[u8]) -> Result<Vec<u8>, CoreError> {
    Ok(xrpl_public_key(&secret_key(private_key)?.public_key()))
}

/// A P-256 public key as the XRP Ledger writes it (`F6 ‖ x ‖ y`), from SEC1
/// (`04 ‖ x ‖ y`, or the 33-byte compressed form), as a WebAuthn
/// registration gives it: the x and y of the COSE key, after `04`. A key
/// already in the ledger's form comes back as it is.
///
/// ```
/// use xrpl_core::crypto::p256;
///
/// let key = hex::decode(
///     "F674913F01155C6CCE4EF87B7C417E72FB6573D932B06679ED8BD239E5717CB6A5\
///      71FDC842B41DA0BF0E795C95F6FFF7CACE96B7898DD09BA4AA28A8117C9FFDAC",
/// )?;
/// let mut sec1 = key.clone();
/// sec1[0] = 0x04;
/// assert_eq!(p256::public_key_from_sec1(&sec1)?, key);
/// assert_eq!(p256::public_key_from_sec1(&key)?, key);
/// assert!(p256::public_key_from_sec1(&[0x04; 65]).is_err());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// [`CoreError::SigningFailed`] if it is not a point on the curve.
pub fn public_key_from_sec1(key: &[u8]) -> Result<Vec<u8>, CoreError> {
    let sec1 = if is_public_key(key) {
        sec1_form(key)
    } else {
        key.to_vec()
    };
    let key = VerifyingKey::from_sec1_bytes(&sec1)
        .map_err(|e| CoreError::SigningFailed(format!("not a P-256 public key: {e}")))?;
    Ok(xrpl_public_key(&::p256::PublicKey::from(&key)))
}

/// Sign `message` with a 32-byte P-256 secret: ECDSA over SHA-256 of it,
/// RFC 6979's nonce (the same key and message give the same signature), S
/// low, DER. xrpld draws its nonce at random; both verify the same way.
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `private_key` is not 32 bytes;
/// [`CoreError::SigningFailed`] if it is zero or not below the group order.
pub fn sign(private_key: &[u8], message: &[u8]) -> Result<Vec<u8>, CoreError> {
    let secret = secret_key(private_key)?;
    let prehash = Sha256::digest(message);
    let mut scalar = secret.to_nonzero_scalar();
    let (signature, _) = sign_prehashed_rfc6979::<NistP256, Sha256>(&scalar, &prehash, &[]);
    scalar.zeroize();
    Ok(signature.normalize_s().to_der().as_bytes().to_vec())
}

/// Verify a P-256 signature as xrpld 5f17c29 does (`verify`,
/// `PublicKey.cpp:594-606`): strict DER (`parseDERSignature`, `:512-524`),
/// S at most half the order, then ECDSA over SHA-256 of `message` with a key
/// that is a point on the curve. A malformed signature, a high S or a key off
/// the curve is `Ok(false)`, as xrpld answers.
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `public_key` is not 65 bytes;
/// [`CoreError::UnknownKeyType`] if it does not start `F6`.
pub fn verify(public_key: &[u8], message: &[u8], signature: &[u8]) -> Result<bool, CoreError> {
    if public_key.len() != PUBLIC_KEY_LEN {
        return Err(CoreError::InvalidKeyLength {
            expected: PUBLIC_KEY_LEN,
            got: public_key.len(),
        });
    }
    if public_key.first() != Some(&PREFIX) {
        return Err(CoreError::UnknownKeyType(
            "a 65-byte key that does not start 0xF6 is not a P-256 key".into(),
        ));
    }
    let Ok(key) = VerifyingKey::from_sec1_bytes(&sec1_form(public_key)) else {
        return Ok(false);
    };
    let Some((r, s)) = parse_der(signature) else {
        return Ok(false);
    };
    if s > HALF_ORDER {
        return Ok(false);
    }
    let Ok(signature) = Signature::from_scalars(FieldBytes::from(r), FieldBytes::from(s)) else {
        return Ok(false);
    };
    Ok(key
        .verify_prehash(&Sha256::digest(message), &signature)
        .is_ok())
}

/// Whether a DER P-256 signature has S at most half the order, the only form
/// xrpld takes.
///
/// # Errors
///
/// [`CoreError::SigningFailed`] if `signature` is not a DER signature.
pub fn is_low_s(signature: &[u8]) -> Result<bool, CoreError> {
    let parsed = from_der(signature)?;
    Ok(parsed.normalize_s() == parsed)
}

/// The low-S form of a DER P-256 signature, in DER: a high S becomes
/// `n - S` (the signature stays valid ECDSA). A WebAuthn authenticator does
/// not do this, so about half its signatures have a high S, which xrpld
/// refuses.
///
/// # Errors
///
/// [`CoreError::SigningFailed`] if `signature` is not a DER signature.
pub fn low_s(signature: &[u8]) -> Result<Vec<u8>, CoreError> {
    Ok(from_der(signature)?
        .normalize_s()
        .to_der()
        .as_bytes()
        .to_vec())
}

fn from_der(signature: &[u8]) -> Result<Signature, CoreError> {
    Signature::from_der(signature)
        .map_err(|e| CoreError::SigningFailed(format!("not a DER P-256 signature: {e}")))
}

fn secret_key(private_key: &[u8]) -> Result<SecretKey, CoreError> {
    if private_key.len() != 32 {
        return Err(CoreError::InvalidKeyLength {
            expected: 32,
            got: private_key.len(),
        });
    }
    SecretKey::from_slice(private_key).map_err(|e| CoreError::SigningFailed(e.to_string()))
}

/// `F6 ‖ x ‖ y` of a public key.
fn xrpl_public_key(key: &::p256::PublicKey) -> Vec<u8> {
    let mut out = key.to_sec1_point(false).as_bytes().to_vec();
    if let Some(first) = out.first_mut() {
        *first = PREFIX;
    }
    out
}

/// `04 ‖ x ‖ y` of a key in the ledger's form.
fn sec1_form(public_key: &[u8]) -> Vec<u8> {
    let mut out = public_key.to_vec();
    if let Some(first) = out.first_mut() {
        *first = 0x04;
    }
    out
}

/// `sigPart` (`PublicKey.cpp:120-144`): `02 len value`, the value 1 to 33
/// bytes, not negative, and with no leading zero it does not need.
fn sig_part<'a>(buf: &mut &'a [u8]) -> Option<&'a [u8]> {
    let (&tag, rest) = buf.split_first()?;
    let (&len, rest) = rest.split_first()?;
    let len = usize::from(len);
    if tag != 0x02 || !(1..=33).contains(&len) {
        return None;
    }
    let number = rest.get(..len)?;
    let first = *number.first()?;
    if first & 0x80 != 0 || (first == 0 && number.get(1).is_none_or(|b| b & 0x80 == 0)) {
        return None;
    }
    *buf = rest.get(len..)?;
    Some(number)
}

/// `copyInteger` (`PublicKey.cpp:498-509`): right-aligned in 32 bytes, a
/// leading zero dropped; anything wider fails.
fn copy_integer(integer: &[u8]) -> Option<[u8; 32]> {
    let integer = match integer.split_first() {
        Some((0, rest)) => rest,
        _ => integer,
    };
    let mut out = [0u8; 32];
    let start = out.len().checked_sub(integer.len())?;
    out.get_mut(start..)?.copy_from_slice(integer);
    Some(out)
}

/// `parseDERSignature` (`PublicKey.cpp:512-524`): `30 len (02 r) (02 s)`, 8
/// to 72 bytes, the length byte the rest, nothing after `s`.
fn parse_der(der: &[u8]) -> Option<([u8; 32], [u8; 32])> {
    if !(8..=72).contains(&der.len()) {
        return None;
    }
    let (&tag, rest) = der.split_first()?;
    let (&len, mut rest) = rest.split_first()?;
    if tag != 0x30 || usize::from(len) != rest.len() {
        return None;
    }
    let r = sig_part(&mut rest)?;
    let s = sig_part(&mut rest)?;
    if !rest.is_empty() {
        return None;
    }
    Some((copy_integer(r)?, copy_integer(s)?))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    /// The group order n, big-endian.
    const ORDER: [u8; 32] = [
        0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
        0xFF, 0xBC, 0xE6, 0xFA, 0xAD, 0xA7, 0x17, 0x9E, 0x84, 0xF3, 0xB9, 0xCA, 0xC2, 0xFC, 0x63,
        0x25, 0x51,
    ];

    fn keys() -> (Zeroizing<Vec<u8>>, Vec<u8>) {
        derive_keypair(&[7u8; 16]).unwrap()
    }

    #[test]
    fn the_genesis_seed_derives_the_key_openssl_derives() {
        // snoPBrXtMeMyMHUVTgbuqAfg1SUTb, computed apart with python3 cryptography.
        let seed: [u8; 16] = hex::decode("DEDCE9CE67B451D852FD4E846FCDE31C")
            .unwrap()
            .try_into()
            .unwrap();
        let (_, public_key) = derive_keypair(&seed).unwrap();
        assert_eq!(
            hex::encode_upper(public_key),
            "F6DE984FAFCAD62B31B8CB37DC801E6064B9BF9849038A577840A85D9C6A26A60AFA2C43C750ED5EC9\
             16AB9507F26D00BEE2787684561E7E70161E0166D3DC8769"
        );
    }

    #[test]
    fn a_high_s_signature_is_refused_and_made_low() {
        let (secret, public_key) = keys();
        let low = sign(&secret, b"message").unwrap();
        assert!(is_low_s(&low).unwrap());
        let (r, s) = parse_der(&low).unwrap();
        // n - s, by hand.
        let mut high = [0u8; 32];
        let mut borrow = 0i16;
        for i in (0..32).rev() {
            let d = i16::from(ORDER[i]) - i16::from(s[i]) - borrow;
            borrow = i16::from(d < 0);
            high[i] = u8::try_from(d.rem_euclid(256)).unwrap();
        }
        let high_der = Signature::from_scalars(FieldBytes::from(r), FieldBytes::from(high))
            .unwrap()
            .to_der()
            .as_bytes()
            .to_vec();
        assert!(!is_low_s(&high_der).unwrap());
        assert!(!verify(&public_key, b"message", &high_der).unwrap());
        assert_eq!(low_s(&high_der).unwrap(), low);
        assert_eq!(low_s(&low).unwrap(), low);
        assert!(verify(&public_key, b"message", &low).unwrap());
    }

    #[test]
    fn der_is_read_as_xrpld_reads_it() {
        let (secret, public_key) = keys();
        let good = sign(&secret, b"m").unwrap();
        assert!(verify(&public_key, b"m", &good).unwrap());
        // A byte after s; a padded r; the outer length wrong; the inner tag wrong.
        let mut trailing = good.clone();
        trailing.push(0);
        trailing[1] += 1;
        assert!(!verify(&public_key, b"m", &trailing).unwrap());
        let (r, s) = parse_der(&good).unwrap();
        let int = |v: &[u8]| {
            let v: Vec<u8> = if v[0] & 0x80 != 0 {
                [&[0u8][..], v].concat()
            } else {
                v.to_vec()
            };
            [&[0x02, u8::try_from(v.len()).unwrap()][..], &v].concat()
        };
        let padded_r = [&[0x02, 34, 0, 0][..], &r].concat();
        let body = [padded_r, int(&s)].concat();
        let padded = [&[0x30, u8::try_from(body.len()).unwrap()][..], &body].concat();
        assert!(!verify(&public_key, b"m", &padded).unwrap());
        let mut length = good.clone();
        length[1] -= 1;
        assert!(!verify(&public_key, b"m", &length).unwrap());
        let mut tag = good.clone();
        tag[2] = 0x03;
        assert!(!verify(&public_key, b"m", &tag).unwrap());
        assert!(!verify(&public_key, b"m", b"").unwrap());
        // A key off the curve verifies nothing; a key of another shape is an error.
        let mut off = public_key.clone();
        off[64] ^= 1;
        assert!(!verify(&off, b"m", &good).unwrap());
        assert!(verify(&public_key[..33], b"m", &good).is_err());
        let mut other = public_key.clone();
        other[0] = 0x04;
        assert!(verify(&other, b"m", &good).is_err());
    }

    #[test]
    fn signing_is_deterministic_and_bound_to_the_message() {
        let (secret, key) = keys();
        assert_eq!(sign(&secret, b"a").unwrap(), sign(&secret, b"a").unwrap());
        assert!(!verify(&key, b"b", &sign(&secret, b"a").unwrap()).unwrap());
        assert_eq!(public_key(&secret).unwrap(), key);
        assert!(public_key(&[0u8; 32]).is_err());
        assert!(public_key(&ORDER).is_err());
        assert!(sign(&[1u8; 31], b"a").is_err());
    }
}
