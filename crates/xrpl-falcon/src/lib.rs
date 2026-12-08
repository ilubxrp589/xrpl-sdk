//! Falcon-512 exactly as the XRP Ledger's `xrpld` uses it: the key type
//! `falcon` of XRPLF's `xrplf/falcon` branch of `rippled` (@`f8b9b53bea`)
//! and of the AlphaNet test network (build `3d9b1abff8`, branch
//! `xrplf/alphanet-uov-falcon` @`8b755aec22`), whose bytes are the same.
//!
//! This crate compiles the very C code `xrpld` compiles: the nine files of
//! PQClean's `falcon-padded-512` "clean" implementation from liboqs 0.16.0
//! (`src/sig/falcon/pqclean_falcon-padded-512_clean` at
//! `5a1a854b0dc9f2141bdc771c555ee60c37950183`, unchanged; see
//! `vendor/README.md`), with a port of `xrpld`'s two key functions
//! (`src/libxrpl/protocol/detail/falcon_keys.c`). SHAKE256 and the random
//! source the C code calls are supplied from Rust. So a seed gives `xrpld`'s
//! key byte for byte, and signatures are `xrpld`'s format by construction.
//! `halcyon-xrpl-core` builds its `KeyType::Falcon` on it (its `falcon`
//! feature); most users want that crate, not this one.
//!
//! # Which Falcon
//!
//! Round-3 Falcon-512 (NIST level I; `logn` = 9, n = 512, q = 12289) as
//! submitted to NIST (specification 1.2, PQClean spec-version 20211101),
//! **not** FN-DSA (draft FIPS 206, whose message hash and key formats
//! differ). Concretely:
//!
//! - The message is hashed as `HashToPoint(SHAKE256(nonce ‖ M))`: the
//!   40-byte nonce, then the message, nothing else; no public-key hash, no
//!   context string, no pre-hash. The point is read from the SHAKE256 output
//!   as big-endian 16-bit words, each kept if below 61445 and reduced mod q
//!   (`common.c`, `hash_to_point_ct`; `pqclean.c:181-186, 269-274`).
//! - Signing is randomized: each signature draws a fresh 40-byte nonce and
//!   then a fresh 48-byte seed for its Gaussian sampler, in that order
//!   (`pqclean.c:176, 191`). If the compressed signature does not fit, it
//!   tries again with the same nonce and the same sampler stream
//!   (`pqclean.c:200-208`). Two signatures of one message differ, so the IDs
//!   of two signings of one transaction differ.
//!
//! # The bytes
//!
//! | | Bytes | Layout |
//! |---|---|---|
//! | Public key | [`PUBLIC_KEY_LEN`] = 897 | `0x09` (`0x00` + logn) ‖ `modq_encode(h)`: 512 coefficients × 14 bits |
//! | Secret key | [`SECRET_KEY_LEN`] = 1281 | `0x59` (`0x50` + logn) ‖ f (512 × 6 bits, 384 B) ‖ g (384 B) ‖ F (512 × 8 bits, 512 B); G is recomputed |
//! | Signature | [`SIGNATURE_LEN`] = 666 | `0x39` (`0x30` + logn) ‖ nonce (40 B) ‖ `comp_encode(s2)` ‖ zero bytes up to 666 |
//!
//! (`pqclean.c:15-37`; `api.h`; the same in `xrpld`'s `falcon.h` and its
//! key table row, `key_algorithms.macro:54-64` of `xrplf/falcon`.)
//!
//! # One encoding per signature
//!
//! [`verify`] takes a signature only if it is exactly 666 bytes, as `xrpld`
//! does on every verify (`verifyFalcon`, `FalconAlgorithm.cpp:51-61` of
//! `xrplf/falcon`; `PublicKey.cpp:354-364` of AlphaNet's build). PQClean's
//! own verifier also takes the *unpadded* compressed form of the same
//! signature; `xrpld` refuses it because "a second encoding would let anyone
//! change a transaction's ID" (`FalconAlgorithm.cpp:51-53`; its test
//! `Falcon.cpp:305-336`). Within 666 bytes the decoding is canonical:
//!
//! - every padding byte after the compressed `s2` must be zero
//!   (`pqclean.c:254-260`);
//! - `comp_decode` refuses "-0" (a sign bit over a zero value), a value above
//!   2047 and any nonzero unused bit in the last byte it reads
//!   (`codec.c:438-465`);
//! - a public key must start `0x09` and `modq_decode` refuses a coefficient
//!   of 12289 or more and nonzero trailing bits (`codec.c:100-110`).
//!
//! So a (nonce, `s2`) pair has exactly one 666-byte encoding.
//!
//! # Keys from a seed
//!
//! `xrpld` derives a Falcon key from an XRPL seed (16 bytes, an ordinary
//! `s…` family seed) in two SHAKE256 stages (`generateSecretKey`,
//! `SecretKey.cpp:349-396` of `xrplf/falcon`; `falcon_keys.c:50-90`):
//!
//! 1. `input` = ASCII `"XRPL Falcon-512 key"` (19 bytes,
//!    [`XRPL_SEED_DOMAIN`]) ‖ the 16 seed bytes: 35 bytes, no length, no NUL;
//! 2. `seed48` = the first 48 bytes of SHAKE256(`input`);
//! 3. PQClean's `crypto_sign_keypair` with `seed48` where it would draw 48
//!    bytes from `randombytes`: key generation reads the stream
//!    SHAKE256(`seed48`) (`pqclean.c:57-62`).
//!
//! [`keypair_from_xrpl_seed`] does all three; [`keypair_from_seed`] takes
//! `input` as it is (xrpld's `xrpl_falcon_keypair_from_seed`), and
//! [`keypair_from_keygen_seed`] runs PQClean's own `crypto_sign_keypair` on a
//! given `seed48`. Before XRPLF's commit `f8b9b53` (6 December 2026) the
//! derivation had no 48-byte stage, and gave other keys.
//!
//! ```
//! use sha2::{Digest, Sha512};
//!
//! // rippled's seeded known answer (Falcon.cpp:166-190): seed 00 01 .. 0F.
//! let seed: [u8; 16] = core::array::from_fn(|i| i as u8);
//! let (secret, public) = xrpl_falcon::keypair_from_xrpl_seed(&seed)?;
//! assert_eq!((public.len(), public[0]), (897, 0x09));
//! assert_eq!((secret.len(), secret[0]), (1281, 0x59));
//! let half = &Sha512::digest(public)[..32];
//! assert_eq!(
//!     hex::encode_upper(half),
//!     "0415C929CDCA57C24F0B33C35A9B21D51EB7F524C196ED2457DA2475C823A0DE",
//! );
//! # Ok::<(), xrpl_falcon::Error>(())
//! ```
//!
//! # Randomness
//!
//! The C code draws its random bytes from `randombytes`, which here hands
//! out, in order, the bytes the Rust caller injected for that one call: the
//! 40-byte nonce and 48-byte sampler seed given to [`sign`], or the 48-byte
//! seed given to [`keypair_from_keygen_seed`]. Nothing else is ever drawn;
//! a call that asked for other bytes, or left some unread, fails with
//! [`Error::RandomStream`] and its output is discarded. The injected bytes
//! sit in a thread-local buffer for the length of the call and are wiped.
//! This crate has no random source of its own: the caller draws from the
//! operating system (`halcyon-xrpl-core` does, for every signature) or, for
//! a test vector, gives the bytes.
//!
//! # Floating point
//!
//! The "clean" code emulates IEEE-754 binary64 with integer arithmetic
//! (`fpr.h`), so key generation and signing give the same bytes on every
//! CPU and under every rounding mode; verification uses no floating point.
//! `xrpld` builds only this set for the same reason (`liboqs.cmake:27-31`).
//!
//! # Linking
//!
//! The PQClean functions keep their names (`PQCLEAN_FALCONPADDED512_CLEAN_*`),
//! so a program cannot also link another copy of PQClean's falcon-padded-512
//! clean code (for example `pqcrypto-falcon`, or `oqs-sys` with Falcon). The
//! shims and the key functions carry a `halcyon_xrpl_falcon_` prefix and
//! clash with nothing. The C code keeps no global state and is safe to call
//! from many threads at once.
//!
//! # Licences
//!
//! The Rust code is Apache-2.0 (with the SDK's NOTICE). The vendored Falcon
//! code is MIT, "Copyright (c) 2017-2019 Falcon Project", written by Thomas
//! Pornin (`vendor/pqclean_falcon-padded-512_clean/LICENSE`, which also
//! records the Falcon team's patent statement). The port of `xrpld`'s key
//! functions is ISC, "the XRP Ledger developers" (`csrc/LICENSE-ISC`).

use core::cell::RefCell;
use core::ffi::{c_int, c_void};
use core::fmt;
use zeroize::Zeroizing;

/// The length of a Falcon-512 public key: 897 bytes, the header `0x09` and
/// `h` (512 coefficients mod 12289, 14 bits each). On the XRP Ledger the
/// key travels as it is, with no prefix (`SigningPubKey`, VL prefix
/// `C3 C0`); `xrpld` recognises it by this length and that first byte
/// (`keyAlgorithmOf`, `KeyAlgorithm.cpp:31-42` of `xrplf/falcon`).
pub const PUBLIC_KEY_LEN: usize = 897;

/// The length of a Falcon-512 secret key: 1281 bytes, the header `0x59`, f
/// and g (6 bits a coefficient) and F (8 bits a coefficient).
pub const SECRET_KEY_LEN: usize = 1281;

/// The length of a padded Falcon-512 signature: exactly 666 bytes, the
/// header `0x39`, the 40-byte nonce and the compressed `s2` padded with zero
/// bytes (`TxnSignature` VL prefix `C2 D9`).
pub const SIGNATURE_LEN: usize = 666;

/// The first byte of every Falcon-512 public key: `0x00` + logn (9).
pub const PUBLIC_KEY_HEADER: u8 = 0x09;

/// The first byte of every Falcon-512 secret key: `0x50` + logn (9).
pub const SECRET_KEY_HEADER: u8 = 0x59;

/// The first byte of every padded Falcon-512 signature: `0x30` + logn (9).
pub const SIGNATURE_HEADER: u8 = 0x39;

/// The length of a signature's nonce, the first random bytes signing draws.
pub const NONCE_LEN: usize = 40;

/// The length of the seed of a signature's Gaussian sampler, the second
/// random bytes signing draws.
pub const SAMPLER_SEED_LEN: usize = 48;

/// The length of the seed PQClean's key generation draws (`seed48`).
pub const KEYGEN_SEED_LEN: usize = 48;

/// The domain `xrpld` puts before a 16-byte XRPL seed when it derives a
/// Falcon key: ASCII `"XRPL Falcon-512 key"`, 19 bytes, absorbed by SHAKE256
/// with no length and no terminator (`kFalconSeedDomain`, `SecretKey.cpp`
/// of `xrplf/falcon`).
pub const XRPL_SEED_DOMAIN: &[u8; 19] = b"XRPL Falcon-512 key";

/// What went wrong. No variant carries a byte of a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A key or seed of the wrong length.
    InvalidLength {
        /// The length the function takes.
        expected: usize,
        /// The length it was given.
        got: usize,
    },
    /// Not a Falcon-512 secret key: its first byte is not `0x59`, f, g or F
    /// does not decode, the G that completes it has a coefficient outside
    /// −127..=127, or f is not invertible mod q.
    MalformedSecretKey,
    /// Key generation gave a key that does not encode. PQClean's key
    /// generation only returns keys that do; this is never expected.
    KeyGeneration,
    /// Signing gave something other than a 666-byte signature starting
    /// `0x39` (`xrpld` calls this a logic error, `FalconAlgorithm.cpp:46-47`).
    /// The padded signer always writes exactly that; never expected.
    SignatureEncoding,
    /// The C code drew random bytes other than the ones injected for the
    /// call (another size, more draws, or fewer), or was entered again from
    /// within a call. Its output was discarded. The vendored code never does
    /// this; it would mean the C code is not the code this crate pins.
    RandomStream,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidLength { expected, got } => {
                write!(f, "Falcon-512: expected {expected} bytes, got {got}")
            }
            Error::MalformedSecretKey => f.write_str("not a Falcon-512 secret key"),
            Error::KeyGeneration => f.write_str("Falcon-512 key generation failed to encode a key"),
            Error::SignatureEncoding => {
                f.write_str("Falcon-512 signing did not give a 666-byte padded signature")
            }
            Error::RandomStream => f.write_str(
                "the Falcon-512 code drew random bytes other than the ones given for the call",
            ),
        }
    }
}

impl std::error::Error for Error {}

/// A secret key, wiped on drop, and its public key.
pub type Keypair = (Zeroizing<[u8; SECRET_KEY_LEN]>, [u8; PUBLIC_KEY_LEN]);

/// `xrpld`'s seeded key generation for a 16-byte XRPL seed
/// (`generateSecretKey(KeyType::Falcon, seed)` and `generateKeyPair`,
/// `SecretKey.cpp:349-396, 434-449` of `xrplf/falcon`): SHAKE256 of
/// [`XRPL_SEED_DOMAIN`] ‖ `seed` gives the 48-byte keygen seed, from which
/// PQClean's key generation runs. There is no account index: the same key
/// serves an account and a node.
///
/// # Errors
///
/// [`Error::KeyGeneration`] if the key does not encode, which PQClean's key
/// generation never lets happen; [`Error::RandomStream`] if the C code drew
/// random bytes, which seeded key generation never does.
pub fn keypair_from_xrpl_seed(seed: &[u8; 16]) -> Result<Keypair, Error> {
    let mut input = Zeroizing::new([0u8; 35]);
    for (out, byte) in input
        .iter_mut()
        .zip(XRPL_SEED_DOMAIN.iter().chain(seed.iter()))
    {
        *out = *byte;
    }
    keypair_from_seed(input.as_slice())
}

/// `xrpld`'s `xrpl_falcon_keypair_from_seed` (`falcon_keys.c:50-90` of
/// `xrplf/falcon`): the first 48 bytes of SHAKE256(`seed`) are the keygen
/// seed, and PQClean's key generation runs on the stream SHAKE256 of those
/// 48 bytes, exactly as `crypto_sign_keypair` runs on the 48 bytes it draws.
/// `seed` is taken as it is; for an XRPL seed, see
/// [`keypair_from_xrpl_seed`], which puts the domain in front.
///
/// ```
/// use xrpl_falcon::{keypair_from_keygen_seed, keypair_from_seed, XRPL_SEED_DOMAIN};
///
/// let mut input = XRPL_SEED_DOMAIN.to_vec();
/// input.extend(0u8..16);
/// let (secret, public) = keypair_from_seed(&input)?;
/// // The first 48 bytes of SHAKE256(input), as rippled's Falcon.cpp:166-173 pins them.
/// let seed48: [u8; 48] = hex::decode(
///     "68DC67934BD02718BCEC8544A58FD3D36F39365C7BB5BBAD77067E5B4ED129F0\
///      2227E83337617C3488F6131F42198D57",
/// ).unwrap().try_into().unwrap();
/// let (secret2, public2) = keypair_from_keygen_seed(&seed48)?;
/// assert_eq!((*secret, public), (*secret2, public2));
/// # Ok::<(), xrpl_falcon::Error>(())
/// ```
///
/// # Errors
///
/// As [`keypair_from_xrpl_seed`]: neither happens.
pub fn keypair_from_seed(seed: &[u8]) -> Result<Keypair, Error> {
    let mut secret = Zeroizing::new([0u8; SECRET_KEY_LEN]);
    let mut public = [0u8; PUBLIC_KEY_LEN];
    let (rc, exact) = with_stream(&[], || {
        // SAFETY: `public` and `secret` are writable buffers of exactly the
        // sizes the function writes (XRPL_FALCON_PUBLIC_KEY_BYTES and
        // XRPL_FALCON_SECRET_KEY_BYTES); `seed` is readable for `seed.len()`
        // bytes. The C code keeps no pointer after it returns.
        unsafe {
            ffi::halcyon_xrpl_falcon_keypair_from_seed(
                public.as_mut_ptr(),
                secret.as_mut_ptr(),
                seed.as_ptr(),
                seed.len(),
            )
        }
    })?;
    if rc != 0 {
        return Err(Error::KeyGeneration);
    }
    if !exact {
        return Err(Error::RandomStream);
    }
    Ok((secret, public))
}

/// PQClean's own `crypto_sign_keypair` with `seed48` as the 48 bytes it
/// draws from `randombytes` (`pqclean.c:41-106`): key generation runs on the
/// stream SHAKE256(`seed48`). This is how the NIST known-answer files make
/// their keys, and [`keypair_from_seed`] gives the same key for the
/// `seed48` it computes.
///
/// # Errors
///
/// [`Error::KeyGeneration`] if the key does not encode (never);
/// [`Error::RandomStream`] if the C code drew other bytes (never).
pub fn keypair_from_keygen_seed(seed48: &[u8; KEYGEN_SEED_LEN]) -> Result<Keypair, Error> {
    let mut secret = Zeroizing::new([0u8; SECRET_KEY_LEN]);
    let mut public = [0u8; PUBLIC_KEY_LEN];
    let (rc, exact) = with_stream(&[seed48.as_slice()], || {
        // SAFETY: `public` and `secret` are writable buffers of exactly the
        // sizes crypto_sign_keypair writes (CRYPTO_PUBLICKEYBYTES and
        // CRYPTO_SECRETKEYBYTES, api.h).
        unsafe {
            ffi::PQCLEAN_FALCONPADDED512_CLEAN_crypto_sign_keypair(
                public.as_mut_ptr(),
                secret.as_mut_ptr(),
            )
        }
    })?;
    if rc != 0 {
        return Err(Error::KeyGeneration);
    }
    if !exact {
        return Err(Error::RandomStream);
    }
    Ok((secret, public))
}

/// The 897-byte public key of a 1281-byte secret key, as `xrpld`'s
/// `derivePublicKey(KeyType::Falcon, sk)` computes it
/// (`xrpl_falcon_public_from_secret`, `falcon_keys.c:92-152`): the key must
/// decode completely (header `0x59`, then f, g and F with no coefficient
/// out of range), the G that `f·G − g·F = q` gives mod q must have every
/// coefficient in −127..=127, and f must be invertible mod q so that
/// `h = g/f mod q` exists. As in `xrpld`, the equation is not checked over
/// the integers.
///
/// ```
/// let (secret, public) = xrpl_falcon::keypair_from_xrpl_seed(&[7; 16])?;
/// assert_eq!(xrpl_falcon::public_key(&*secret)?, public);
/// let mut damaged = *secret;
/// damaged[0] = 0x58; // the header
/// assert_eq!(xrpl_falcon::public_key(&damaged), Err(xrpl_falcon::Error::MalformedSecretKey));
/// # Ok::<(), xrpl_falcon::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::InvalidLength`] if `secret_key` is not 1281 bytes;
/// [`Error::MalformedSecretKey`] if it is not a Falcon-512 secret key.
pub fn public_key(secret_key: &[u8]) -> Result<[u8; PUBLIC_KEY_LEN], Error> {
    let secret_key = secret_key_bytes(secret_key)?;
    let mut public = [0u8; PUBLIC_KEY_LEN];
    let (rc, exact) = with_stream(&[], || {
        // SAFETY: `public` is writable for XRPL_FALCON_PUBLIC_KEY_BYTES and
        // `secret_key` readable for XRPL_FALCON_SECRET_KEY_BYTES, the sizes
        // the function uses.
        unsafe {
            ffi::halcyon_xrpl_falcon_public_from_secret(public.as_mut_ptr(), secret_key.as_ptr())
        }
    })?;
    if rc != 0 {
        return Err(Error::MalformedSecretKey);
    }
    if !exact {
        return Err(Error::RandomStream);
    }
    Ok(public)
}

/// Sign `message` with a 1281-byte secret key: PQClean's
/// `crypto_sign_signature`, as `xrpld`'s `signFalcon` calls it
/// (`FalconAlgorithm.cpp:34-49` of `xrplf/falcon`), with `nonce` and
/// `sampler_seed` as the 40 and then 48 bytes it draws. Returns the padded
/// 666-byte signature.
///
/// **The two random inputs must be fresh from a cryptographic random source
/// for every signature.** Signing two different messages with the same
/// `sampler_seed` under one key reuses the sampler's randomness and can
/// leak the key. `halcyon-xrpl-core`'s `falcon::sign` draws them from the
/// operating system; give fixed bytes only to reproduce a test vector.
///
/// The message is signed as it is (`SHAKE256(nonce ‖ message)`). An XRP
/// Ledger transaction, multi-signature, `Batch` signature, manifest,
/// validator list or payment channel claim is signed over its raw signing
/// data (`STX\0` and the fields, for example); a validation, a proposal and
/// the peer handshake sign their 32-byte digest as the message.
///
/// ```
/// let (secret, public) = xrpl_falcon::keypair_from_xrpl_seed(&[1; 16])?;
/// let signature = xrpl_falcon::sign(&*secret, b"STX\0...", &[2; 40], &[3; 48])?;
/// assert_eq!((signature.len(), signature[0]), (666, 0x39));
/// assert_eq!(signature[1..41], [2; 40]); // the nonce travels in the signature
/// assert!(xrpl_falcon::verify(&public, b"STX\0...", &signature));
/// // The same inputs give the same signature.
/// assert_eq!(xrpl_falcon::sign(&*secret, b"STX\0...", &[2; 40], &[3; 48])?, signature);
/// # Ok::<(), xrpl_falcon::Error>(())
/// ```
///
/// # Errors
///
/// [`Error::InvalidLength`] if `secret_key` is not 1281 bytes;
/// [`Error::MalformedSecretKey`] if it does not decode (`do_sign` refuses it
/// before it draws anything, `pqclean.c:141-171`); [`Error::RandomStream`]
/// if the C code drew other bytes (never).
pub fn sign(
    secret_key: &[u8],
    message: &[u8],
    nonce: &[u8; NONCE_LEN],
    sampler_seed: &[u8; SAMPLER_SEED_LEN],
) -> Result<[u8; SIGNATURE_LEN], Error> {
    let secret_key = secret_key_bytes(secret_key)?;
    let mut signature = [0u8; SIGNATURE_LEN];
    let mut written = 0usize;
    let (rc, exact) = with_stream(&[nonce.as_slice(), sampler_seed.as_slice()], || {
        // SAFETY: `signature` is writable for CRYPTO_BYTES (666), the most
        // crypto_sign_signature writes; `written` is a valid size_t;
        // `message` is readable for `message.len()` bytes and `secret_key`
        // for CRYPTO_SECRETKEYBYTES. The buffers do not overlap.
        unsafe {
            ffi::PQCLEAN_FALCONPADDED512_CLEAN_crypto_sign_signature(
                signature.as_mut_ptr(),
                &mut written,
                message.as_ptr(),
                message.len(),
                secret_key.as_ptr(),
            )
        }
    })?;
    // A malformed key is refused before anything is drawn, so this comes
    // before the stream check.
    if rc != 0 {
        return Err(Error::MalformedSecretKey);
    }
    if !exact {
        return Err(Error::RandomStream);
    }
    if written != SIGNATURE_LEN || signature.first() != Some(&SIGNATURE_HEADER) {
        return Err(Error::SignatureEncoding);
    }
    Ok(signature)
}

/// Whether `signature` is `public_key`'s Falcon-512 signature over
/// `message`, as `xrpld`'s `verifyFalcon` decides it
/// (`FalconAlgorithm.cpp:51-61` of `xrplf/falcon`): the signature must be
/// exactly [`SIGNATURE_LEN`] (666) bytes, and then PQClean's
/// `crypto_sign_verify` must accept it. Never panics, whatever the bytes.
///
/// `false` for a public key that is not 897 bytes starting `0x09` or has a
/// coefficient of 12289 or more; for a signature of any other length
/// (PQClean alone would take the unpadded compressed form too); for a
/// header other than `0x39`, nonzero padding, or a non-canonical `s2` ("-0",
/// a value above 2047, nonzero unused bits); and for a signature that is
/// well-formed but wrong.
///
/// ```
/// let (secret, public) = xrpl_falcon::keypair_from_xrpl_seed(&[4; 16])?;
/// let signature = xrpl_falcon::sign(&*secret, b"pay 10 XRP", &[5; 40], &[6; 48])?;
/// assert!(xrpl_falcon::verify(&public, b"pay 10 XRP", &signature));
/// assert!(!xrpl_falcon::verify(&public, b"pay 99 XRP", &signature));
/// assert!(!xrpl_falcon::verify(&public, b"pay 10 XRP", &signature[..665]));
/// let mut padded = signature.to_vec();
/// padded.push(0);
/// assert!(!xrpl_falcon::verify(&public, b"pay 10 XRP", &padded));
/// # Ok::<(), xrpl_falcon::Error>(())
/// ```
#[must_use]
pub fn verify(public_key: &[u8], message: &[u8], signature: &[u8]) -> bool {
    signature.len() == SIGNATURE_LEN && verify_any_length(public_key, message, signature)
}

/// PQClean's `crypto_sign_verify` on its own, without the exact-666 rule.
fn verify_any_length(public_key: &[u8], message: &[u8], signature: &[u8]) -> bool {
    if public_key.len() != PUBLIC_KEY_LEN || public_key.first() != Some(&PUBLIC_KEY_HEADER) {
        return false;
    }
    let outcome = with_stream(&[], || {
        // SAFETY: `signature` is readable for `signature.len()` bytes,
        // `message` for `message.len()`, and `public_key` for
        // CRYPTO_PUBLICKEYBYTES (897, checked above). crypto_sign_verify
        // reads no further: it checks `siglen` before reading the header and
        // nonce, and comp_decode stops at `siglen`.
        unsafe {
            ffi::PQCLEAN_FALCONPADDED512_CLEAN_crypto_sign_verify(
                signature.as_ptr(),
                signature.len(),
                message.as_ptr(),
                message.len(),
                public_key.as_ptr(),
            )
        }
    });
    matches!(outcome, Ok((0, true)))
}

/// Not part of the API: what the tests need to show where `xrpld`'s rule
/// and PQClean's own verifier differ. Hidden from the documentation and
/// outside the SemVer promise.
#[doc(hidden)]
pub mod test_support {
    /// PQClean's `crypto_sign_verify` without the exact-666 rule: it also
    /// accepts the unpadded compressed form of a signature, which `xrpld`
    /// (and [`verify`](super::verify)) refuse.
    #[must_use]
    pub fn pqclean_verify(public_key: &[u8], message: &[u8], signature: &[u8]) -> bool {
        super::verify_any_length(public_key, message, signature)
    }
}

/// `secret_key` as the 1281 bytes the C code reads.
fn secret_key_bytes(secret_key: &[u8]) -> Result<&[u8; SECRET_KEY_LEN], Error> {
    secret_key.try_into().map_err(|_| Error::InvalidLength {
        expected: SECRET_KEY_LEN,
        got: secret_key.len(),
    })
}

/// The random bytes injected for one call into the C code: each draw it
/// must make, in order, and how far it got.
struct Stream {
    draws: Vec<Zeroizing<Vec<u8>>>,
    next: usize,
    ok: bool,
}

thread_local! {
    /// The stream of the call in progress on this thread, if any.
    static STREAM: RefCell<Option<Stream>> = const { RefCell::new(None) };
}

/// Run `call` (one call into the C code) with `draws` as the random bytes
/// it may draw, in that order. Returns the C function's return code, and
/// whether it drew exactly those bytes, in those sizes, all of them.
///
/// # Errors
///
/// [`Error::RandomStream`], without calling, if a call is already in
/// progress on this thread: that would mean the C code called back into
/// this crate, which it never does, and the two streams must not mix.
fn with_stream(draws: &[&[u8]], call: impl FnOnce() -> c_int) -> Result<(c_int, bool), Error> {
    /// Clears the stream when the call ends, however it ends (dropping it
    /// wipes any bytes left in it).
    struct Clear;
    impl Drop for Clear {
        fn drop(&mut self) {
            let _ = STREAM.try_with(|cell| cell.try_borrow_mut().map(|mut s| s.take()));
        }
    }

    let stream = Stream {
        draws: draws
            .iter()
            .map(|draw| Zeroizing::new(draw.to_vec()))
            .collect(),
        next: 0,
        ok: true,
    };
    let installed = STREAM
        .try_with(|cell| match cell.try_borrow_mut() {
            Ok(mut slot) if slot.is_none() => {
                *slot = Some(stream);
                true
            }
            _ => false,
        })
        .unwrap_or(false);
    if !installed {
        return Err(Error::RandomStream);
    }
    let clear = Clear;
    let rc = call();
    let finished = STREAM
        .try_with(|cell| cell.try_borrow_mut().ok().and_then(|mut s| s.take()))
        .ok()
        .flatten();
    drop(clear);
    let exact = finished.is_some_and(|stream| stream.ok && stream.next == stream.draws.len());
    Ok((rc, exact))
}

/// The C functions this crate calls.
mod ffi {
    use core::ffi::c_int;

    unsafe extern "C" {
        /// `api.h`: a key pair from 48 bytes of `randombytes`.
        pub(crate) fn PQCLEAN_FALCONPADDED512_CLEAN_crypto_sign_keypair(
            pk: *mut u8,
            sk: *mut u8,
        ) -> c_int;

        /// `api.h`: a padded signature (666 bytes) with 40 + 48 bytes of
        /// `randombytes`.
        pub(crate) fn PQCLEAN_FALCONPADDED512_CLEAN_crypto_sign_signature(
            sig: *mut u8,
            siglen: *mut usize,
            m: *const u8,
            mlen: usize,
            sk: *const u8,
        ) -> c_int;

        /// `api.h`: 0 if the signature verifies.
        pub(crate) fn PQCLEAN_FALCONPADDED512_CLEAN_crypto_sign_verify(
            sig: *const u8,
            siglen: usize,
            m: *const u8,
            mlen: usize,
            pk: *const u8,
        ) -> c_int;

        /// `csrc/xrpl_falcon_keys.h`: xrpld's seeded key generation.
        pub(crate) fn halcyon_xrpl_falcon_keypair_from_seed(
            pk: *mut u8,
            sk: *mut u8,
            seed: *const u8,
            seed_len: usize,
        ) -> c_int;

        /// `csrc/xrpl_falcon_keys.h`: xrpld's public key of a secret key.
        pub(crate) fn halcyon_xrpl_falcon_public_from_secret(pk: *mut u8, sk: *const u8) -> c_int;
    }
}

/// The functions the C code calls: SHAKE256 (`csrc/shims/fips202.h`) and
/// `randombytes` (`csrc/shims/randombytes.h`).
///
/// None of them can return an error to the C code (PQClean's API has no way
/// to report one), so a broken invariant (a null context, absorbing after
/// finalizing) aborts the process, as `xrpld`'s OpenSSL shim does when
/// OpenSSL fails (`fips202.c:9-17` of its shims). The vendored code never
/// breaks them.
mod shims {
    use super::{c_void, STREAM};
    use shake::{ExtendableOutput, Shake256, Shake256Reader, Update, XofReader};

    /// `shake256incctx` (`csrc/shims/fips202.h`): one pointer, to a
    /// [`Sponge`] this module owns.
    #[repr(C)]
    #[derive(Debug)]
    pub struct Shake256IncCtx {
        pub(crate) ctx: *mut c_void,
    }

    /// A SHAKE256 context: absorbing until finalized, then squeezing.
    enum Sponge {
        Absorbing(Shake256),
        Squeezing(Shake256Reader),
    }

    /// The sponge of an initialized context; aborts on a null one.
    ///
    /// # Safety
    ///
    /// `state` must be null or point to a context
    /// [`halcyon_xrpl_falcon_shake256_inc_init`] set up and that has not
    /// been released, with no other reference to its sponge alive.
    unsafe fn sponge<'a>(state: *mut Shake256IncCtx) -> &'a mut Sponge {
        // SAFETY: the caller guarantees `state` is null or valid.
        let Some(state) = (unsafe { state.as_mut() }) else {
            std::process::abort()
        };
        // SAFETY: a non-null `ctx` is the Box::into_raw of a Sponge (init),
        // not yet freed (release nulls it), and not otherwise borrowed.
        match unsafe { state.ctx.cast::<Sponge>().as_mut() } {
            Some(sponge) => sponge,
            None => std::process::abort(),
        }
    }

    /// `shake256_inc_init`: a fresh SHAKE256 context.
    ///
    /// # Safety
    ///
    /// `state` must point to a writable `shake256incctx`.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn halcyon_xrpl_falcon_shake256_inc_init(state: *mut Shake256IncCtx) {
        // SAFETY: the caller passes a writable context.
        let Some(state) = (unsafe { state.as_mut() }) else {
            std::process::abort()
        };
        let sponge = Box::new(Sponge::Absorbing(Shake256::default()));
        state.ctx = Box::into_raw(sponge).cast();
    }

    /// `shake256_inc_absorb`: absorb `inlen` bytes.
    ///
    /// # Safety
    ///
    /// `state` as for [`sponge`]; `input` readable for `inlen` bytes (or
    /// anything, when `inlen` is 0).
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn halcyon_xrpl_falcon_shake256_inc_absorb(
        state: *mut Shake256IncCtx,
        input: *const u8,
        inlen: usize,
    ) {
        // SAFETY: the caller passes an initialized context.
        let sponge = unsafe { sponge(state) };
        if inlen == 0 {
            return;
        }
        if input.is_null() {
            std::process::abort()
        }
        // SAFETY: the caller guarantees `input` is readable for `inlen`
        // bytes, and it is not null.
        let input = unsafe { core::slice::from_raw_parts(input, inlen) };
        match sponge {
            Sponge::Absorbing(hasher) => hasher.update(input),
            Sponge::Squeezing(_) => std::process::abort(),
        }
    }

    /// `shake256_inc_finalize`: pad, and switch to squeezing.
    ///
    /// # Safety
    ///
    /// `state` as for [`sponge`].
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn halcyon_xrpl_falcon_shake256_inc_finalize(state: *mut Shake256IncCtx) {
        // SAFETY: the caller passes an initialized context.
        let sponge = unsafe { sponge(state) };
        match sponge {
            Sponge::Absorbing(hasher) => {
                // The hasher left behind is a fresh one, wiped on drop.
                let reader = core::mem::take(hasher).finalize_xof();
                *sponge = Sponge::Squeezing(reader);
            }
            Sponge::Squeezing(_) => std::process::abort(),
        }
    }

    /// `shake256_inc_squeeze`: the next `outlen` bytes of output.
    ///
    /// # Safety
    ///
    /// `state` as for [`sponge`]; `output` writable for `outlen` bytes (or
    /// anything, when `outlen` is 0).
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn halcyon_xrpl_falcon_shake256_inc_squeeze(
        output: *mut u8,
        outlen: usize,
        state: *mut Shake256IncCtx,
    ) {
        // SAFETY: the caller passes an initialized context.
        let sponge = unsafe { sponge(state) };
        if outlen == 0 {
            return;
        }
        if output.is_null() {
            std::process::abort()
        }
        // SAFETY: the caller guarantees `output` is writable for `outlen`
        // bytes, and it is not null.
        let output = unsafe { core::slice::from_raw_parts_mut(output, outlen) };
        match sponge {
            Sponge::Squeezing(reader) => reader.read(output),
            Sponge::Absorbing(_) => std::process::abort(),
        }
    }

    /// `shake256_inc_ctx_release`: free the context (its state is wiped on
    /// drop). Releasing a released context does nothing.
    ///
    /// # Safety
    ///
    /// `state` must point to a context that
    /// [`halcyon_xrpl_falcon_shake256_inc_init`] set up, or whose `ctx` is
    /// null.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn halcyon_xrpl_falcon_shake256_inc_ctx_release(
        state: *mut Shake256IncCtx,
    ) {
        // SAFETY: the caller passes a context.
        let Some(state) = (unsafe { state.as_mut() }) else {
            std::process::abort()
        };
        let ctx = core::mem::replace(&mut state.ctx, core::ptr::null_mut());
        if !ctx.is_null() {
            // SAFETY: a non-null `ctx` came from Box::into_raw in init and
            // has not been freed (it is nulled here, so never twice).
            drop(unsafe { Box::from_raw(ctx.cast::<Sponge>()) });
        }
    }

    /// `randombytes`: the next `n` bytes of the stream injected for the
    /// call in progress. A request the stream does not expect (another size,
    /// one draw too many) marks the call failed, and gets zeros; the caller
    /// then discards the call's output. A call with no stream at all cannot
    /// happen (every call into the C code installs one) and aborts.
    ///
    /// # Safety
    ///
    /// `output` must be writable for `n` bytes (or anything, when `n` is 0).
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn halcyon_xrpl_falcon_randombytes(output: *mut u8, n: usize) {
        let output: &mut [u8] = if n == 0 {
            &mut []
        } else if output.is_null() {
            std::process::abort()
        } else {
            // SAFETY: the caller guarantees `output` is writable for `n`
            // bytes, and it is not null.
            unsafe { core::slice::from_raw_parts_mut(output, n) }
        };
        let served = STREAM.try_with(|cell| {
            let Ok(mut slot) = cell.try_borrow_mut() else {
                return None;
            };
            let stream = slot.as_mut()?;
            match stream.draws.get(stream.next) {
                Some(draw) if stream.ok && draw.len() == output.len() => {
                    output.copy_from_slice(draw);
                    stream.next += 1;
                    Some(true)
                }
                _ => {
                    stream.ok = false;
                    Some(false)
                }
            }
        });
        match served {
            Ok(Some(true)) => {}
            Ok(Some(false)) => output.fill(0),
            Ok(None) | Err(_) => std::process::abort(),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    /// `randombytes` as the C code calls it: `n` bytes into `out`.
    fn draw(out: &mut [u8]) {
        // SAFETY: `out` is writable for `out.len()` bytes.
        unsafe { shims::halcyon_xrpl_falcon_randombytes(out.as_mut_ptr(), out.len()) }
    }

    #[test]
    fn the_stream_must_be_drawn_exactly() {
        // Two draws expected, both made: fine.
        let (mut a, mut b) = ([0u8; 2], [0u8; 1]);
        let ok = with_stream(&[&[1, 2], &[3]], || {
            draw(&mut a);
            draw(&mut b);
            0
        });
        assert_eq!(ok, Ok((0, true)));
        assert_eq!((a, b), ([1, 2], [3]));
        // One left unread.
        let short = with_stream(&[&[1, 2], &[3]], || {
            draw(&mut [0u8; 2]);
            0
        });
        assert_eq!(short, Ok((0, false)));
        // A draw of the wrong size gets zeros, and fails the call.
        let mut c = [7u8; 3];
        let wrong = with_stream(&[&[9; 4]], || {
            draw(&mut c);
            0
        });
        assert_eq!((wrong, c), (Ok((0, false)), [0; 3]));
        // One draw too many.
        let mut d = [7u8; 1];
        let extra = with_stream(&[], || {
            draw(&mut d);
            0
        });
        assert_eq!((extra, d), (Ok((0, false)), [0]));
        // The return code passes through.
        assert_eq!(with_stream(&[], || -1), Ok((-1, true)));
        // The stream is gone after each call.
        assert!(STREAM.with(|cell| cell.borrow().is_none()));
    }

    #[test]
    fn a_nested_call_is_refused_and_leaves_the_outer_stream_alone() {
        let mut inner = Ok((0, true));
        let mut first = [0u8; 1];
        let outer = with_stream(&[&[5]], || {
            inner = with_stream(&[&[6]], || 0);
            draw(&mut first);
            0
        });
        assert_eq!(inner, Err(Error::RandomStream));
        assert_eq!((outer, first), (Ok((0, true)), [5]));
    }

    #[test]
    fn the_shake256_shim_is_shake256() {
        // FIPS 202 SHAKE256 of the empty string and of "abc", 32 bytes,
        // through the shim in pieces of uneven size.
        for (input, expected) in [
            (
                &b""[..],
                "46B9DD2B0BA88D13233B3FEB743EEB243FCD52EA62B81B82B50C27646ED5762F",
            ),
            (
                &b"abc"[..],
                "483366601360A8771C6863080CC4114D8DB44530F8F1E1EE4F94EA37E78B5739",
            ),
        ] {
            let mut ctx = shims::Shake256IncCtx {
                ctx: core::ptr::null_mut(),
            };
            let mut out = [0u8; 32];
            // SAFETY: `ctx` is a context this test owns; every buffer is
            // valid for the length given.
            unsafe {
                shims::halcyon_xrpl_falcon_shake256_inc_init(&mut ctx);
                for chunk in input.chunks(2) {
                    shims::halcyon_xrpl_falcon_shake256_inc_absorb(
                        &mut ctx,
                        chunk.as_ptr(),
                        chunk.len(),
                    );
                }
                shims::halcyon_xrpl_falcon_shake256_inc_absorb(&mut ctx, core::ptr::null(), 0);
                shims::halcyon_xrpl_falcon_shake256_inc_finalize(&mut ctx);
                let (head, tail) = out.split_at_mut(5);
                shims::halcyon_xrpl_falcon_shake256_inc_squeeze(head.as_mut_ptr(), 5, &mut ctx);
                shims::halcyon_xrpl_falcon_shake256_inc_squeeze(tail.as_mut_ptr(), 0, &mut ctx);
                shims::halcyon_xrpl_falcon_shake256_inc_squeeze(tail.as_mut_ptr(), 27, &mut ctx);
                shims::halcyon_xrpl_falcon_shake256_inc_ctx_release(&mut ctx);
                shims::halcyon_xrpl_falcon_shake256_inc_ctx_release(&mut ctx);
            }
            assert!(ctx.ctx.is_null());
            assert_eq!(hex::encode_upper(out), expected);
        }
    }

    #[test]
    fn errors_say_what_is_wrong() {
        assert_eq!(
            public_key(&[0x59; 1280]),
            Err(Error::InvalidLength {
                expected: 1281,
                got: 1280
            })
        );
        assert_eq!(
            sign(&[0; 32], b"m", &[0; 40], &[0; 48]),
            Err(Error::InvalidLength {
                expected: 1281,
                got: 32
            })
        );
        assert_eq!(
            Error::InvalidLength {
                expected: 1281,
                got: 32
            }
            .to_string(),
            "Falcon-512: expected 1281 bytes, got 32"
        );
        // A malformed key is refused before signing draws anything, so the
        // unread stream does not turn it into another error.
        assert_eq!(
            sign(&[0; 1281], b"m", &[0; 40], &[0; 48]),
            Err(Error::MalformedSecretKey)
        );
    }
}
