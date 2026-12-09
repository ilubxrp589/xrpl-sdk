use crate::CoreError;
use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use zeroize::{Zeroize, Zeroizing};

#[cfg(not(feature = "std"))]
use alloc::{string::ToString, vec::Vec};

/// Derive an Ed25519 key pair from a 16-byte seed, as `rippled` does: the
/// secret key is SHA-512Half(seed); the public key is 0xED + the 32-byte
/// point (33 bytes, as on the ledger). The secret key comes back in a buffer
/// wiped on drop.
///
/// ```
/// use xrpl_core::crypto::{ed25519, Seed};
///
/// let seed = Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
/// let (secret, public_key) = ed25519::derive_keypair(seed.as_bytes())?;
/// assert_eq!(secret.len(), 32);
/// assert_eq!(
///     hex::encode_upper(&public_key),
///     "ED01FA53FA5A7E77798F882ECE20B1ABC00BB358A9E55A202D0D0676BD0CE37A63",
/// );
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// None: every seed gives a key pair. The `Result` matches
/// [`secp256k1::derive_keypair`](super::secp256k1::derive_keypair), which
/// can fail.
pub fn derive_keypair(seed: &[u8; 16]) -> Result<(Zeroizing<Vec<u8>>, Vec<u8>), CoreError> {
    let secret = super::secret_sha512_half(&[seed]);
    // SigningKey wipes itself on drop.
    let signing_key = SigningKey::from_bytes(&secret);
    let mut public_key = Vec::with_capacity(33);
    public_key.push(0xED);
    public_key.extend_from_slice(signing_key.verifying_key().as_bytes());
    Ok((Zeroizing::new(secret.to_vec()), public_key))
}

/// The 33-byte public key (0xED + point) of a 32-byte Ed25519 secret key.
///
/// ```
/// use xrpl_core::crypto::{ed25519, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
/// assert_eq!(ed25519::public_key(keys.private_key())?, keys.public_key());
/// assert!(ed25519::public_key(&[7; 31]).is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `private_key` is not 32 bytes.
pub fn public_key(private_key: &[u8]) -> Result<Vec<u8>, CoreError> {
    let mut key_bytes = secret_key_bytes(private_key)?;
    let signing_key = SigningKey::from_bytes(&key_bytes);
    key_bytes.zeroize();
    let mut public_key = Vec::with_capacity(33);
    public_key.push(0xED);
    public_key.extend_from_slice(signing_key.verifying_key().as_bytes());
    Ok(public_key)
}

fn secret_key_bytes(private_key: &[u8]) -> Result<[u8; 32], CoreError> {
    private_key
        .try_into()
        .map_err(|_| CoreError::InvalidKeyLength {
            expected: 32,
            got: private_key.len(),
        })
}

/// Sign `message` (the message itself: Ed25519 hashes internally, and
/// `rippled` verifies Ed25519 over the unhashed signing data) with a 32-byte
/// secret key. Returns the 64-byte signature.
///
/// ```
/// use xrpl_core::crypto::{ed25519, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
/// let signature = ed25519::sign(keys.private_key(), b"message")?;
/// assert_eq!(signature.len(), 64);
/// assert!(ed25519::verify(keys.public_key(), b"message", &signature)?);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `private_key` is not 32 bytes.
pub fn sign(private_key: &[u8], message: &[u8]) -> Result<Vec<u8>, CoreError> {
    let mut key_bytes = secret_key_bytes(private_key)?;
    let signing_key = SigningKey::from_bytes(&key_bytes);
    key_bytes.zeroize();
    Ok(signing_key.sign(message).to_bytes().to_vec())
}

/// The two `y` coordinates of the four points of order 8, little-endian (as
/// a key encodes them).
const ORDER_8_Y: [[u8; 32]; 2] = [
    [
        0x26, 0xE8, 0x95, 0x8F, 0xC2, 0xB2, 0x27, 0xB0, 0x45, 0xC3, 0xF4, 0x89, 0xF2, 0xEF, 0x98,
        0xF0, 0xD5, 0xDF, 0xAC, 0x05, 0xD3, 0xC6, 0x33, 0x39, 0xB1, 0x38, 0x02, 0x88, 0x6D, 0x53,
        0xFC, 0x05,
    ],
    [
        0xC7, 0x17, 0x6A, 0x70, 0x3D, 0x4D, 0xD8, 0x4F, 0xBA, 0x3C, 0x0B, 0x76, 0x0D, 0x10, 0x67,
        0x0F, 0x2A, 0x20, 0x53, 0xFA, 0x2C, 0x39, 0xCC, 0xC6, 0x4E, 0xC7, 0xFD, 0x77, 0x92, 0xAC,
        0x03, 0x7A,
    ],
];

/// Whether `public_key` is a weak Ed25519 key, as `rippled` 3.5.0's
/// `isWeakEd25519Key` decides: one of the ten encodings of a small-order
/// point with a reduced `y` (`kEd25519SmallOrderPoints`), or any encoding
/// whose `y` is not reduced (`y ≥ 2^255 − 19`). Once the `fixCleanup3_5_0`
/// amendment is enabled, `rippled` refuses a transaction signed, or
/// multi-signed, with such a key (`temBAD_SIGNATURE`). `public_key` is 33
/// bytes (0xED + point) or the raw 32-byte point; anything else, a
/// secp256k1 key included, is not a weak Ed25519 key. Keys derived from a
/// seed are never weak.
///
/// ```
/// use xrpl_core::crypto::{ed25519, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
/// assert!(!ed25519::is_weak_public_key(keys.public_key()));
/// // The identity point (y = 1), and a y that is not reduced (2^255 − 1).
/// let mut identity = [0u8; 33];
/// identity[0] = 0xED;
/// identity[1] = 1;
/// assert!(ed25519::is_weak_public_key(&identity));
/// let mut unreduced = [0xFFu8; 33];
/// unreduced[0] = 0xED;
/// unreduced[32] = 0x7F;
/// assert!(ed25519::is_weak_public_key(&unreduced));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[must_use]
pub fn is_weak_public_key(public_key: &[u8]) -> bool {
    // By length first: a raw 32-byte point may itself start with 0xED.
    let raw = match public_key.len() {
        33 if public_key.first() == Some(&0xED) => public_key.get(1..),
        32 => Some(public_key),
        _ => None,
    };
    let Some(point) = raw.and_then(|r| <&[u8; 32]>::try_from(r).ok()) else {
        return false;
    };
    // y without the sign bit of x.
    let mut y = *point;
    if let Some(last) = y.last_mut() {
        *last &= 0x7F;
    }
    // y ≥ p = 2^255 − 19: little-endian ED FF … FF 7F, or above.
    let (low, rest) = y.split_at(1);
    let (middle, top) = rest.split_at(30);
    if top == [0x7F] && middle.iter().all(|b| *b == 0xFF) && low.first().is_some_and(|b| *b >= 0xED)
    {
        return true;
    }
    // The small-order points with a reduced y: y = 1 (the identity),
    // y = p − 1 (order 2), y = 0 (order 4), and the order-8 ones; with
    // either sign bit (for x = 0 the set bit is a second spelling).
    let mut minus_one = [0xFF; 32];
    minus_one[0] = 0xEC;
    minus_one[31] = 0x7F;
    let mut one = [0; 32];
    one[0] = 1;
    [one, minus_one, [0; 32], ORDER_8_Y[0], ORDER_8_Y[1]].contains(&y)
}

/// Verify an Ed25519 signature over `message`. `public_key` is 33 bytes
/// (0xED + point, as on the ledger) or the raw 32-byte point. A malformed
/// key is an error; a signature that is not 64 bytes, or does not match,
/// or a weak key ([`is_weak_public_key`]) is `Ok(false)`.
///
/// Verification is strict (`verify_strict`: no small-order keys or `R`),
/// which can refuse a signature `rippled` would take, never the other way
/// round. Weak keys are refused as `rippled` 3.5.0 refuses them once
/// `fixCleanup3_5_0` is enabled.
///
/// ```
/// use xrpl_core::crypto::{ed25519, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
/// let signature = keys.sign_message(b"message")?;
/// assert!(ed25519::verify(keys.public_key(), b"message", &signature)?);
/// // The raw 32-byte point works too.
/// assert!(ed25519::verify(&keys.public_key()[1..], b"message", &signature)?);
/// assert!(!ed25519::verify(keys.public_key(), b"another message", &signature)?);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `public_key` is neither 0xED + 32
/// bytes nor 32 bytes; [`CoreError::SigningFailed`] if its 32 bytes are not
/// a point on the curve.
pub fn verify(public_key: &[u8], message: &[u8], signature: &[u8]) -> Result<bool, CoreError> {
    let raw_key = match public_key {
        [0xED, rest @ ..] if rest.len() == 32 => rest,
        _ if public_key.len() == 32 => public_key,
        _ => {
            return Err(CoreError::InvalidKeyLength {
                expected: 33,
                got: public_key.len(),
            })
        }
    };
    let key_bytes: [u8; 32] = raw_key
        .try_into()
        .map_err(|_| CoreError::InvalidKeyLength {
            expected: 33,
            got: public_key.len(),
        })?;
    if is_weak_public_key(&key_bytes) {
        return Ok(false);
    }
    let verifying_key = VerifyingKey::from_bytes(&key_bytes)
        .map_err(|e| CoreError::SigningFailed(e.to_string()))?;
    let Ok(sig_bytes) = <[u8; 64]>::try_from(signature) else {
        return Ok(false);
    };
    let sig = ed25519_dalek::Signature::from_bytes(&sig_bytes);
    Ok(verifying_key.verify_strict(message, &sig).is_ok())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    // rippled 3.5.0 include/xrpl/protocol/PublicKey.h kEd25519SmallOrderPoints.
    const RIPPLED_WEAK: [&str; 10] = [
        "ED0100000000000000000000000000000000000000000000000000000000000000",
        "ED0100000000000000000000000000000000000000000000000000000000000080",
        "EDECFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF7F",
        "EDECFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF",
        "ED0000000000000000000000000000000000000000000000000000000000000000",
        "ED0000000000000000000000000000000000000000000000000000000000000080",
        "ED26E8958FC2B227B045C3F489F2EF98F0D5DFAC05D3C63339B13802886D53FC05",
        "EDC7176A703D4DD84FBA3C0B760D10670F2A2053FA2C39CCC64EC7FD7792AC037A",
        "ED26E8958FC2B227B045C3F489F2EF98F0D5DFAC05D3C63339B13802886D53FC85",
        "EDC7176A703D4DD84FBA3C0B760D10670F2A2053FA2C39CCC64EC7FD7792AC03FA",
    ];

    #[test]
    fn weak_keys_are_rippleds() {
        for key in RIPPLED_WEAK {
            let key = hex::decode(key).unwrap();
            assert!(is_weak_public_key(&key), "{}", hex::encode(&key));
            assert!(is_weak_public_key(&key[1..]), "raw {}", hex::encode(&key));
            assert!(!verify(&key, b"m", &[0u8; 64]).unwrap_or(false));
        }
        // y from p (ED FF..FF 7F) up to 2^255 - 1, with either sign bit: all weak.
        for low in 0xEDu8..=0xFF {
            for sign in [0x7F, 0xFF] {
                let mut key = [0xFFu8; 33];
                key[0] = 0xED;
                key[1] = low;
                key[32] = sign;
                assert!(is_weak_public_key(&key), "{}", hex::encode(key));
            }
        }
        // A raw 32-byte y = p starts with 0xED itself.
        let mut raw_p = [0xFFu8; 32];
        raw_p[0] = 0xED;
        raw_p[31] = 0x7F;
        assert!(is_weak_public_key(&raw_p));
        let mut prefixed = [0xED; 33];
        prefixed[1..].copy_from_slice(&raw_p);
        assert!(is_weak_public_key(&prefixed));
        // p - 1 is y = -1 (order 2, listed); p - 2 is an ordinary y.
        let mut below = [0xFFu8; 33];
        below[0] = 0xED;
        below[1] = 0xEB;
        below[32] = 0x7F;
        assert!(!is_weak_public_key(&below));
        // Derived keys, wrong lengths and secp256k1 keys are not weak.
        let (_, public_key) = derive_keypair(&[7u8; 16]).unwrap();
        assert!(!is_weak_public_key(&public_key));
        assert!(!is_weak_public_key(&[0xED; 34]));
        assert!(!is_weak_public_key(&[]));
        let mut secp = hex::decode(RIPPLED_WEAK[0]).unwrap();
        secp[0] = 0x02;
        assert!(!is_weak_public_key(&secp));
    }

    #[test]
    fn ed25519_derive_and_sign_verify() {
        let seed = [0u8; 16];
        let (private_key, public_key) = derive_keypair(&seed).unwrap();

        assert_eq!(public_key.len(), 33);
        assert_eq!(public_key[0], 0xED);
        assert_eq!(private_key.len(), 32);

        let message = b"test message";
        let sig = sign(&private_key, message).unwrap();
        assert_eq!(sig.len(), 64);

        let valid = verify(&public_key, message, &sig).unwrap();
        assert!(valid);

        // Tamper with message
        let invalid = verify(&public_key, b"wrong message", &sig).unwrap();
        assert!(!invalid);
    }

    #[cfg(feature = "std")]
    #[test]
    fn ed25519_derive_sign_verify_roundtrip() {
        // Generate a random Ed25519 seed and verify full round-trip
        let seed = crate::crypto::signing::Seed::generate();
        let (privkey, pubkey) = derive_keypair(seed.as_bytes()).unwrap();

        assert_eq!(
            pubkey.len(),
            33,
            "Ed25519 public key must be 33 bytes (0xED prefix + 32 bytes)"
        );
        assert_eq!(pubkey[0], 0xED, "Ed25519 public key must start with 0xED");

        // Sign and verify
        let message = b"ed25519 roundtrip test";
        let sig = sign(&privkey, message).unwrap();
        assert!(verify(&pubkey, message, &sig).unwrap());

        // Derive address and verify format
        let account_id = crate::crypto::signing::public_key_to_account_id(&pubkey);
        let address = crate::address::encode_account_id(&account_id);
        assert!(address.starts_with('r'), "address must start with 'r'");
        assert!(
            address.len() >= 25 && address.len() <= 35,
            "address length must be valid"
        );

        // Deterministic: same seed bytes produce same keypair
        let (privkey2, pubkey2) = derive_keypair(seed.as_bytes()).unwrap();
        assert_eq!(privkey, privkey2);
        assert_eq!(pubkey, pubkey2);
    }
}
