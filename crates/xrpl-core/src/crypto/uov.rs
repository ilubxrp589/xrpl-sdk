//! UOV keys: Unbalanced Oil and Vinegar, the parameter set OV-Ip (GF(256),
//! 119 variables, 45 equations) with a compressed public key ("pkc"), as
//! XRPLF's UOV branches of `xrpld` sign with it ([`KeyType::Uov`](crate::address::KeyType::Uov)).
//! Needs the `pq` feature.
//!
//! `xrpld` builds pqov at commit `fac2ec1fe6d8ea508eab4b98eb5341e1eed930a4`
//! (round 3 of the NIST additional-signatures process) with
//! `_OV256_119_45 _OV_PKC` and no patch (`cmake/deps/pqov.cmake:11-28` at
//! `xrplf/alphanet-uov-falcon` `8b755aec22` and at `xrplf/uov`
//! `666fc1d9d2`). The cryptography is the crate `halcyon-xrpl-uov` (library
//! `xrpl_uov`), a port of that code's portable path to safe, `no_std` Rust
//! (pqov is CC0 or Apache-2.0), following the layout of xrpl.js's `ov.ts`;
//! this module is the SDK's face of it, with the SDK's errors
//! ([`CoreError`]) and the operating system's random salt ([`sign`]). A
//! program that needs only UOV signatures can use that crate alone. Every
//! implementation of pqov computes the same functions (one known-answer
//! digest for all of them in pqov's `SHA256SUMS`), so these are the bytes an
//! `xrpld` makes whether it runs the portable code or the AVX2 code.
//!
//! | | Bytes | What |
//! |---|---|---|
//! | Secret | [`SEED_LEN`] (32) | the seed every part of the key is derived from (`sk_seed`) |
//! | Public key | [`PUBLIC_KEY_LEN`] (46,591) | `pk_seed` (16) ‖ `P3` (45 × 1,035): pqov's `cpk_t` |
//! | Signature | [`SIGNATURE_LEN`] (135) | `w` (119) ‖ `salt` (16): `ov_sign`'s output, no message appended |
//! | Expanded public key | [`EXPANDED_PUBLIC_KEY_LEN`] (321,300) | `P1` ‖ `P2` ‖ `P3`, made to verify |
//! | Expanded secret key | [`EXPANDED_SECRET_KEY_LEN`] (278,087) | `sk_seed` ‖ `O` ‖ `P1` ‖ `S`: pqov's `sk_t` ([`SecretKey::to_bytes`]) |
//!
//! On the ledger a UOV key never travels as it is: a `PQKeySet` publishes its
//! 46,593-byte **key form** `F0 01` ‖ public key, and a transaction names it
//! by the 21-byte reference `F1` ‖ key id (see [`pq_key`](super::pq_key)).
//!
//! # Keys from a seed
//!
//! The 32-byte seed of an account key is SHA-512Half of the 16 bytes of an
//! ordinary `s…` family seed ([`derive_seed`]; `seedFromFamilySeed`,
//! `PQPublicKey.cpp:609-613` at the 12-05 `xrplf/uov` pin and the same in
//! every later UOV branch). The `validator-keys` tool draws a validator's 32
//! bytes at random instead. From the seed (`generate_keypair_pkc`,
//! `src/ov_keypair.c`):
//!
//! 1. SHAKE256(seed) gives `pk_seed` (16 bytes) and the secret matrix `O`
//!    (74 × 45 bytes, by column);
//! 2. AES-128-CTR keyed by `pk_seed` (nonce 0, a 32-bit big-endian counter
//!    from 0, all ten rounds) gives `P1` (upper triangular, 74 × 74) and `P2`
//!    (74 × 45), each entry 45 bytes, one per equation;
//! 3. `P3` = the upper triangle of `Oᵀ(P1·O + P2)`, and
//!    `S` = `(P1 + P1ᵀ)·O + P2`.
//!
//! # Signatures
//!
//! A signature (`ov_sign_core`, `src/ov.c`) draws a 16-byte salt from the
//! operating system's random source, as `xrpld` does (OpenSSL's
//! `RAND_bytes`): two signatures over one message differ, and each
//! verifies. With the salt fixed ([`sign_with_salt`]) a signature is
//! deterministic, which is how the known-answer tests check it. The target is
//! SHAKE256(message ‖ salt) (45 bytes); the vinegar is SHAKE256(message ‖
//! salt ‖ seed ‖ ctr) (74 bytes) for ctr = 0, 1, …, at most 256 times, until
//! the linear system it gives is solvable.
//!
//! The message is whatever is signed, with no hashing and no context string:
//! the raw signing data of a transaction, a multi-signature, a manifest or a
//! validator list (`STX\0`, `SMT\0`, `MAN\0` and the fields), and the 32-byte
//! signing hash of a validation or a proposal (`STValidation.cpp:133-141`,
//! `RCLCxPeerPos.cpp:43-52` at `xrplf/uov` `666fc1d9d2`).
//!
//! Key generation and signing touch secret values only through arithmetic,
//! as pqov's portable code does: no table lookup and no branch depends on a
//! secret (the only visible outcome is whether a vinegar attempt gave a
//! solvable system, as in pqov). Verification handles public values only.
//!
//! ```
//! use xrpl_core::crypto::uov;
//!
//! let seed = [7u8; uov::SEED_LEN];
//! let public_key = uov::public_key(&seed)?;
//! assert_eq!(public_key.len(), uov::PUBLIC_KEY_LEN);
//! let signature = uov::sign(&seed, b"STX\0...the fields...")?;
//! assert_eq!(signature.len(), uov::SIGNATURE_LEN);
//! assert!(uov::verify(&public_key, b"STX\0...the fields...", &signature)?);
//! assert!(!uov::verify(&public_key, b"STX\0...other fields...", &signature)?);
//! # Ok::<(), xrpl_core::CoreError>(())
//! ```
//!
//! # The tests
//!
//! The port is checked byte for byte against pqov's own 100-entry NIST
//! known-answer file for OV-Ip-pkc, regenerated in full and hashed (SHA-256
//! `cf1de4ef…f592`, pqov's `SHA256SUMS`; `halcyon-xrpl-uov`'s
//! `tests/kat.rs`); against the UOV vectors of `xrpld` and xrpl.js (this
//! crate's `tests/uov.rs`); and against pqov `fac2ec1`'s reference C,
//! compiled as a test-only oracle, on random seeds, salts and messages (the
//! repository's `uov-oracle/`).

use crate::CoreError;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

#[cfg(not(feature = "std"))]
use alloc::{string::ToString, vec::Vec};

/// The length of a UOV secret seed (`LEN_SKSEED`): every part of a key comes
/// from these 32 bytes.
///
/// ```
/// assert_eq!(xrpl_core::crypto::uov::SEED_LEN, 32);
/// ```
pub const SEED_LEN: usize = xrpl_uov::SEED_LEN;

/// The length of a salt (`_SALT_BYTE`): the last 16 bytes of a signature.
///
/// ```
/// assert_eq!(xrpl_core::crypto::uov::SALT_LEN, 16);
/// ```
pub const SALT_LEN: usize = xrpl_uov::SALT_LEN;

/// The length of a compressed public key: `pk_seed` (16) ‖ `P3` (46,575),
/// pqov's `OV_PK_COMPRESSED_BYTES` (`kPublicKeyBytes`, `PQPublicKey.cpp:51-53`
/// at the 12-05 `xrplf/uov` pin).
///
/// ```
/// assert_eq!(xrpl_core::crypto::uov::PUBLIC_KEY_LEN, 46_591);
/// ```
pub const PUBLIC_KEY_LEN: usize = xrpl_uov::PUBLIC_KEY_LEN;

/// The length of a signature: `w` (119) ‖ `salt` (16), pqov's
/// `OV_SIGNATUREBYTES`. A `TxnSignature` of this length has the one-byte
/// length prefix `87`; [`verify`] refuses any other length, as `xrpld` does
/// before it calls pqov (`PQPublicKey.cpp:525, 562` at the 12-05 pin).
///
/// ```
/// assert_eq!(xrpl_core::crypto::uov::SIGNATURE_LEN, 135);
/// ```
pub const SIGNATURE_LEN: usize = xrpl_uov::SIGNATURE_LEN;

/// The length of an expanded public key, `P1` ‖ `P2` ‖ `P3` (pqov's
/// `OV_PK_UNCOMPRESSED_BYTES`): what [`verify`] computes from a public key.
///
/// ```
/// assert_eq!(xrpl_core::crypto::uov::EXPANDED_PUBLIC_KEY_LEN, 321_300);
/// ```
pub const EXPANDED_PUBLIC_KEY_LEN: usize = xrpl_uov::EXPANDED_PUBLIC_KEY_LEN;

/// The length of an expanded secret key, `sk_seed` ‖ `O` ‖ `P1` ‖ `S` (pqov's
/// `OV_SK_UNCOMPRESSED_BYTES`, the `sk` of its known-answer file).
///
/// ```
/// assert_eq!(xrpl_core::crypto::uov::EXPANDED_SECRET_KEY_LEN, 278_087);
/// ```
pub const EXPANDED_SECRET_KEY_LEN: usize = xrpl_uov::EXPANDED_SECRET_KEY_LEN;

/// The most vinegar vectors a signature tries (`MAX_ATTEMPT_VINEGAR`,
/// `src/ov.c`); the counter that tells them apart is one byte.
pub const MAX_VINEGAR_ATTEMPTS: usize = xrpl_uov::MAX_VINEGAR_ATTEMPTS;

/// A UOV secret key, expanded from its seed as `ov_sign` uses it: `O`,
/// `P1` and `S` = `(P1 + P1ᵀ)·O + P2` (pqov's `sk_t`). Wiped on drop; `Debug`
/// shows nothing of it.
///
/// Expanding costs about as much as making the public key, so a key that
/// signs many times should be expanded once and kept.
///
/// ```
/// use xrpl_core::crypto::uov::{self, SecretKey};
///
/// let seed = [3u8; uov::SEED_LEN];
/// let key = SecretKey::from_seed(&seed);
/// let signature = key.sign_with_salt(b"hello", &[0xA5; uov::SALT_LEN])?;
/// // The same bytes as signing from the seed with the same salt.
/// assert_eq!(signature, uov::sign_with_salt(&seed, b"hello", &[0xA5; uov::SALT_LEN])?);
/// assert!(uov::verify(&uov::public_key(&seed)?, b"hello", &signature)?);
/// assert!(!format!("{key:?}").contains("03"));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct SecretKey(xrpl_uov::SecretKey);

impl core::fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("uov::SecretKey([REDACTED])")
    }
}

impl SecretKey {
    /// Expand `seed` (pqov's `expand_sk`, which gives the same bytes as the
    /// secret key of `generate_keypair_pkc`).
    #[must_use]
    pub fn from_seed(seed: &[u8; SEED_LEN]) -> Self {
        Self(xrpl_uov::SecretKey::from_seed(seed))
    }

    /// The seed this key was expanded from.
    #[must_use]
    pub fn seed(&self) -> &[u8; SEED_LEN] {
        self.0.seed()
    }

    /// The key in pqov's layout (`sk_t`, [`EXPANDED_SECRET_KEY_LEN`] bytes):
    /// `sk_seed` ‖ `O` (by column) ‖ `P1` ‖ `S`, as `crypto_sign_keypair`
    /// writes it and as pqov's known-answer files hold it. In a buffer wiped
    /// on drop.
    ///
    /// ```
    /// use xrpl_core::crypto::uov::{SecretKey, EXPANDED_SECRET_KEY_LEN, SEED_LEN};
    ///
    /// let bytes = SecretKey::from_seed(&[9; SEED_LEN]).to_bytes();
    /// assert_eq!(bytes.len(), EXPANDED_SECRET_KEY_LEN);
    /// assert_eq!(bytes[..SEED_LEN], [9; SEED_LEN]);
    /// ```
    #[must_use]
    pub fn to_bytes(&self) -> Zeroizing<Vec<u8>> {
        self.0.to_bytes()
    }

    /// Sign `message` with `salt`, as `ov_sign_core` does once
    /// `randombytes` has given it `salt`: deterministic for a fixed salt.
    /// [`sign`] draws the salt from the operating system; use this one only
    /// to reproduce a known signature.
    ///
    /// # Errors
    ///
    /// [`CoreError::SigningFailed`] if no vinegar of the 256 attempts gives a
    /// solvable system (probability about 2⁻¹⁴⁸⁹ for a random key; pqov fails
    /// the same way).
    pub fn sign_with_salt(
        &self,
        message: &[u8],
        salt: &[u8; SALT_LEN],
    ) -> Result<Vec<u8>, CoreError> {
        self.0.sign_with_salt(message, salt).map_err(error)
    }
}

/// A `halcyon-xrpl-uov` error as the [`CoreError`] this module has always
/// returned: a wrong length as [`CoreError::InvalidKeyLength`], a signature
/// with no solution as [`CoreError::SigningFailed`]. Never a byte of a key.
fn error(e: xrpl_uov::Error) -> CoreError {
    match e {
        xrpl_uov::Error::InvalidLength { expected, got } => {
            CoreError::InvalidKeyLength { expected, got }
        }
        other => CoreError::SigningFailed(other.to_string()),
    }
}

/// The 32-byte UOV seed of a 16-byte XRPL family seed: SHA-512Half of the 16
/// bytes (`seedFromFamilySeed`, `PQPublicKey.cpp:609-613` at the 12-05
/// `xrplf/uov` pin; `UOVKey.cpp:564-566` at `666fc1d9d2`; xrpl.js
/// `deriveKeypair`). In a buffer wiped on drop.
///
/// ```
/// use xrpl_core::address::decode_seed;
/// use xrpl_core::crypto::uov;
///
/// // xrpld's wallet vector (UOVVectors.h:66-85 at xrplf/uov 666fc1d9d2).
/// let (entropy, _) = decode_seed("snMwVWs2hZzfDUF3p2tHZ3EgmyhFs")?;
/// assert_eq!(hex::encode_upper(&*uov::derive_seed(&entropy)),
///     "77AAED2698D56D6676323629160F4EEF21CFD9EE3D0745CC78FA291461F98278");
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[must_use]
pub fn derive_seed(entropy: &[u8; 16]) -> Zeroizing<[u8; SEED_LEN]> {
    xrpl_uov::derive_seed(entropy)
}

/// The seed and the public key of a 16-byte XRPL family seed, as `xrpld`
/// derives an account's UOV key (`generateKeyPair(KeyType::UOV, seed)`):
/// [`derive_seed`], then the public key ([`public_key`]). There is no
/// account index: the same key serves an account and a validator.
///
/// ```
/// use xrpl_core::crypto::uov;
///
/// let (seed, public_key) = uov::derive_keypair(&[1; 16]);
/// assert_eq!(seed.len(), uov::SEED_LEN);
/// assert_eq!(public_key, uov::public_key(&seed[..])?);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[must_use]
pub fn derive_keypair(entropy: &[u8; 16]) -> (Zeroizing<Vec<u8>>, Vec<u8>) {
    let (seed, public_key) = xrpl_uov::keypair_from_xrpl_seed(entropy);
    (Zeroizing::new(seed.to_vec()), public_key)
}

/// The compressed public key (46,591 bytes) of a 32-byte seed
/// (`generate_keypair_pkc`'s `cpk_t`).
///
/// ```
/// use xrpl_core::crypto::uov;
///
/// // xrpld's first UOV vector: SHA-256 of the key form F0 01 ‖ public key.
/// let public_key = uov::public_key(&hex::decode(
///     "000102030405060708090A0B0C0D0E0F101112131415161718191A1B1C1D1E1F")?)?;
/// let mut form = vec![0xF0, 0x01];
/// form.extend_from_slice(&public_key);
/// use sha2::Digest;
/// assert_eq!(hex::encode_upper(sha2::Sha256::digest(&form)),
///     "4DCE7B4290E90E8CABC66177870BC0C509864F8476E49474EE548A57A9322234");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] unless `seed` is 32 bytes.
pub fn public_key(seed: &[u8]) -> Result<Vec<u8>, CoreError> {
    xrpl_uov::public_key(seed).map_err(error)
}

/// The public key and the expanded secret key of a 32-byte seed, from one
/// expansion (`generate_keypair_pkc`): cheaper than [`public_key`] and
/// [`SecretKey::from_seed`] apart.
///
/// ```
/// use xrpl_core::crypto::uov;
///
/// let seed = [4u8; uov::SEED_LEN];
/// let (public_key, secret) = uov::keypair(&seed);
/// assert_eq!(public_key, uov::public_key(&seed)?);
/// assert_eq!(*secret.to_bytes(), *uov::SecretKey::from_seed(&seed).to_bytes());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[must_use]
pub fn keypair(seed: &[u8; SEED_LEN]) -> (Vec<u8>, SecretKey) {
    let (public_key, secret) = xrpl_uov::keypair(seed);
    (public_key, SecretKey(secret))
}

/// Sign `message` with the key of a 32-byte seed and a fresh 16-byte salt
/// from the operating system's random source, as `xrpld` signs (pqov's
/// `randombytes` is OpenSSL's `RAND_bytes` there). Two signatures over one
/// message differ; each verifies. Expands the key each time
/// ([`SecretKey`] keeps it).
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] unless `seed` is 32 bytes; as
/// [`SecretKey::sign_with_salt`].
#[cfg(feature = "std")]
pub fn sign(seed: &[u8], message: &[u8]) -> Result<Vec<u8>, CoreError> {
    let mut salt = [0u8; SALT_LEN];
    super::signing::fill_random(&mut salt);
    sign_with_salt(seed, message, &salt)
}

/// Sign `message` with the key of a 32-byte seed and the given `salt`:
/// deterministic, as pqov's `ov_sign` once `randombytes` has given it the
/// salt. For known-answer tests; to sign, use [`sign`].
///
/// ```
/// use xrpl_core::crypto::uov;
///
/// // xrpld's first UOV vector (UOV.cpp:53-96 at xrplf/alphanet-uov-falcon 8b755aec22).
/// let seed = hex::decode("000102030405060708090A0B0C0D0E0F101112131415161718191A1B1C1D1E1F")?;
/// let salt = [0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0xA7,
///             0xA8, 0xA9, 0xAA, 0xAB, 0xAC, 0xAD, 0xAE, 0xAF];
/// let signature = uov::sign_with_salt(&seed, b"xrpld uov test vector message 0.", &salt)?;
/// assert!(hex::encode_upper(&signature).starts_with("59499B80EE9FBB1E322E5AD748CCF39F"));
/// assert!(signature.ends_with(&salt));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// As [`sign`].
pub fn sign_with_salt(
    seed: &[u8],
    message: &[u8],
    salt: &[u8; SALT_LEN],
) -> Result<Vec<u8>, CoreError> {
    xrpl_uov::sign_with_salt(seed, message, salt).map_err(error)
}

/// Whether `signature` is a signature by `public_key` (46,591 bytes) over
/// `message` (`ov_expand_and_verify`, `src/ov.c`): `P1` and `P2` are expanded
/// from the key's seed and the public map, evaluated at `w`, must equal
/// SHAKE256(message ‖ salt). A signature that is not exactly 135 bytes is
/// `Ok(false)`, unread. Every value here is public.
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] unless `public_key` is 46,591 bytes.
pub fn verify(public_key: &[u8], message: &[u8], signature: &[u8]) -> Result<bool, CoreError> {
    xrpl_uov::verify(public_key, message, signature).map_err(error)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    /// The constants are the crate's, and the crate's errors become the
    /// errors this module returned before it moved there.
    #[test]
    fn the_crate_behind_it() {
        assert_eq!(
            (SEED_LEN, SALT_LEN, PUBLIC_KEY_LEN, SIGNATURE_LEN),
            (32, 16, 46_591, 135)
        );
        assert_eq!(
            (
                EXPANDED_PUBLIC_KEY_LEN,
                EXPANDED_SECRET_KEY_LEN,
                MAX_VINEGAR_ATTEMPTS
            ),
            (321_300, 278_087, 256)
        );
        assert!(matches!(
            public_key(&[0; 31]),
            Err(CoreError::InvalidKeyLength {
                expected: 32,
                got: 31
            })
        ));
        assert!(matches!(
            verify(&[0; 7], b"m", &[0; SIGNATURE_LEN]),
            Err(CoreError::InvalidKeyLength {
                expected: PUBLIC_KEY_LEN,
                got: 7
            })
        ));
        assert!(matches!(
            error(xrpl_uov::Error::NoSolution),
            CoreError::SigningFailed(m) if m == "UOV signing found no solvable system in 256 vinegar attempts"
        ));
        let seed = [1u8; SEED_LEN];
        let signature = sign_with_salt(&seed, b"m", &[2; SALT_LEN]).unwrap();
        assert_eq!(
            signature,
            xrpl_uov::sign_with_salt(&seed, b"m", &[2; SALT_LEN]).unwrap()
        );
        assert!(verify(&public_key(&seed).unwrap(), b"m", &signature).unwrap());
        assert_eq!(
            format!("{:?}", SecretKey::from_seed(&seed)),
            "uov::SecretKey([REDACTED])"
        );
    }

    #[cfg(feature = "std")]
    #[test]
    fn signing_draws_a_fresh_salt() {
        let seed = [5u8; SEED_LEN];
        let (one, two) = (sign(&seed, b"m").unwrap(), sign(&seed, b"m").unwrap());
        assert_ne!(one, two);
        let key = public_key(&seed).unwrap();
        assert!(verify(&key, b"m", &one).unwrap() && verify(&key, b"m", &two).unwrap());
    }
}
