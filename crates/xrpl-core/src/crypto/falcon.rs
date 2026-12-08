//! Falcon-512 keys, the post-quantum keys XRPLF's `xrplf/falcon` branch of
//! `xrpld` (@`f8b9b53bea`) and the XRP Ledger's AlphaNet (build
//! `3d9b1abff8`) call `falcon` ([`KeyType::Falcon`](crate::address::KeyType::Falcon)).
//! Needs the `falcon` feature, which builds C code (the crate
//! `halcyon-xrpl-falcon`, PQClean's falcon-padded-512 from liboqs 0.16.0, the
//! very code `xrpld` compiles) and turns on `pq`.
//!
//! This is round-3 Falcon-512 with padded signatures, not FN-DSA (draft FIPS
//! 206): the message is hashed as SHAKE256(nonce ‖ message), with no context
//! string and no pre-hash.
//!
//! | | Bytes | Layout | On the ledger |
//! |---|---|---|---|
//! | Public key | [`PUBLIC_KEY_LEN`] (897) | `0x09` ‖ h (512 × 14 bits) | raw, no prefix: `SigningPubKey` VL `C3 C0` |
//! | Secret key | [`SECRET_KEY_LEN`] (1281) | `0x59` ‖ f ‖ g (6 bits a coefficient) ‖ F (8 bits) | never |
//! | Signature | [`SIGNATURE_LEN`] (exactly 666) | `0x39` ‖ nonce (40) ‖ compressed s2 ‖ zero padding | `TxnSignature` VL `C2 D9` |
//!
//! A public key is recognised by its length **and** its first byte: 897
//! bytes starting `0x09` (`keyAlgorithmOf`, `KeyAlgorithm.cpp:31-42` of
//! `xrplf/falcon`; `publicKeyType`, `PublicKey.cpp:268-298` of AlphaNet's
//! build). 897 bytes starting with anything else is no key
//! (`Falcon.cpp:240-246`).
//!
//! The account ID is RIPEMD-160 of SHA-256 of all 897 bytes, as for any
//! other key (`calcAccountID`), so the address is an ordinary `r…` address.
//! A Falcon key always travels in full: there is no key form, account
//! reference or validator reference (`F0`/`F1`/`F2`) for it, in either
//! branch.
//!
//! ## Keys from a seed
//!
//! An ordinary `s…` family seed (16 bytes; the seed does not say the key
//! type, so it is given: [`Seed::from_base58_with_type`](super::Seed::from_base58_with_type)).
//! `xrpld` derives the key in two SHAKE256 stages (`generateSecretKey`,
//! `SecretKey.cpp:349-396`; `falcon_keys.c:50-90`): `seed48` = the first 48
//! bytes of SHAKE256(`"XRPL Falcon-512 key"` ‖ the 16 seed bytes), then
//! PQClean's key generation on the stream SHAKE256(`seed48`). There is no
//! account index: the same key serves an account and a node. Keys derived
//! before XRPLF's commit `f8b9b53` (6 December 2026), which had no 48-byte
//! stage, are other keys.
//!
//! ```
//! use xrpl_core::crypto::{falcon, sha512_half, KeyType, Keypair, Seed};
//!
//! // The seed of rippled's and xrpl.js's Falcon vectors: bytes 00..0F.
//! let seed = Seed::from_base58_with_type("sp6JdwovBCsiwnMhXuvZGZtPUoGVj", KeyType::Falcon)?;
//! let keys = Keypair::from_seed(&seed)?;
//! assert_eq!(keys.public_key().len(), falcon::PUBLIC_KEY_LEN);
//! assert_eq!(keys.private_key().len(), falcon::SECRET_KEY_LEN);
//! // rippled's kSeededPublicKeyHash (Falcon.cpp:166-190) and xrpl.js's address.
//! assert_eq!(
//!     hex::encode_upper(sha512_half(keys.public_key())),
//!     "0415C929CDCA57C24F0B33C35A9B21D51EB7F524C196ED2457DA2475C823A0DE",
//! );
//! assert_eq!(keys.classic_address(), "rEhdoydvjTGJ5L3UQE2vn9Du2nQDNt1gtK");
//! # Ok::<(), xrpl_core::CoreError>(())
//! ```
//!
//! ## Signatures
//!
//! What a key signs depends on what is signed (`FalconAlgorithm.cpp:63-74`):
//!
//! | Signed | The Falcon message | Here |
//! |---|---|---|
//! | Transactions (`STX\0`, or `CPT\0` / `SPN\0` for a counterparty or sponsor), multi-signatures (`SMT\0`, `CPM\0`, `SPM\0`), `Batch` signatures (`BCH\0`), manifests (`MAN\0`), validator lists (the blob), payment channel claims (`CLM\0`) | the raw signing data, **not** a hash of it (as Ed25519 and ML-DSA-44; secp256k1 signs SHA-512Half of it) | [`sign`], [`verify`], and every signing function of the crate through [`Keypair`](super::Keypair) |
//! | Validations (`VAL\0`), proposals (`PRP\0`), the peer handshake | the 32-byte SHA-512Half digest itself | [`sign_digest`], [`verify_digest`] |
//!
//! Signing is **randomized**, as in `xrpld`: each signature draws a fresh
//! 40-byte nonce and then a fresh 48-byte sampler seed from the operating
//! system's random source. Two signatures over the same message differ, and
//! so do the IDs of two signings of one transaction; each verifies. A signed
//! transaction's ID is known only once it is signed.
//!
//! Verification takes a signature only if it is **exactly 666 bytes**, as
//! `xrpld` does on every verify (`FalconAlgorithm.cpp:51-61`): the
//! unpadded compressed form, which PQClean alone would take, is refused, so
//! a signature has one encoding and a transaction's ID cannot be changed by
//! re-encoding it. Within the 666 bytes the padding must be zero and the
//! compressed `s2` canonical (no "-0", nothing above 2047, no stray bits).
//! It never panics, whatever the bytes.
//!
//! ```
//! use xrpl_core::crypto::{falcon, sha512_half, KeyType, Keypair, Seed};
//!
//! let keys = Keypair::from_seed(&Seed::from_bytes([9; 16], KeyType::Falcon))?;
//! // A transaction or a claim: the raw signing data.
//! let data = b"STX\0...the fields...";
//! let signature = falcon::sign(keys.private_key(), data)?;
//! assert_eq!((signature.len(), signature[0]), (falcon::SIGNATURE_LEN, 0x39));
//! assert!(falcon::verify(keys.public_key(), data, &signature)?);
//! // Randomized: signing again gives another signature, which verifies too.
//! let again = falcon::sign(keys.private_key(), data)?;
//! assert_ne!(again, signature);
//! assert!(falcon::verify(keys.public_key(), data, &again)?);
//!
//! // A validation or a proposal: the 32-byte digest is the message.
//! let digest = sha512_half(b"VAL\0...the fields...");
//! let signature = falcon::sign_digest(keys.private_key(), &digest)?;
//! assert!(falcon::verify_digest(keys.public_key(), &digest, &signature)?);
//! # Ok::<(), xrpl_core::CoreError>(())
//! ```
//!
//! ## Where the ledger takes these keys
//!
//! Only where the `QuantumFalcon` amendment is enabled ([`QUANTUM_FALCON`];
//! `xrpld` checks the rules of the open or validated ledger at each site,
//! and the SDK does not see a ledger's rules). Falcon may play every key
//! role in `xrpld`: account key, validator master and signing key, list
//! publisher key and node identity (`key_algorithms.macro:54-64`). It adds
//! no transaction type, field, ledger entry or result code, and no fee:
//! only longer `SigningPubKey` and `TxnSignature` values.

use crate::CoreError;
use zeroize::Zeroizing;

/// The length of a Falcon-512 public key: 897 bytes, `0x09` and h. On the
/// ledger the key is written as it is, with no prefix byte; a
/// `SigningPubKey` of this length has the VL prefix `C3 C0`.
///
/// ```
/// assert_eq!(xrpl_core::crypto::falcon::PUBLIC_KEY_LEN, 897);
/// ```
pub const PUBLIC_KEY_LEN: usize = xrpl_falcon::PUBLIC_KEY_LEN;

/// The length of a Falcon-512 secret key: 1281 bytes, `0x59`, f, g and F.
///
/// ```
/// assert_eq!(xrpl_core::crypto::falcon::SECRET_KEY_LEN, 1281);
/// ```
pub const SECRET_KEY_LEN: usize = xrpl_falcon::SECRET_KEY_LEN;

/// The length of a padded Falcon-512 signature: exactly 666 bytes. A
/// `TxnSignature` of this length is written with the VL prefix `C2 D9`.
/// [`verify`] refuses a signature of any other length.
///
/// ```
/// assert_eq!(xrpl_core::crypto::falcon::SIGNATURE_LEN, 666);
/// ```
pub const SIGNATURE_LEN: usize = xrpl_falcon::SIGNATURE_LEN;

/// The name of the amendment under which the XRP Ledger takes Falcon keys
/// (`XRPL_FEATURE(QuantumFalcon, Supported::Yes, VoteBehavior::DefaultNo)`,
/// `features.macro:18` of `xrplf/falcon`; `:171` of AlphaNet's build). It
/// is independent of `Quantum` (ML-DSA-44) and `QuantumUOV`; AlphaNet has
/// it enabled. Its ID ([`amendment_id`](crate::hashes::amendment_id)) is
/// what a ledger's `Amendments` entry lists.
///
/// ```
/// use xrpl_core::crypto::falcon::QUANTUM_FALCON;
/// use xrpl_core::hashes::amendment_id;
///
/// assert_eq!(amendment_id(QUANTUM_FALCON).to_string(),
///     "8D0892BD662880DCB4ADA5A4B5D42C8CB6773E9C2A88FBBE63CBAC55B8CDA72D");
/// ```
pub const QUANTUM_FALCON: &str = "QuantumFalcon";

/// Whether `bytes` is a Falcon-512 public key as `xrpld` recognises one:
/// exactly 897 bytes, the first `0x09` (`keyAlgorithmOf`,
/// `KeyAlgorithm.cpp:31-42` of `xrplf/falcon`). The coefficients are not
/// checked here; [`verify`] refuses a key whose coefficients are out of
/// range.
///
/// ```
/// use xrpl_core::crypto::falcon::is_public_key;
///
/// let mut key = [0u8; 897];
/// key[0] = 0x09;
/// assert!(is_public_key(&key));
/// key[0] = 0x0A;
/// assert!(!is_public_key(&key));
/// assert!(!is_public_key(&[0x09; 896]));
/// ```
#[must_use]
pub fn is_public_key(bytes: &[u8]) -> bool {
    bytes.len() == PUBLIC_KEY_LEN && bytes.first() == Some(&xrpl_falcon::PUBLIC_KEY_HEADER)
}

/// Derive a Falcon-512 key pair from a 16-byte XRPL seed, as `xrpld`
/// does (`generateSecretKey` and `generateKeyPair`, `SecretKey.cpp:349-449`
/// of `xrplf/falcon`): `seed48` = SHAKE256(`"XRPL Falcon-512 key"` ‖ seed)
/// to 48 bytes, then PQClean's key generation on the stream
/// SHAKE256(`seed48`). Returns the 1281-byte secret key, in a buffer wiped
/// on drop, and the 897-byte public key.
///
/// ```
/// use xrpl_core::crypto::{falcon, sha512_half};
///
/// let seed: [u8; 16] = core::array::from_fn(|i| i as u8);
/// let (secret, public_key) = falcon::derive_keypair(&seed)?;
/// // rippled's seeded known answer (Falcon.cpp:166-190).
/// assert_eq!(
///     hex::encode_upper(sha512_half(&public_key)),
///     "0415C929CDCA57C24F0B33C35A9B21D51EB7F524C196ED2457DA2475C823A0DE",
/// );
/// assert_eq!((secret[0], public_key[0]), (0x59, 0x09));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::KeyDerivationFailed`] only if PQClean's key generation gave
/// a key that does not encode, which it never does.
pub fn derive_keypair(seed: &[u8; 16]) -> Result<(Zeroizing<Vec<u8>>, Vec<u8>), CoreError> {
    let (secret, public) =
        xrpl_falcon::keypair_from_xrpl_seed(seed).map_err(|_| CoreError::KeyDerivationFailed)?;
    Ok((Zeroizing::new(secret.to_vec()), public.to_vec()))
}

/// The 897-byte public key of a 1281-byte secret key, as `xrpld`'s
/// `derivePublicKey(KeyType::Falcon, sk)` computes it
/// (`xrpl_falcon_public_from_secret`, `falcon_keys.c:92-152` of
/// `xrplf/falcon`): the key must decode completely (header `0x59`, f, g and
/// F with no coefficient out of range), the G that `f·G − g·F = q` gives
/// mod q must fit (every coefficient in −127..=127), and f must be
/// invertible mod q. A damaged F almost always gives a G that does not fit;
/// as in `xrpld`, the equation is not checked over the integers.
///
/// ```
/// use xrpl_core::crypto::{falcon, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([7; 16], KeyType::Falcon))?;
/// assert_eq!(falcon::public_key(keys.private_key())?, keys.public_key());
/// let mut damaged = keys.private_key().to_vec();
/// damaged[0] = 0x58; // the header
/// assert!(falcon::public_key(&damaged).is_err());
/// assert!(falcon::public_key(&[0; 32]).is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `private_key` is not 1281 bytes;
/// [`CoreError::SigningFailed`] if it is not a Falcon-512 secret key. The
/// message never holds a byte of the key.
pub fn public_key(private_key: &[u8]) -> Result<Vec<u8>, CoreError> {
    xrpl_falcon::public_key(private_key)
        .map(|key| key.to_vec())
        .map_err(error)
}

/// Sign `message` with a 1281-byte Falcon-512 secret key, as `xrpld`'s
/// `sign` does for a falcon key (`signFalcon`, `FalconAlgorithm.cpp:34-49`
/// of `xrplf/falcon`): PQClean's `crypto_sign_signature`, randomized with a
/// 40-byte nonce and a 48-byte sampler seed fresh from the operating
/// system's random source. Returns the padded 666-byte signature.
///
/// For XRPL signing data (a transaction, a multi-signature, a `Batch`
/// signature, a manifest, a payment channel claim) the message is the
/// signing data itself, hash prefix and fields, not a hash of it.
/// [`Keypair::sign_message`](super::Keypair::sign_message) and every signing
/// function of the crate sign this way with a falcon key. For a validation,
/// a proposal or the handshake, use [`sign_digest`].
///
/// ```
/// use xrpl_core::codec::encode_for_signing;
/// use xrpl_core::crypto::{falcon, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([5; 16], KeyType::Falcon))?;
/// let tx = serde_json::json!({"TransactionType": "AccountSet",
///     "Account": keys.classic_address(), "Fee": "12", "Sequence": 1,
///     "SigningPubKey": hex::encode_upper(keys.public_key())});
/// let data = encode_for_signing(&tx)?;
/// assert!(data.starts_with(b"STX\0"));
/// let signature = falcon::sign(keys.private_key(), &data)?;
/// assert!(falcon::verify(keys.public_key(), &data, &signature)?);
/// // The same as the key pair signs it (randomized, so not the same bytes).
/// assert!(falcon::verify(keys.public_key(), &data, &keys.sign_signing_data(&data)?)?);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `private_key` is not 1281 bytes;
/// [`CoreError::SigningFailed`] if it is not a Falcon-512 secret key (it is
/// refused before anything is drawn).
///
/// # Panics
///
/// If the operating system has no random source, as for every key the
/// crate generates: there is no safe signature without one.
pub fn sign(private_key: &[u8], message: &[u8]) -> Result<Vec<u8>, CoreError> {
    let mut nonce = Zeroizing::new([0u8; xrpl_falcon::NONCE_LEN]);
    let mut sampler_seed = Zeroizing::new([0u8; xrpl_falcon::SAMPLER_SEED_LEN]);
    super::signing::fill_random(nonce.as_mut_slice());
    super::signing::fill_random(sampler_seed.as_mut_slice());
    sign_with_randomness(private_key, message, &nonce, &sampler_seed)
}

/// Sign a 32-byte digest with a 1281-byte Falcon-512 secret key, as
/// `xrpld`'s `signDigest` does for a falcon key
/// (`FalconAlgorithm.cpp:63-74`): the 32 bytes are the Falcon message
/// (Falcon then hashes nonce ‖ digest). This is how a validation, a
/// consensus proposal and the peer handshake's shared value are signed,
/// where a transaction signs its raw signing data ([`sign`]).
///
/// ```
/// use xrpl_core::crypto::{falcon, sha512_half, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([6; 16], KeyType::Falcon))?;
/// let fields = b"PRP\0...the proposal's fields...";
/// let digest = sha512_half(fields);
/// let signature = falcon::sign_digest(keys.private_key(), &digest)?;
/// assert!(falcon::verify_digest(keys.public_key(), &digest, &signature)?);
/// // A digest signature is not a signature over the fields themselves.
/// assert!(!falcon::verify(keys.public_key(), fields, &signature)?);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// As [`sign`].
///
/// # Panics
///
/// As [`sign`].
pub fn sign_digest(private_key: &[u8], digest: &[u8; 32]) -> Result<Vec<u8>, CoreError> {
    sign(private_key, digest)
}

/// Whether `signature` is an 897-byte Falcon-512 `public_key`'s signature
/// over `message`, as `xrpld`'s `verify` checks it for a falcon key
/// (`verifyFalcon`, `FalconAlgorithm.cpp:51-61` of `xrplf/falcon`): a
/// signature that is not exactly 666 bytes is `Ok(false)` before anything
/// is decoded, as is one with nonzero padding, a non-canonical `s2`, or a
/// value that does not verify. Never panics.
///
/// ```
/// use xrpl_core::crypto::{falcon, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([8; 16], KeyType::Falcon))?;
/// let signature = keys.sign_message(b"pay 10 XRP")?;
/// assert!(falcon::verify(keys.public_key(), b"pay 10 XRP", &signature)?);
/// assert!(!falcon::verify(keys.public_key(), b"pay 99 XRP", &signature)?);
/// // Any length but 666 is refused, the compressed form among them.
/// assert!(!falcon::verify(keys.public_key(), b"pay 10 XRP", &signature[..665])?);
/// // A key that is not 897 bytes starting 0x09 is an error.
/// assert!(falcon::verify(&keys.public_key()[..33], b"pay 10 XRP", &signature).is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `public_key` is not 897 bytes;
/// [`CoreError::ValidationError`] if its first byte is not `0x09` (no
/// Falcon-512 key). A key whose coefficients are out of range is
/// `Ok(false)`.
pub fn verify(public_key: &[u8], message: &[u8], signature: &[u8]) -> Result<bool, CoreError> {
    if public_key.len() != PUBLIC_KEY_LEN {
        return Err(CoreError::InvalidKeyLength {
            expected: PUBLIC_KEY_LEN,
            got: public_key.len(),
        });
    }
    if !is_public_key(public_key) {
        return Err(CoreError::ValidationError(String::from(
            "not a Falcon-512 public key: an 897-byte key starts 0x09",
        )));
    }
    Ok(xrpl_falcon::verify(public_key, message, signature))
}

/// Whether `signature` is an 897-byte Falcon-512 `public_key`'s
/// [`sign_digest`] signature over a 32-byte digest, as `xrpld`'s
/// `verifyDigest` checks a falcon validation, proposal or handshake: the 32
/// bytes are the Falcon message (`FalconAlgorithm.cpp:69-74`).
///
/// ```
/// use xrpl_core::crypto::{falcon, sha512_half, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([6; 16], KeyType::Falcon))?;
/// let digest = sha512_half(b"VAL\0...the validation's fields...");
/// let signature = falcon::sign_digest(keys.private_key(), &digest)?;
/// assert!(falcon::verify_digest(keys.public_key(), &digest, &signature)?);
/// assert!(!falcon::verify_digest(keys.public_key(), &sha512_half(b"other"), &signature)?);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// As [`verify`].
pub fn verify_digest(
    public_key: &[u8],
    digest: &[u8; 32],
    signature: &[u8],
) -> Result<bool, CoreError> {
    verify(public_key, digest, signature)
}

/// [`sign`] with the 40-byte nonce and the 48-byte sampler seed given.
fn sign_with_randomness(
    private_key: &[u8],
    message: &[u8],
    nonce: &[u8; xrpl_falcon::NONCE_LEN],
    sampler_seed: &[u8; xrpl_falcon::SAMPLER_SEED_LEN],
) -> Result<Vec<u8>, CoreError> {
    xrpl_falcon::sign(private_key, message, nonce, sampler_seed)
        .map(|signature| signature.to_vec())
        .map_err(error)
}

/// A `halcyon-xrpl-falcon` error as a [`CoreError`]: what is wrong, never a
/// byte of a key.
fn error(e: xrpl_falcon::Error) -> CoreError {
    match e {
        xrpl_falcon::Error::InvalidLength { expected, got } => {
            CoreError::InvalidKeyLength { expected, got }
        }
        other => CoreError::SigningFailed(other.to_string()),
    }
}

/// Not part of the API: what known-answer tests need, and nothing XRPL
/// does. Hidden from the documentation and outside the SemVer promise; it
/// may change or go in any release.
///
/// XRPL signatures are randomized ([`sign`]); this gives the deterministic
/// form a test vector is written in.
#[doc(hidden)]
pub mod test_vectors {
    use super::CoreError;

    /// [`sign`](super::sign) with the 40-byte nonce and the 48-byte sampler
    /// seed given instead of drawn from the operating system: the same code
    /// path, in the order PQClean draws them. Never sign two different
    /// messages with the same bytes.
    ///
    /// # Errors
    ///
    /// As [`sign`](super::sign).
    pub fn sign_with_randomness(
        private_key: &[u8],
        message: &[u8],
        nonce: &[u8; 40],
        sampler_seed: &[u8; 48],
    ) -> Result<Vec<u8>, CoreError> {
        super::sign_with_randomness(private_key, message, nonce, sampler_seed)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn errors_carry_no_key_bytes() {
        let (secret, _) = derive_keypair(&[3; 16]).unwrap();
        let mut damaged = secret.to_vec();
        damaged[0] = 0x58;
        let message = public_key(&damaged).unwrap_err().to_string();
        assert!(message.contains("not a Falcon-512 secret key"), "{message}");
        assert!(!message.contains(&hex::encode_upper(&damaged[1..9])));
        assert!(matches!(
            sign(&damaged[..1280], b"m"),
            Err(CoreError::InvalidKeyLength {
                expected: 1281,
                got: 1280
            })
        ));
    }

    #[test]
    fn deterministic_signing_is_the_randomized_path() {
        let (secret, public) = derive_keypair(&[4; 16]).unwrap();
        let one = test_vectors::sign_with_randomness(&secret, b"m", &[1; 40], &[2; 48]).unwrap();
        assert_eq!(
            one,
            test_vectors::sign_with_randomness(&secret, b"m", &[1; 40], &[2; 48]).unwrap()
        );
        assert_eq!(one[1..41], [1; 40]);
        let randomized = sign(&secret, b"m").unwrap();
        assert_ne!(randomized, one);
        for signature in [&one, &randomized] {
            assert_eq!(signature.len(), SIGNATURE_LEN);
            assert!(verify(&public, b"m", signature).unwrap());
        }
    }

    #[test]
    fn a_key_that_is_not_falcon_is_an_error() {
        let signature = [0x39; 666];
        assert!(matches!(
            verify(&[9; 33], b"m", &signature),
            Err(CoreError::InvalidKeyLength {
                expected: 897,
                got: 33
            })
        ));
        let mut key = [0u8; 897];
        key[0] = 0x0A;
        assert!(matches!(
            verify(&key, b"m", &signature),
            Err(CoreError::ValidationError(_))
        ));
        key[0] = 0x09;
        assert!(!verify(&key, b"m", &signature).unwrap());
    }
}
