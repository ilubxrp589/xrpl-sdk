//! ML-DSA-44 keys (FIPS 204), the post-quantum keys XRPLF's `xrplf/quantum`
//! branch of `rippled` calls `dilithium` ([`KeyType::Dilithium`](crate::address::KeyType::Dilithium)).
//! Needs the `pq` feature.
//!
//! The keys are derived exactly as that branch derives them (`SecretKey.cpp`
//! at `ee54310ad4`, `generateSecretKey` and `generateKeyPair`): the 32-byte
//! FIPS 204 seed `ξ` is the first 32 bytes of SHA-512 over the 16 bytes of
//! an XRPL seed ([`sha512_half`](super::sha512_half)), and
//! `ML-DSA.KeyGen_internal(ξ)` (FIPS 204 Algorithm 6) gives the key pair.
//! There is no account index: the same key serves an account and a node.
//!
//! | | Bytes | Encoding |
//! |---|---|---|
//! | Public key | [`PUBLIC_KEY_LEN`] (1312) | `pkEncode`, raw: no prefix byte (an XRPL key of this length is ML-DSA-44) |
//! | Secret key | [`SECRET_KEY_LEN`] (2560) | `skEncode` |
//!
//! The account ID is RIPEMD-160 of SHA-256 of all 1312 public key bytes,
//! as for any other key, so the address is an ordinary `r…` address.
//!
//! ## Signatures
//!
//! A signature is FIPS 204 `ML-DSA.Sign` in its pure form with an empty
//! context string, as `rippled` makes and checks every one
//! (`SecretKey.cpp` `sign`/`signDigest`, `PublicKey.cpp` `verify`/`verifyDigest`
//! at `ee54310ad4`): exactly [`SIGNATURE_LEN`] (2420) bytes, written as they
//! are (no DER). What the key signs depends on what is signed:
//!
//! | Signed | The ML-DSA message | Here |
//! |---|---|---|
//! | Transactions, multi-signatures, `Batch` signatures, payment channel claims, manifests, validator lists | the raw signing data: a hash prefix such as `STX\0` and the fields, **not** a hash of them (as for Ed25519; secp256k1 signs SHA-512Half of them) | [`sign`], [`verify`], and every signing function of the crate through [`Keypair`](super::Keypair) |
//! | Validations and proposals | the 32-byte SHA-512Half signing hash itself | [`sign_digest`], [`verify_digest`] |
//!
//! Signing is **hedged**: each signature mixes 32 fresh bytes from the
//! operating system's random source into FIPS 204's `rnd`, as `rippled`
//! does (its ML-DSA code is built with `DILITHIUM_RANDOMIZED_SIGNING`). Two
//! signatures over the same message differ, and so do the IDs of two
//! signings of one transaction; each verifies. A signed transaction's ID is
//! known only once it is signed.
//!
//! Verification refuses any signature that is not exactly 2420 bytes before
//! it is decoded, as `rippled` does, and never panics, whatever the bytes.
//!
//! ```
//! use xrpl_core::crypto::{dilithium, sha512_half, KeyType, Keypair, Seed};
//!
//! let keys = Keypair::from_seed(&Seed::from_bytes([9; 16], KeyType::Dilithium))?;
//! // A transaction or a claim: the raw signing data.
//! let data = b"STX\0...the fields...";
//! let signature = dilithium::sign(keys.private_key(), data)?;
//! assert_eq!(signature.len(), dilithium::SIGNATURE_LEN);
//! assert!(dilithium::verify(keys.public_key(), data, &signature)?);
//! // Hedged: signing again gives another signature, which verifies too.
//! let again = dilithium::sign(keys.private_key(), data)?;
//! assert_ne!(again, signature);
//! assert!(dilithium::verify(keys.public_key(), data, &again)?);
//!
//! // A validation or a proposal: the 32-byte digest is the message.
//! let digest = sha512_half(b"VAL\0...the fields...");
//! let signature = dilithium::sign_digest(keys.private_key(), &digest)?;
//! assert!(dilithium::verify_digest(keys.public_key(), &digest, &signature)?);
//! # Ok::<(), xrpl_core::CoreError>(())
//! ```
//!
//! ## The implementation
//!
//! The keys and signatures come from the RustCrypto `ml-dsa` crate, which
//! its authors say has not been independently audited. The tests check it
//! against `rippled`'s own vectors, against a signature an `xrpld` of the
//! `xrplf/quantum` branch made (through xrpl.js's test fixture), against
//! NIST's ACVP vectors for ML-DSA-44, and against a second implementation
//! (`fips204`).
//!
//! ```
//! use xrpl_core::crypto::{dilithium, KeyType, Keypair, Seed};
//!
//! // rippled's genesis seed ("masterpassphrase"), as a dilithium seed.
//! let seed = Seed::from_base58_with_type("snoPBrXtMeMyMHUVTgbuqAfg1SUTb", KeyType::Dilithium)?;
//! let keys = Keypair::from_seed(&seed)?;
//! assert_eq!(keys.public_key().len(), dilithium::PUBLIC_KEY_LEN);
//! assert_eq!(keys.private_key().len(), dilithium::SECRET_KEY_LEN);
//! // rippled's Seed_test.cpp (xrplf/quantum) gives this address.
//! assert_eq!(keys.classic_address(), "rajLbcNJhGJGb8BsGMaaGBzRMvhgja9oZB");
//! # Ok::<(), xrpl_core::CoreError>(())
//! ```

use crate::CoreError;
use ml_dsa::signature::rand_core::{TryCryptoRng, TryRng};
use ml_dsa::{
    EncodedSignature, EncodedVerifyingKey, ExpandedSigningKey, ExpandedSigningKeyBytes, MlDsa44,
    Signature, VerifyingKey, B32,
};
use zeroize::{Zeroize, Zeroizing};

#[cfg(not(feature = "std"))]
use alloc::{string::String, vec::Vec};

/// The length of an ML-DSA-44 public key: 1312 bytes (FIPS 204 `pkEncode`).
/// On the ledger the key is written as it is, with no prefix byte.
///
/// ```
/// assert_eq!(xrpl_core::crypto::dilithium::PUBLIC_KEY_LEN, 1312);
/// ```
pub const PUBLIC_KEY_LEN: usize = 1312;

/// The length of an ML-DSA-44 secret key: 2560 bytes (FIPS 204 `skEncode`).
///
/// ```
/// assert_eq!(xrpl_core::crypto::dilithium::SECRET_KEY_LEN, 2560);
/// ```
pub const SECRET_KEY_LEN: usize = 2560;

/// The length of an ML-DSA-44 signature: 2420 bytes (FIPS 204 `sigEncode`).
/// A `TxnSignature` of this length is written with the VL prefix `C9 B3`.
/// [`verify`] refuses a signature of any other length.
///
/// ```
/// assert_eq!(xrpl_core::crypto::dilithium::SIGNATURE_LEN, 2420);
/// ```
pub const SIGNATURE_LEN: usize = 2420;

/// Where `s1 ‖ s2` sit in an encoded secret key: after `ρ` (32 bytes), `K`
/// (32) and `tr` (64); `ℓ + k = 8` polynomials of 256 coefficients, 3 bits
/// each (η = 2), so 768 bytes.
const S1_S2: core::ops::Range<usize> = 128..896;

/// Where `tr` (SHAKE256 of the public key, 64 bytes) sits in a secret key.
const TR: core::ops::Range<usize> = 64..128;

/// Derive an ML-DSA-44 key pair from a 16-byte XRPL seed, as `rippled`'s
/// `xrplf/quantum` branch does: `ξ` = SHA-512Half(seed), then
/// `ML-DSA.KeyGen_internal(ξ)`. Returns the 2560-byte secret key, in a
/// buffer wiped on drop, and the 1312-byte public key.
///
/// ```
/// use xrpl_core::crypto::{dilithium, sha512_half};
///
/// // rippled's genesis seed: the first 16 bytes of SHA-512Half("masterpassphrase").
/// let mut seed = [0u8; 16];
/// seed.copy_from_slice(&sha512_half(b"masterpassphrase")[..16]);
/// let (secret, public_key) = dilithium::derive_keypair(&seed)?;
/// // rippled's known answer (SecretKey_test.cpp, testDilithiumFips204KnownAnswer).
/// assert_eq!(
///     hex::encode_upper(sha512_half(&public_key)),
///     "208BAD44129DF72B6F5E31368DE0B104F8F06E0A0EC6A2C62DFA34B003958511",
/// );
/// assert_eq!(
///     hex::encode_upper(sha512_half(&secret)),
///     "C5BE235D5DCB0F589B75DACC1B0CDA965A3B03E25593CBE9381D41481DA43031",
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
    let xi = super::secret_sha512_half(&[seed]);
    Ok(keypair_from_xi(&xi))
}

/// `ML-DSA.KeyGen_internal(ξ)` (FIPS 204 Algorithm 6): the 2560-byte secret
/// key, in a buffer wiped on drop, and the 1312-byte public key.
fn keypair_from_xi(xi: &[u8; 32]) -> (Zeroizing<Vec<u8>>, Vec<u8>) {
    let mut xi_array = B32::default();
    xi_array.copy_from_slice(xi);
    // ExpandedSigningKey wipes itself on drop (ml-dsa's `zeroize` feature).
    let key = ExpandedSigningKey::<MlDsa44>::from_seed(&xi_array);
    xi_array.as_mut_slice().zeroize();
    let public_key = key.verifying_key().encode().to_vec();
    (encoded_secret_key(&key), public_key)
}

/// Sign `message` with a 2560-byte ML-DSA-44 secret key, as `rippled`'s
/// `sign` does for a dilithium key: FIPS 204 `ML-DSA.Sign`, pure, with an
/// empty context, hedged with 32 bytes from the operating system's random
/// source. Returns the 2420-byte signature.
///
/// For XRPL signing data (a transaction, a multi-signature, a `Batch`
/// signature, a payment channel claim) the message is the signing data
/// itself, hash prefix and fields, not a hash of it.
/// [`Keypair::sign_message`](super::Keypair::sign_message) and every
/// signing function of the crate sign this way with a dilithium key. For a
/// validation or a proposal, use [`sign_digest`].
///
/// ```
/// use xrpl_core::codec::encode_for_signing;
/// use xrpl_core::crypto::{dilithium, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([5; 16], KeyType::Dilithium))?;
/// let tx = serde_json::json!({"TransactionType": "AccountSet",
///     "Account": keys.classic_address(), "Fee": "12", "Sequence": 1,
///     "SigningPubKey": hex::encode_upper(keys.public_key())});
/// let data = encode_for_signing(&tx)?;
/// assert!(data.starts_with(b"STX\0"));
/// let signature = dilithium::sign(keys.private_key(), &data)?;
/// assert!(dilithium::verify(keys.public_key(), &data, &signature)?);
/// // The same as the key pair signs it (hedged, so not the same bytes).
/// assert!(dilithium::verify(keys.public_key(), &data, &keys.sign_signing_data(&data)?)?);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// The secret key's `s1` and `s2` are checked to be in range (see
/// [`public_key`]); that it belongs to a given public key is not (a
/// [`Keypair`](super::Keypair) checks that when it is made).
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `private_key` is not 2560 bytes;
/// [`CoreError::SigningFailed`] if it is not a well-formed ML-DSA-44 secret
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

/// Sign a 32-byte digest with a 2560-byte ML-DSA-44 secret key, as
/// `rippled`'s `signDigest` does for a dilithium key: the 32 bytes are the
/// ML-DSA message (pure, empty context, hedged). This is how a validation
/// (`STValidation`) and a consensus proposal are signed: their SHA-512Half
/// signing hash is the message, where a transaction signs its raw signing
/// data ([`sign`]).
///
/// ```
/// use xrpl_core::crypto::{dilithium, sha512_half, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([6; 16], KeyType::Dilithium))?;
/// let fields = b"VAL\0...the validation's fields...";
/// let digest = sha512_half(fields);
/// let signature = dilithium::sign_digest(keys.private_key(), &digest)?;
/// assert!(dilithium::verify_digest(keys.public_key(), &digest, &signature)?);
/// // A digest signature is not a signature over the fields themselves.
/// assert!(!dilithium::verify(keys.public_key(), fields, &signature)?);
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

/// Whether `signature` is a 1312-byte ML-DSA-44 `public_key`'s signature
/// over `message`, as `rippled`'s `verify` checks it for a dilithium key:
/// FIPS 204 `ML-DSA.Verify`, pure, with an empty context. A signature that
/// is not exactly 2420 bytes is `Ok(false)` before anything is decoded (the
/// reference code `rippled` builds on refuses any other length), as is one
/// that does not decode or does not match. Never panics.
///
/// ```
/// use xrpl_core::crypto::{dilithium, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([8; 16], KeyType::Dilithium))?;
/// let signature = keys.sign_message(b"pay 10 XRP")?;
/// assert!(dilithium::verify(keys.public_key(), b"pay 10 XRP", &signature)?);
/// assert!(!dilithium::verify(keys.public_key(), b"pay 99 XRP", &signature)?);
/// // Any length but 2420 is refused.
/// assert!(!dilithium::verify(keys.public_key(), b"pay 10 XRP", &signature[..2419])?);
/// // A key that is not 1312 bytes is an error.
/// assert!(dilithium::verify(&keys.public_key()[..33], b"pay 10 XRP", &signature).is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `public_key` is not 1312 bytes. (Every
/// 1312-byte string is an ML-DSA-44 public key: `pkDecode` takes any bytes.)
pub fn verify(public_key: &[u8], message: &[u8], signature: &[u8]) -> Result<bool, CoreError> {
    let encoded_key = EncodedVerifyingKey::<MlDsa44>::try_from(public_key).map_err(|_| {
        CoreError::InvalidKeyLength {
            expected: PUBLIC_KEY_LEN,
            got: public_key.len(),
        }
    })?;
    if signature.len() != SIGNATURE_LEN {
        return Ok(false);
    }
    let Ok(encoded_signature) = EncodedSignature::<MlDsa44>::try_from(signature) else {
        return Ok(false);
    };
    // sigDecode refuses a malformed hint or a z out of range.
    let Some(signature) = Signature::<MlDsa44>::decode(&encoded_signature) else {
        return Ok(false);
    };
    let key = VerifyingKey::<MlDsa44>::decode(&encoded_key);
    Ok(key.verify_with_context(message, &[], &signature))
}

/// Whether `signature` is a 1312-byte ML-DSA-44 `public_key`'s
/// [`sign_digest`] signature over a 32-byte digest, as `rippled`'s
/// `verifyDigest` checks a dilithium validation or proposal: the 32 bytes
/// are the ML-DSA message.
///
/// ```
/// use xrpl_core::crypto::{dilithium, sha512_half, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([6; 16], KeyType::Dilithium))?;
/// let digest = sha512_half(b"PRP\0...the proposal's fields...");
/// let signature = dilithium::sign_digest(keys.private_key(), &digest)?;
/// assert!(dilithium::verify_digest(keys.public_key(), &digest, &signature)?);
/// assert!(!dilithium::verify_digest(keys.public_key(), &sha512_half(b"other"), &signature)?);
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
                "ML-DSA-44 signing found no signature (rejection sampling)",
            ))
        })?;
    Ok(signature.encode().to_vec())
}

/// The `rnd` of one ML-DSA signature, handed to `ml-dsa` as the random
/// source it draws it from: 32 bytes, once. Asked for anything else, it
/// fails rather than give bytes it does not have. (ML-DSA-65 signs with it
/// too, `mldsa65`.)
pub(super) struct Rnd(pub(super) Option<Zeroizing<[u8; 32]>>);

/// A request [`Rnd`] cannot answer: more than the one 32-byte `rnd`.
#[derive(Debug)]
pub(super) struct RndSpent;

impl core::fmt::Display for RndSpent {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("ML-DSA asked for more than its 32 bytes of rnd")
    }
}

impl core::error::Error for RndSpent {}

impl TryRng for Rnd {
    type Error = RndSpent;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        Err(RndSpent)
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        Err(RndSpent)
    }

    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
        match self.0.take() {
            Some(rnd) if dst.len() == rnd.len() => {
                dst.copy_from_slice(rnd.as_slice());
                Ok(())
            }
            _ => Err(RndSpent),
        }
    }
}

/// The bytes are from the operating system's random source (or, for the
/// test vectors alone, given).
impl TryCryptoRng for Rnd {}

/// Not part of the API: what NIST's FIPS 204 test vectors need, and nothing
/// XRPL does. Hidden from the documentation and outside the SemVer promise;
/// it may change or go in any release.
///
/// XRPL keys come from a seed through [`derive_keypair`], and XRPL
/// signatures are hedged ([`sign`]); these functions give the deterministic
/// forms the vectors are written in.
#[doc(hidden)]
pub mod test_vectors {
    use super::{keypair_from_xi, CoreError, Zeroizing};

    #[cfg(not(feature = "std"))]
    use alloc::vec::Vec;

    /// `ML-DSA.KeyGen_internal(ξ)` from a 32-byte FIPS 204 seed ξ (an
    /// ACVP keyGen `seed`): the 2560-byte secret key and the 1312-byte
    /// public key. [`derive_keypair`](super::derive_keypair) computes ξ from
    /// an XRPL seed and then does exactly this.
    pub fn keypair_from_fips204_seed(xi: &[u8; 32]) -> (Zeroizing<Vec<u8>>, Vec<u8>) {
        keypair_from_xi(xi)
    }

    /// [`sign`](super::sign) with the 32 bytes of `rnd` given instead of
    /// drawn from the operating system: the same code path, for an ACVP
    /// sigGen vector that gives its `rnd`.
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
    /// bytes), pure, empty context. `rippled` never signs this way; an
    /// ACVP sigGen vector marked deterministic does.
    ///
    /// # Errors
    ///
    /// As [`sign`](super::sign).
    pub fn sign_deterministic(private_key: &[u8], message: &[u8]) -> Result<Vec<u8>, CoreError> {
        sign_with_rnd(private_key, message, &[0; 32])
    }
}

/// The 1312-byte public key of a 2560-byte ML-DSA-44 secret key:
/// `t1` = Power2Round(A·s1 + s2), as `rippled`'s `derivePublicKey` computes
/// it (`dilithiumPublicKeyFromSecret`, `SecretKey.cpp`).
///
/// The secret key is checked first, which `rippled` does not do: every
/// coefficient of `s1` and `s2` must be in range (−2..=2), and its `tr` must
/// be SHAKE256 of the public key it gives, so a key whose public half does
/// not match is refused rather than signing for another key. `t0` and `K`
/// are not checked.
///
/// ```
/// use xrpl_core::crypto::{dilithium, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([7; 16], KeyType::Dilithium))?;
/// assert_eq!(dilithium::public_key(keys.private_key())?, keys.public_key());
///
/// // A secret key with one byte changed is refused.
/// let mut damaged = keys.private_key().to_vec();
/// damaged[100] ^= 1; // inside tr
/// assert!(dilithium::public_key(&damaged).is_err());
/// assert!(dilithium::public_key(&[0; 32]).is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `private_key` is not 2560 bytes;
/// [`CoreError::SigningFailed`] if it is not a well-formed ML-DSA-44 secret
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

/// A 2560-byte secret key decoded, once its `s1` and `s2` are checked (the
/// decoder in `ml-dsa` panics on a coefficient out of range).
fn expanded_key(private_key: &[u8]) -> Result<ExpandedSigningKey<MlDsa44>, CoreError> {
    if private_key.len() != SECRET_KEY_LEN {
        return Err(CoreError::InvalidKeyLength {
            expected: SECRET_KEY_LEN,
            got: private_key.len(),
        });
    }
    if !coefficients_in_range(private_key.get(S1_S2).unwrap_or_default()) {
        return Err(malformed("an s1 or s2 coefficient is out of range"));
    }
    let mut bytes = ExpandedSigningKeyBytes::<MlDsa44>::try_from(private_key)
        .map_err(|_| malformed("it is not 2560 bytes"))?;
    #[allow(
        deprecated,
        reason = "rippled's secret key is the 2560-byte skEncode form, which ml-dsa 0.1 \
                  deprecates in favour of the 32-byte seed form"
    )]
    let key = ExpandedSigningKey::<MlDsa44>::from_expanded(&bytes);
    bytes.as_mut_slice().zeroize();
    Ok(key)
}

/// The 2560-byte `skEncode` of `key`, in a buffer wiped on drop.
fn encoded_secret_key(key: &ExpandedSigningKey<MlDsa44>) -> Zeroizing<Vec<u8>> {
    #[allow(
        deprecated,
        reason = "rippled's secret key is the 2560-byte skEncode form, which ml-dsa 0.1 \
                  deprecates in favour of the 32-byte seed form"
    )]
    let mut bytes = key.to_expanded();
    let secret = Zeroizing::new(bytes.to_vec());
    bytes.as_mut_slice().zeroize();
    secret
}

/// Whether every 3-bit coefficient of the packed `s1 ‖ s2` is at most
/// 2η = 4 (FIPS 204 `BitPack(s, η, η)` stores η − s, in 0..=4). The bits
/// are little-endian, so three bytes hold eight coefficients.
fn coefficients_in_range(packed: &[u8]) -> bool {
    let mut ok = true;
    for chunk in packed.chunks(3) {
        let word = chunk
            .iter()
            .rev()
            .fold(0u32, |acc, byte| (acc << 8) | u32::from(*byte));
        for i in 0..8 {
            // No early exit: the time taken does not depend on the key.
            ok &= ((word >> (3 * i)) & 0b111) <= 4;
        }
    }
    ok && packed.len().is_multiple_of(3)
}

/// SHAKE256 of `data`, `out.len()` bytes of it.
pub(super) fn shake256(data: &[u8], out: &mut [u8]) {
    use shake::{ExtendableOutput, Update, XofReader};
    let mut hasher = shake::Shake256::default();
    hasher.update(data);
    hasher.finalize_xof().read(out);
}

/// The error for a secret key that is not well formed: what is wrong,
/// never a byte of the key.
fn malformed(why: &str) -> CoreError {
    CoreError::SigningFailed(format!("not an ML-DSA-44 secret key: {why}"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn a_coefficient_out_of_range_is_refused_not_a_panic() {
        let (secret, public_key) = derive_keypair(&[3; 16]).unwrap();
        assert_eq!(super::public_key(&secret).unwrap(), public_key);
        // Each of the 2048 coefficients of s1 ‖ s2, set to 5, 6 and 7 (out
        // of range) and to 4 (in range, but another key).
        for coefficient in (0..2048).step_by(97).chain([0, 1, 7, 8, 2047]) {
            for value in 4u32..8 {
                let mut damaged = secret.to_vec();
                let bit = S1_S2.start * 8 + coefficient * 3;
                for b in 0..3 {
                    let (byte, shift) = ((bit + b) / 8, (bit + b) % 8);
                    damaged[byte] &= !(1 << shift);
                    if (value >> b) & 1 == 1 {
                        damaged[byte] |= 1 << shift;
                    }
                }
                let result = super::public_key(&damaged);
                if value == 4 {
                    // In range, so it decodes. A changed s1 changes the
                    // public key, so tr no longer matches; a changed s2
                    // rarely moves t1, so the key may still read, with the
                    // same public key (rippled reads it too).
                    match result {
                        Ok(derived) => assert_eq!(derived, public_key),
                        Err(e) => {
                            assert!(e.to_string().contains("tr is not"), "{e}");
                            assert_ne!(damaged, *secret);
                        }
                    }
                } else {
                    let err = result.unwrap_err().to_string();
                    assert!(err.contains("out of range"), "{err}");
                }
            }
        }
    }

    #[test]
    fn a_secret_key_of_the_wrong_length_is_refused() {
        for len in [0, 32, 64, 2559, 2561, 4032] {
            assert!(matches!(
                super::public_key(&vec![0; len]),
                Err(CoreError::InvalidKeyLength { expected: 2560, got }) if got == len
            ));
        }
    }

    #[test]
    fn rnd_gives_its_32_bytes_once() {
        let mut rnd = Rnd(Some(Zeroizing::new([7; 32])));
        assert!(rnd.try_next_u32().is_err());
        assert!(rnd.try_next_u64().is_err());
        let mut short = [0u8; 31];
        // A request of the wrong size spends it, and gets nothing.
        assert!(rnd.try_fill_bytes(&mut short).is_err());
        assert_eq!(short, [0; 31]);
        let mut rnd = Rnd(Some(Zeroizing::new([7; 32])));
        let mut out = [0u8; 32];
        rnd.try_fill_bytes(&mut out).unwrap();
        assert_eq!(out, [7; 32]);
        assert!(rnd.try_fill_bytes(&mut out).is_err());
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
            sign(&secret[..2559], b"m"),
            Err(CoreError::InvalidKeyLength {
                expected: 2560,
                got: 2559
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
                // xorshift64: reproducible, no dependency.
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
    fn the_range_check_reads_little_endian_bits() {
        // Eight coefficients 0..=7 packed little-endian: 0b111_110_101_100_011_010_001_000.
        let word: u32 = (0..8).fold(0, |acc, i| acc | (i << (3 * i)));
        assert!(!coefficients_in_range(&word.to_le_bytes()[..3]));
        let in_range: u32 = (0..8).fold(0, |acc, i| acc | ((i % 5) << (3 * i)));
        assert!(coefficients_in_range(&in_range.to_le_bytes()[..3]));
        assert!(!coefficients_in_range(&[0, 0]));
    }
}
