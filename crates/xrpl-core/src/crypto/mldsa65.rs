//! ML-DSA-65 keys (FIPS 204), the post-quantum account keys XRPLF's
//! `xrplf/alphanet-ml-dsa-65` branch of `xrpld` and the AlphaNet test network
//! call `ml-dsa-65` ([`KeyType::MlDsa65`](crate::address::KeyType::MlDsa65);
//! `KeyType::MLDSA65 = 8` in `KeyType.h`, internal, never on the wire).
//! Needs the `mldsa65` feature.
//!
//! The references below are to XRPLF's `rippled` branch `alphanet` at
//! `a867de5e6`, whose tree is the build AlphaNet runs (`5f17c29`).
//!
//! The keys are derived as `xrpld` derives them (`generateSecretKey`,
//! `SecretKey.cpp:948-959`): the 32-byte FIPS 204 seed `ξ` is SHA-512Half of
//! the 16 bytes of an XRPL seed ([`sha512_half`](super::sha512_half)), and
//! `ML-DSA.KeyGen_internal(ξ)` (FIPS 204 Algorithm 6) gives the key pair, the
//! derivation ML-DSA-44 (`dilithium`) uses. There is no account index.
//!
//! | | Bytes | Encoding |
//! |---|---|---|
//! | Public key | [`PUBLIC_KEY_LEN`] (1952) | `pkEncode`, raw: no prefix byte (an XRPL key of this length is ML-DSA-65, `publicKeyType`, `PublicKey.cpp:314-315`) |
//! | Secret key | [`SECRET_KEY_LEN`] (4032) | `skEncode` |
//! | Signature | [`SIGNATURE_LEN`] (3309) | `sigEncode`; a `TxnSignature` of this length has the VL prefix `CD 2C` |
//!
//! The account ID is RIPEMD-160 of SHA-256 of all 1952 public key bytes, as
//! for any other key, so the address is an ordinary `r…` address.
//!
//! ## An account key only
//!
//! An ML-DSA-65 key signs for an account and nothing else: no manifest
//! holds one (`manifestKey`, `Manifest.cpp:83-85`), so it is never a
//! validator's master or signing key, a list publisher's key or a node's
//! identity. Its public key has an `AccountPublic` token (2673 characters,
//! `p…`) and no `NodePublic` token; its 4032-byte secret key has no token at
//! all (`tokens.cpp:306-338`: the secret token payloads stop at 2560 bytes).
//!
//! ## Signatures
//!
//! A signature is FIPS 204 `ML-DSA.Sign` in its pure form with an empty
//! context string, as `xrpld` makes and checks every one (the pq-crystals
//! reference code built with `DILITHIUM_MODE=3`, `mldsa65_keys.c:84-98`):
//! exactly 3309 bytes, written as they are. The message is the raw signing
//! data of a transaction, a multi-signature, a `Batch` signature or a
//! payment channel claim (`sign`, `SecretKey.cpp:732-733`), never a hash of
//! it; a validation or a proposal would sign its 32-byte digest
//! ([`sign_digest`], `SecretKey.cpp:583-584`), though no ML-DSA-65 key
//! signs one.
//!
//! Signing is **hedged**: each signature mixes 32 fresh bytes from the
//! operating system's random source into FIPS 204's `rnd`, as `xrpld` does
//! (its reference code draws them from `randombytes`). Two signatures over
//! the same message differ, and so do the IDs of two signings of one
//! transaction; each verifies.
//!
//! Verification refuses any signature that is not exactly 3309 bytes before
//! it is decoded, as the reference code does (`crypto_sign_verify`), and
//! never panics, whatever the bytes.
//!
//! ```
//! use xrpl_core::crypto::{mldsa65, sha512_half, KeyType, Keypair, Seed};
//!
//! let keys = Keypair::from_seed(&Seed::from_bytes([9; 16], KeyType::MlDsa65))?;
//! assert_eq!(keys.public_key().len(), mldsa65::PUBLIC_KEY_LEN);
//! // A transaction or a claim: the raw signing data.
//! let data = b"STX\0...the fields...";
//! let signature = mldsa65::sign(keys.private_key(), data)?;
//! assert_eq!(signature.len(), mldsa65::SIGNATURE_LEN);
//! assert!(mldsa65::verify(keys.public_key(), data, &signature)?);
//! // Hedged: signing again gives another signature, which verifies too.
//! let again = mldsa65::sign(keys.private_key(), data)?;
//! assert_ne!(again, signature);
//! assert!(mldsa65::verify(keys.public_key(), data, &again)?);
//! # Ok::<(), xrpl_core::CoreError>(())
//! ```
//!
//! ## Where the ledger takes these keys
//!
//! Only where the `QuantumMLDSA65` amendment is enabled ([`QUANTUM_MLDSA65`];
//! `enabledPublicKeyType`, `PublicKey.cpp:333`). The keys add no
//! transaction type, field, ledger entry or fee: only longer
//! `SigningPubKey` and `TxnSignature` values.
//!
//! ## The implementation
//!
//! The keys and signatures come from the RustCrypto `ml-dsa` crate (the one
//! ML-DSA-44 uses), which its authors say has not been independently
//! audited. The tests check it against NIST's ACVP keyGen and sigVer groups
//! for ML-DSA-65 (which hold the cases `xrpld`'s tests carry), `xrpld`'s
//! seed's `ξ`, the payment XRPLF made on AlphaNet with such a key, and a
//! second implementation (`fips204`).

use super::dilithium::{shake256, Rnd};
use crate::CoreError;
use ml_dsa::{
    EncodedSignature, EncodedVerifyingKey, ExpandedSigningKey, ExpandedSigningKeyBytes, MlDsa65,
    Signature, VerifyingKey, B32,
};
use zeroize::{Zeroize, Zeroizing};

#[cfg(not(feature = "std"))]
use alloc::{string::String, vec::Vec};

/// The length of an ML-DSA-65 public key: 1952 bytes (FIPS 204 `pkEncode`).
/// On the ledger the key is written as it is, with no prefix byte; a
/// `SigningPubKey` of this length has the VL prefix `C7 DF`.
///
/// ```
/// assert_eq!(xrpl_core::crypto::mldsa65::PUBLIC_KEY_LEN, 1952);
/// ```
pub const PUBLIC_KEY_LEN: usize = 1952;

/// The length of an ML-DSA-65 secret key: 4032 bytes (FIPS 204 `skEncode`).
///
/// ```
/// assert_eq!(xrpl_core::crypto::mldsa65::SECRET_KEY_LEN, 4032);
/// ```
pub const SECRET_KEY_LEN: usize = 4032;

/// The length of an ML-DSA-65 signature: 3309 bytes (FIPS 204 `sigEncode`).
/// [`verify`] refuses a signature of any other length.
///
/// ```
/// assert_eq!(xrpl_core::crypto::mldsa65::SIGNATURE_LEN, 3309);
/// ```
pub const SIGNATURE_LEN: usize = 3309;

/// The name of the amendment under which the XRP Ledger takes ML-DSA-65
/// keys (`QuantumMLDSA65`, AlphaNet). It is independent of `Quantum`
/// (ML-DSA-44) and of the other post-quantum amendments. Its ID
/// ([`amendment_id`](crate::hashes::amendment_id)) is what a ledger's
/// `Amendments` entry lists.
///
/// ```
/// use xrpl_core::crypto::mldsa65::QUANTUM_MLDSA65;
/// use xrpl_core::hashes::amendment_id;
///
/// assert_eq!(amendment_id(QUANTUM_MLDSA65).to_string(),
///     "87F1A4985BEF4FA70ABFAE6DEA5C9A5253EBD2820A075CF4DA4DF9EF80A0C24E");
/// ```
pub const QUANTUM_MLDSA65: &str = "QuantumMLDSA65";

/// Where `s1 ‖ s2` sit in an encoded secret key: after `ρ` (32 bytes), `K`
/// (32) and `tr` (64); `ℓ + k = 11` polynomials of 256 coefficients, 4 bits
/// each (η = 4), so 1408 bytes.
const S1_S2: core::ops::Range<usize> = 128..1536;

/// Where `tr` (SHAKE256 of the public key, 64 bytes) sits in a secret key.
const TR: core::ops::Range<usize> = 64..128;

/// Whether `bytes` is an ML-DSA-65 public key as `xrpld` recognises one: by
/// its length alone, 1952 bytes (`publicKeyType`, `PublicKey.cpp:314-315`).
/// Every 1952-byte string decodes as a key (`pkDecode` takes any bytes).
///
/// ```
/// use xrpl_core::crypto::mldsa65::is_public_key;
///
/// assert!(is_public_key(&[0u8; 1952]));
/// assert!(!is_public_key(&[0u8; 1951]));
/// assert!(!is_public_key(&[0u8; 1312])); // ML-DSA-44
/// ```
#[must_use]
pub fn is_public_key(bytes: &[u8]) -> bool {
    bytes.len() == PUBLIC_KEY_LEN
}

/// Derive an ML-DSA-65 key pair from a 16-byte XRPL seed, as `xrpld` does:
/// `ξ` = SHA-512Half(seed), then `ML-DSA.KeyGen_internal(ξ)`. Returns the
/// 4032-byte secret key, in a buffer wiped on drop, and the 1952-byte public
/// key.
///
/// ```
/// use xrpl_core::crypto::{mldsa65, sha512_half};
///
/// let seed = [0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
/// // xrpld's ξ of this seed (MLDSA65.cpp:324-325, kTestSeedXi).
/// assert_eq!(
///     hex::encode_upper(sha512_half(&seed)),
///     "DAA295BEED4E2EE94C24015B56AF626B4F21EF9F44F2B3D40FC41C90900A6BF1",
/// );
/// let (secret, public_key) = mldsa65::derive_keypair(&seed)?;
/// assert_eq!((secret.len(), public_key.len()), (4032, 1952));
/// assert_eq!(mldsa65::public_key(&secret)?, public_key);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// None: every seed gives a key pair. The `Result` matches the other key
/// types' `derive_keypair`.
pub fn derive_keypair(seed: &[u8; 16]) -> Result<(Zeroizing<Vec<u8>>, Vec<u8>), CoreError> {
    let xi = super::secret_sha512_half(&[seed]);
    Ok(keypair_from_xi(&xi))
}

/// `ML-DSA.KeyGen_internal(ξ)` (FIPS 204 Algorithm 6): the 4032-byte secret
/// key, in a buffer wiped on drop, and the 1952-byte public key.
fn keypair_from_xi(xi: &[u8; 32]) -> (Zeroizing<Vec<u8>>, Vec<u8>) {
    let mut xi_array = B32::default();
    xi_array.copy_from_slice(xi);
    // ExpandedSigningKey wipes itself on drop (ml-dsa's `zeroize` feature).
    let key = ExpandedSigningKey::<MlDsa65>::from_seed(&xi_array);
    xi_array.as_mut_slice().zeroize();
    let public_key = key.verifying_key().encode().to_vec();
    (encoded_secret_key(&key), public_key)
}

/// Sign `message` with a 4032-byte ML-DSA-65 secret key, as `xrpld`'s `sign`
/// does for an `ml-dsa-65` key: FIPS 204 `ML-DSA.Sign`, pure, with an empty
/// context, hedged with 32 bytes from the operating system's random source.
/// Returns the 3309-byte signature.
///
/// For XRPL signing data (a transaction, a multi-signature, a `Batch`
/// signature, a payment channel claim) the message is the signing data
/// itself, hash prefix and fields, not a hash of it.
/// [`Keypair::sign_message`](super::Keypair::sign_message) and every
/// signing function of the crate sign this way with an ML-DSA-65 key.
///
/// ```
/// use xrpl_core::codec::encode_for_signing;
/// use xrpl_core::crypto::{mldsa65, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([5; 16], KeyType::MlDsa65))?;
/// let tx = serde_json::json!({"TransactionType": "AccountSet",
///     "Account": keys.classic_address(), "Fee": "12", "Sequence": 1,
///     "SigningPubKey": hex::encode_upper(keys.public_key())});
/// let data = encode_for_signing(&tx)?;
/// let signature = mldsa65::sign(keys.private_key(), &data)?;
/// assert!(mldsa65::verify(keys.public_key(), &data, &signature)?);
/// assert!(mldsa65::verify(keys.public_key(), &data, &keys.sign_signing_data(&data)?)?);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// The secret key's `s1` and `s2` are checked to be in range (see
/// [`public_key`]); that it belongs to a given public key is not (a
/// [`Keypair`](super::Keypair) checks that when it is made).
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `private_key` is not 4032 bytes;
/// [`CoreError::SigningFailed`] if it is not a well-formed ML-DSA-65 secret
/// key, or if ML-DSA's rejection sampling finds no signature (FIPS 204
/// bounds this; it has no real chance of happening).
///
/// # Panics
///
/// If the operating system has no random source, as for every key the
/// crate generates: there is no safe signature without one.
#[cfg(feature = "std")]
pub fn sign(private_key: &[u8], message: &[u8]) -> Result<Vec<u8>, CoreError> {
    let mut rnd = Zeroizing::new([0u8; 32]);
    super::signing::fill_random(rnd.as_mut_slice());
    sign_with_rnd(private_key, message, &rnd)
}

/// Sign a 32-byte digest with a 4032-byte ML-DSA-65 secret key, as `xrpld`'s
/// `signDigest` does for an `ml-dsa-65` key (`SecretKey.cpp:583-584`): the
/// 32 bytes are the ML-DSA message (pure, empty context, hedged).
///
/// ```
/// use xrpl_core::crypto::{mldsa65, sha512_half, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([6; 16], KeyType::MlDsa65))?;
/// let digest = sha512_half(b"some fields");
/// let signature = mldsa65::sign_digest(keys.private_key(), &digest)?;
/// assert!(mldsa65::verify_digest(keys.public_key(), &digest, &signature)?);
/// assert!(!mldsa65::verify(keys.public_key(), b"some fields", &signature)?);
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
#[cfg(feature = "std")]
pub fn sign_digest(private_key: &[u8], digest: &[u8; 32]) -> Result<Vec<u8>, CoreError> {
    sign(private_key, digest)
}

/// Whether `signature` is a 1952-byte ML-DSA-65 `public_key`'s signature
/// over `message`, as `xrpld`'s `verify` checks it for an `ml-dsa-65` key
/// (`PublicKey.cpp:615-619`): FIPS 204 `ML-DSA.Verify`, pure, with an empty
/// context. A signature that is not exactly 3309 bytes is `Ok(false)`
/// before anything is decoded, as is one that does not decode or does not
/// match. Never panics.
///
/// ```
/// use xrpl_core::crypto::{mldsa65, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([8; 16], KeyType::MlDsa65))?;
/// let signature = keys.sign_message(b"pay 10 XRP")?;
/// assert!(mldsa65::verify(keys.public_key(), b"pay 10 XRP", &signature)?);
/// assert!(!mldsa65::verify(keys.public_key(), b"pay 99 XRP", &signature)?);
/// // Any length but 3309 is refused.
/// assert!(!mldsa65::verify(keys.public_key(), b"pay 10 XRP", &signature[..3308])?);
/// // A key that is not 1952 bytes is an error.
/// assert!(mldsa65::verify(&keys.public_key()[..1312], b"pay 10 XRP", &signature).is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `public_key` is not 1952 bytes.
pub fn verify(public_key: &[u8], message: &[u8], signature: &[u8]) -> Result<bool, CoreError> {
    let encoded_key = EncodedVerifyingKey::<MlDsa65>::try_from(public_key).map_err(|_| {
        CoreError::InvalidKeyLength {
            expected: PUBLIC_KEY_LEN,
            got: public_key.len(),
        }
    })?;
    if signature.len() != SIGNATURE_LEN {
        return Ok(false);
    }
    let Ok(encoded_signature) = EncodedSignature::<MlDsa65>::try_from(signature) else {
        return Ok(false);
    };
    // sigDecode refuses a malformed hint or a z out of range.
    let Some(signature) = Signature::<MlDsa65>::decode(&encoded_signature) else {
        return Ok(false);
    };
    let key = VerifyingKey::<MlDsa65>::decode(&encoded_key);
    Ok(key.verify_with_context(message, &[], &signature))
}

/// Whether `signature` is a 1952-byte ML-DSA-65 `public_key`'s
/// [`sign_digest`] signature over a 32-byte digest, as `xrpld`'s
/// `verifyDigest` checks it (`PublicKey.cpp:436-440`).
///
/// ```
/// use xrpl_core::crypto::{mldsa65, sha512_half, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([6; 16], KeyType::MlDsa65))?;
/// let digest = sha512_half(b"PRP\0...");
/// let signature = mldsa65::sign_digest(keys.private_key(), &digest)?;
/// assert!(mldsa65::verify_digest(keys.public_key(), &digest, &signature)?);
/// assert!(!mldsa65::verify_digest(keys.public_key(), &sha512_half(b"other"), &signature)?);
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

/// `ML-DSA.Sign` (pure, empty context) with the 32 bytes of `rnd` FIPS 204
/// mixes in: fresh random bytes for a hedged signature, zeros for the
/// deterministic variant.
fn sign_with_rnd(private_key: &[u8], message: &[u8], rnd: &[u8; 32]) -> Result<Vec<u8>, CoreError> {
    let key = expanded_key(private_key)?;
    let mut source = Rnd(Some(Zeroizing::new(*rnd)));
    let signature = key
        .sign_randomized(message, &[], &mut source)
        .map_err(|_| {
            CoreError::SigningFailed(String::from(
                "ML-DSA-65 signing found no signature (rejection sampling)",
            ))
        })?;
    Ok(signature.encode().to_vec())
}

/// Not part of the API: what NIST's FIPS 204 test vectors and reproducible
/// test runs need, and nothing XRPL does. Hidden from the documentation and
/// outside the SemVer promise; it may change or go in any release.
#[doc(hidden)]
pub mod test_vectors {
    use super::{keypair_from_xi, CoreError, Zeroizing};
    #[cfg(not(feature = "std"))]
    use alloc::vec::Vec;

    /// `ML-DSA.KeyGen_internal(ξ)` from a 32-byte FIPS 204 seed ξ (an ACVP
    /// keyGen `seed`): the 4032-byte secret key and the 1952-byte public key.
    /// [`derive_keypair`](super::derive_keypair) computes ξ from an XRPL
    /// seed and then does exactly this.
    pub fn keypair_from_fips204_seed(xi: &[u8; 32]) -> (Zeroizing<Vec<u8>>, Vec<u8>) {
        keypair_from_xi(xi)
    }

    /// [`sign`](super::sign) with the 32 bytes of `rnd` given instead of
    /// drawn from the operating system: the same code path.
    ///
    /// # Errors
    ///
    /// As [`sign`](super::sign).
    pub fn sign_with_rnd(
        private_key: &[u8],
        message: &[u8],
        rnd: &[u8; 32],
    ) -> Result<Vec<u8>, CoreError> {
        super::sign_with_rnd(private_key, message, rnd)
    }

    /// FIPS 204's deterministic variant of `ML-DSA.Sign` (`rnd` is 32 zero
    /// bytes), pure, empty context. `xrpld` never signs this way.
    ///
    /// # Errors
    ///
    /// As [`sign`](super::sign).
    pub fn sign_deterministic(private_key: &[u8], message: &[u8]) -> Result<Vec<u8>, CoreError> {
        sign_with_rnd(private_key, message, &[0; 32])
    }
}

/// The 1952-byte public key of a 4032-byte ML-DSA-65 secret key:
/// `t1` = Power2Round(A·s1 + s2), as `xrpld`'s `derivePublicKey` computes it
/// (`xrpl_mldsa65_public_from_secret`, `mldsa65_keys.c:100-121`), which
/// refuses a key whose `tr` is not SHAKE256 of the public key it gives.
///
/// The secret key's `s1` and `s2` are checked first, which `xrpld` does not
/// do: every coefficient must be in range (−4..=4), since the decoder
/// `ml-dsa` uses would panic on one out of range. `t0` and `K` are not
/// checked.
///
/// ```
/// use xrpl_core::crypto::{mldsa65, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([7; 16], KeyType::MlDsa65))?;
/// assert_eq!(mldsa65::public_key(keys.private_key())?, keys.public_key());
///
/// // A secret key whose tr is changed is refused (MLDSA65.cpp:510-515).
/// let mut damaged = keys.private_key().to_vec();
/// damaged[64] ^= 1;
/// assert!(mldsa65::public_key(&damaged).is_err());
/// assert!(mldsa65::public_key(&[0; 32]).is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `private_key` is not 4032 bytes;
/// [`CoreError::SigningFailed`] if it is not a well-formed ML-DSA-65 secret
/// key (an `s1` or `s2` coefficient out of range, or a `tr` that does not
/// match the public key). The message never holds a byte of the key.
pub fn public_key(private_key: &[u8]) -> Result<Vec<u8>, CoreError> {
    let key = expanded_key(private_key)?;
    let public_key = key.verifying_key().encode();
    let mut tr = Zeroizing::new([0u8; 64]);
    shake256(&public_key, tr.as_mut_slice());
    // tr is a hash of the public key, not a secret: an ordinary comparison.
    if private_key.get(TR) != Some(tr.as_slice()) {
        return Err(malformed("its tr is not the hash of its public key"));
    }
    Ok(public_key.to_vec())
}

/// A 4032-byte secret key decoded, once its `s1` and `s2` are checked (the
/// decoder in `ml-dsa` panics on a coefficient out of range).
fn expanded_key(private_key: &[u8]) -> Result<ExpandedSigningKey<MlDsa65>, CoreError> {
    if private_key.len() != SECRET_KEY_LEN {
        return Err(CoreError::InvalidKeyLength {
            expected: SECRET_KEY_LEN,
            got: private_key.len(),
        });
    }
    if !coefficients_in_range(private_key.get(S1_S2).unwrap_or_default()) {
        return Err(malformed("an s1 or s2 coefficient is out of range"));
    }
    let mut bytes = ExpandedSigningKeyBytes::<MlDsa65>::try_from(private_key)
        .map_err(|_| malformed("it is not 4032 bytes"))?;
    #[allow(
        deprecated,
        reason = "xrpld's secret key is the 4032-byte skEncode form, which ml-dsa 0.1 \
                  deprecates in favour of the 32-byte seed form"
    )]
    let key = ExpandedSigningKey::<MlDsa65>::from_expanded(&bytes);
    bytes.as_mut_slice().zeroize();
    Ok(key)
}

/// The 4032-byte `skEncode` of `key`, in a buffer wiped on drop.
fn encoded_secret_key(key: &ExpandedSigningKey<MlDsa65>) -> Zeroizing<Vec<u8>> {
    #[allow(
        deprecated,
        reason = "xrpld's secret key is the 4032-byte skEncode form, which ml-dsa 0.1 \
                  deprecates in favour of the 32-byte seed form"
    )]
    let mut bytes = key.to_expanded();
    let secret = Zeroizing::new(bytes.to_vec());
    bytes.as_mut_slice().zeroize();
    secret
}

/// Whether every 4-bit coefficient of the packed `s1 ‖ s2` is at most
/// 2η = 8 (FIPS 204 `BitPack(s, η, η)` stores η − s, in 0..=8). Each byte
/// holds two coefficients.
fn coefficients_in_range(packed: &[u8]) -> bool {
    let mut ok = true;
    for byte in packed {
        // No early exit: the time taken does not depend on the key.
        ok &= (byte & 0x0F) <= 8;
        ok &= (byte >> 4) <= 8;
    }
    ok && packed.len() == S1_S2.len()
}

/// The error for a secret key that is not well formed: what is wrong,
/// never a byte of the key.
fn malformed(why: &str) -> CoreError {
    CoreError::SigningFailed(format!("not an ML-DSA-65 secret key: {why}"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn a_coefficient_out_of_range_is_refused_not_a_panic() {
        let (secret, public_key) = derive_keypair(&[3; 16]).unwrap();
        assert_eq!(super::public_key(&secret).unwrap(), public_key);
        // Coefficients across s1 ‖ s2 (2816 of them), set to every value
        // 9..=15 (out of range) and to 8 (in range, but another key).
        for coefficient in (0..2816).step_by(89).chain([0, 1, 1279, 1280, 2815]) {
            for value in 8u8..16 {
                let mut damaged = secret.to_vec();
                let byte = S1_S2.start + coefficient / 2;
                if coefficient % 2 == 0 {
                    damaged[byte] = (damaged[byte] & 0xF0) | value;
                } else {
                    damaged[byte] = (damaged[byte] & 0x0F) | (value << 4);
                }
                let result = super::public_key(&damaged);
                if value == 8 {
                    match result {
                        Ok(derived) => assert_eq!(derived, public_key),
                        Err(e) => assert!(e.to_string().contains("tr is not"), "{e}"),
                    }
                } else {
                    let err = result.unwrap_err().to_string();
                    assert!(err.contains("out of range"), "{err}");
                    assert!(sign_with_rnd(&damaged, b"m", &[0; 32]).is_err());
                }
            }
        }
    }

    #[test]
    fn a_secret_key_of_the_wrong_length_is_refused() {
        for len in [0, 32, 64, 2560, 4031, 4033] {
            assert!(matches!(
                super::public_key(&vec![0; len]),
                Err(CoreError::InvalidKeyLength { expected: 4032, got }) if got == len
            ));
        }
    }

    #[cfg(feature = "std")]
    #[test]
    fn hedged_and_deterministic_signing() {
        let (secret, public_key) = derive_keypair(&[11; 16]).unwrap();
        let one = test_vectors::sign_deterministic(&secret, b"m").unwrap();
        assert_eq!(
            one,
            test_vectors::sign_deterministic(&secret, b"m").unwrap()
        );
        assert_eq!(
            one,
            test_vectors::sign_with_rnd(&secret, b"m", &[0; 32]).unwrap()
        );
        let hedged = sign(&secret, b"m").unwrap();
        assert_ne!(hedged, one);
        for signature in [&one, &hedged] {
            assert_eq!(signature.len(), SIGNATURE_LEN);
            assert!(verify(&public_key, b"m", signature).unwrap());
        }
        assert!(matches!(
            sign(&secret[..4031], b"m"),
            Err(CoreError::InvalidKeyLength {
                expected: 4032,
                got: 4031
            })
        ));
    }

    /// Signatures of the right length but random bytes: refused, never a
    /// panic (sigDecode sees malformed hints and z out of range).
    #[test]
    fn random_signatures_are_refused_without_a_panic() {
        let (_, public_key) = derive_keypair(&[12; 16]).unwrap();
        let mut state = 0x9E37_79B9_7F4A_7C15u64;
        let mut signature = vec![0u8; SIGNATURE_LEN];
        for _ in 0..200 {
            for byte in signature.iter_mut() {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                *byte = state.to_le_bytes()[0];
            }
            assert!(!verify(&public_key, b"m", &signature).unwrap());
        }
        for fill in [0x00, 0xFF] {
            assert!(!verify(&public_key, b"m", &[fill; SIGNATURE_LEN]).unwrap());
        }
    }

    #[test]
    fn the_range_check_reads_both_nibbles() {
        let mut packed = vec![0x88u8; S1_S2.len()];
        assert!(coefficients_in_range(&packed));
        packed[700] = 0x89;
        assert!(!coefficients_in_range(&packed));
        packed[700] = 0x98;
        assert!(!coefficients_in_range(&packed));
        assert!(!coefficients_in_range(&packed[..10]));
    }
}
