//! SLH-DSA-SHA2-128s keys (FIPS 205, the standard form of SPHINCS+), the
//! post-quantum keys XRPLF's `xrplf/alphanet-slh-dsa` branch of `xrpld` and
//! the AlphaNet test network call `sphincs`
//! ([`KeyType::Sphincs`](crate::address::KeyType::Sphincs);
//! `KeyType::Sphincs = 6` in `KeyType.h`, internal, never on the wire).
//! Needs the `slhdsa` feature.
//!
//! The references below are to XRPLF's `rippled` branch `alphanet` at
//! `a867de5e6`, whose tree is the build AlphaNet runs (`5f17c29`); `xrpld`
//! builds SLH-DSA from `slhdsa-c`.
//!
//! | | Bytes | Encoding |
//! |---|---|---|
//! | Public key | [`PUBLIC_KEY_LEN`] (33) | [`PUBLIC_KEY_HEADER`] `F5` ‖ `PK.seed` (16) ‖ `PK.root` (16) (`sphincsPublicKey`, `sphincs_keys.cpp:91-119`; `publicKeyType`, `PublicKey.cpp:293-294`) |
//! | Secret key | [`SECRET_KEY_LEN`] (64) | `SK.seed` ‖ `SK.prf` ‖ `PK.seed` ‖ `PK.root` (FIPS 205 `slh_keygen_internal`), no header |
//! | Signature | [`SIGNATURE_LEN`] (7856) | FIPS 205 `R` ‖ `SIG_FORS` ‖ `SIG_HT`; a `TxnSignature` of this length has the VL prefix `DE EF` |
//!
//! The account ID is RIPEMD-160 of SHA-256 of all 33 public key bytes, the
//! `F5` included, as for any other key.
//!
//! ## Keys from a seed
//!
//! A `sphincs` seed is an ordinary family seed (`s…`, prefix `0x21`). Its 16
//! bytes give the 48 bytes FIPS 205's `slh_keygen_internal` takes as
//! SHAKE256(`"XRPL SLH-DSA-SHA2-128s key"` ‖ seed), the first 48 bytes of
//! output ([`SEED_DOMAIN`]; `generateSecretKey`, `SecretKey.cpp:984-1003`):
//! `SK.seed` is bytes 0..16, `SK.prf` 16..32 and `PK.seed` 32..48
//! (`sphincsSecretKey`, `sphincs_keys.cpp:35-54`). There is no account index.
//!
//! ## Signatures
//!
//! A signature is FIPS 205 `slh_sign` in its pure form with an empty context
//! string, so the message signed is `00 00` ‖ the message, as `xrpld` makes
//! and checks every one (`sphincsSign` and `sphincsVerify`,
//! `sphincs_keys.cpp:56-89`). The message is the raw signing data of a
//! transaction, a multi-signature, a `Batch` signature, a payment channel
//! claim or a manifest, never a hash of it; a validation or a proposal
//! signs its 32-byte digest ([`sign_digest`]).
//!
//! Signing is **hedged**: each signature takes 16 fresh bytes from the
//! operating system's random source as FIPS 205's `addrnd`, as `xrpld` takes
//! them from its `cryptoPrng`. Two signatures over the same message differ;
//! each verifies. Verification refuses any signature that is not exactly
//! 7856 bytes before it reads one byte of it, as `xrpld` does.
//!
//! ```
//! use xrpl_core::crypto::{slhdsa, KeyType, Keypair, Seed};
//!
//! // xrpld's and xrpl.js's seeded vector: the seed of entropy 00..0F.
//! let seed = Seed::from_base58_with_type("sp6JdwovBCsiwnMhXuvZGZtPUoGVj", KeyType::Sphincs)?;
//! let keys = Keypair::from_seed(&seed)?;
//! assert_eq!(
//!     hex::encode_upper(keys.public_key()),
//!     "F52E3163E853BA48FAF24874FCB9FFC10E724D2A89AD0637E16D7D191C6FA1B80C",
//! );
//! assert_eq!(keys.classic_address(), "rttzSwqc7szsNFgPoRFk1qgwMajehKCXV");
//! let signature = keys.sign_message(b"STX\0...the fields...")?;
//! assert_eq!(signature.len(), slhdsa::SIGNATURE_LEN);
//! assert!(slhdsa::verify(keys.public_key(), b"STX\0...the fields...", &signature)?);
//! # Ok::<(), xrpl_core::CoreError>(())
//! ```
//!
//! ## Where the ledger takes these keys
//!
//! Only where the `QuantumSphincs` amendment is enabled ([`QUANTUM_SPHINCS`];
//! `enabledPublicKeyType`, `PublicKey.cpp:331`). An SLH-DSA key may be an
//! account key or a validator's master or signing key (`manifestKeysEnabled`,
//! `Manifest.cpp:212-247`): a manifest of two SLH-DSA keys is about 15.8 KB,
//! within the 15,928 bytes `xrpld` allows a manifest in a validator list
//! (`kMaxSphincsManifestBytes`). Its public key has both a
//! `NodePublic` (`n…`) and an `AccountPublic` (`a…`) token of 52
//! characters, and its 64-byte secret key both secret tokens (94
//! characters). The keys add no transaction type, field, ledger entry or
//! fee.
//!
//! ## The implementation
//!
//! The keys and signatures come from RustCrypto's `slh-dsa` crate (pinned
//! at 0.2.0), which its authors say has not been independently audited.
//! The tests check it against NIST's ACVP keyGen, sigGen and sigVer groups
//! for SLH-DSA-SHA2-128s (which hold the cases `xrpld`'s tests carry; every
//! signature byte for byte), against `xrpld`'s cross-implementation vector
//! (whose signature `@noble/post-quantum` and `slhdsa-c` make byte for byte),
//! against xrpl.js's fixture and a payment `xrpld` signed, and against the
//! payment XRPLF made on AlphaNet with such a key.

use crate::CoreError;
use slh_dsa::{Sha2_128s, Signature, SigningKey, VerifyingKey};
use zeroize::{Zeroize, Zeroizing};

#[cfg(not(feature = "std"))]
use alloc::{string::String, vec::Vec};

/// The first byte of every SLH-DSA-SHA2-128s public key on the ledger
/// (`kSphincsPublicKeyHeader`): `F5`, then the 32-byte FIPS 205 public key.
///
/// ```
/// assert_eq!(xrpl_core::crypto::slhdsa::PUBLIC_KEY_HEADER, 0xF5);
/// ```
pub const PUBLIC_KEY_HEADER: u8 = 0xF5;

/// The length of an SLH-DSA-SHA2-128s public key on the ledger: 33 bytes,
/// [`PUBLIC_KEY_HEADER`] and `PK.seed ‖ PK.root`. A `SigningPubKey` of this
/// length has the VL prefix `21`, as a secp256k1 or Ed25519 key does.
///
/// ```
/// assert_eq!(xrpl_core::crypto::slhdsa::PUBLIC_KEY_LEN, 33);
/// ```
pub const PUBLIC_KEY_LEN: usize = 33;

/// The length of an SLH-DSA-SHA2-128s secret key: 64 bytes, `SK.seed ‖
/// SK.prf ‖ PK.seed ‖ PK.root`, with no header byte (`SecretKey::kSphincsSize`).
///
/// ```
/// assert_eq!(xrpl_core::crypto::slhdsa::SECRET_KEY_LEN, 64);
/// ```
pub const SECRET_KEY_LEN: usize = 64;

/// The length of an SLH-DSA-SHA2-128s signature: 7856 bytes. [`verify`]
/// refuses a signature of any other length.
///
/// ```
/// assert_eq!(xrpl_core::crypto::slhdsa::SIGNATURE_LEN, 7856);
/// ```
pub const SIGNATURE_LEN: usize = 7856;

/// The domain SHAKE256 absorbs before a seed's 16 bytes, to give the 48
/// bytes of a key (`kSphincsSeedDomain`, `SecretKey.cpp:901-902`): 26 ASCII
/// bytes, no terminator.
///
/// ```
/// assert_eq!(xrpl_core::crypto::slhdsa::SEED_DOMAIN.len(), 26);
/// ```
pub const SEED_DOMAIN: &[u8] = b"XRPL SLH-DSA-SHA2-128s key";

/// The name of the amendment under which the XRP Ledger takes SLH-DSA keys
/// (`QuantumSphincs`, AlphaNet). It is independent of the other
/// post-quantum amendments. Its ID ([`amendment_id`](crate::hashes::amendment_id))
/// is what a ledger's `Amendments` entry lists.
///
/// ```
/// use xrpl_core::crypto::slhdsa::QUANTUM_SPHINCS;
/// use xrpl_core::hashes::amendment_id;
///
/// assert_eq!(amendment_id(QUANTUM_SPHINCS).to_string(),
///     "6204441C29CB39B9D3CE30B1BCFAE31AC4DE9E37D968C5045F92CD3007648223");
/// ```
pub const QUANTUM_SPHINCS: &str = "QuantumSphincs";

/// FIPS 205's `n` for SLH-DSA-SHA2-128s: the size of each seed, of
/// `PK.root` and of `addrnd`.
const N: usize = 16;

/// Whether `bytes` is an SLH-DSA-SHA2-128s public key as `xrpld` recognises
/// one: exactly 33 bytes, the first `F5` (`publicKeyType`,
/// `PublicKey.cpp:293-294`). Every such key decodes.
///
/// ```
/// use xrpl_core::crypto::slhdsa::is_public_key;
///
/// let mut key = [0u8; 33];
/// key[0] = 0xF5;
/// assert!(is_public_key(&key));
/// key[0] = 0xF4;
/// assert!(!is_public_key(&key));
/// assert!(!is_public_key(&[0xF5; 34]));
/// ```
#[must_use]
pub fn is_public_key(bytes: &[u8]) -> bool {
    bytes.len() == PUBLIC_KEY_LEN && bytes.first() == Some(&PUBLIC_KEY_HEADER)
}

/// Derive an SLH-DSA-SHA2-128s key pair from a 16-byte XRPL seed, as `xrpld`
/// does: SHAKE256([`SEED_DOMAIN`] ‖ seed) to 48 bytes, then
/// `slh_keygen_internal(SK.seed, SK.prf, PK.seed)` of its three thirds.
/// Returns the 64-byte secret key, in a buffer wiped on drop, and the
/// 33-byte public key.
///
/// ```
/// use xrpl_core::crypto::{sha512_half, slhdsa};
///
/// let seed = [0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
/// let (secret, public_key) = slhdsa::derive_keypair(&seed)?;
/// // xrpld's seeded vector (Sphincs.cpp:601-604, kSeededPublicKeyHash).
/// assert_eq!(
///     hex::encode_upper(sha512_half(&public_key)),
///     "B5911DD8A7EEC5E26DCEE7EAD53B6071109B7A0A3B0101C746DCD2FDDC3DACCF",
/// );
/// assert_eq!(slhdsa::public_key(&secret)?, public_key);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// None: every seed gives a key pair. The `Result` matches the other key
/// types' `derive_keypair`.
pub fn derive_keypair(seed: &[u8; 16]) -> Result<(Zeroizing<Vec<u8>>, Vec<u8>), CoreError> {
    let keygen_seed = keygen_seed(seed);
    Ok(keypair_from_keygen_seed(&keygen_seed))
}

/// The 48 bytes a seed gives `slh_keygen_internal`, in a buffer wiped on
/// drop.
fn keygen_seed(seed: &[u8; 16]) -> Zeroizing<[u8; 3 * N]> {
    use shake::{ExtendableOutput, Update, XofReader};
    let mut out = Zeroizing::new([0u8; 3 * N]);
    // shake wipes its state on drop (its `zeroize` feature, which ml-dsa's
    // turns on).
    let mut hasher = shake::Shake256::default();
    hasher.update(SEED_DOMAIN);
    hasher.update(seed);
    hasher.finalize_xof().read(out.as_mut_slice());
    out
}

/// `slh_keygen_internal` of the three 16-byte thirds of `seed`: the 64-byte
/// secret key, in a buffer wiped on drop, and the 33-byte public key.
fn keypair_from_keygen_seed(seed: &[u8; 3 * N]) -> (Zeroizing<Vec<u8>>, Vec<u8>) {
    let (sk_seed, rest) = seed.split_at(N);
    let (sk_prf, pk_seed) = rest.split_at(N);
    // SigningKey wipes SK.seed and SK.prf on drop (slh-dsa's `zeroize`).
    let key = SigningKey::<Sha2_128s>::slh_keygen_internal(sk_seed, sk_prf, pk_seed);
    keys_of(&key)
}

/// The 64-byte secret key, in a buffer wiped on drop, and the 33-byte public
/// key of `key`.
fn keys_of(key: &SigningKey<Sha2_128s>) -> (Zeroizing<Vec<u8>>, Vec<u8>) {
    let mut bytes = key.to_bytes();
    let secret = Zeroizing::new(bytes.to_vec());
    bytes.as_mut_slice().zeroize();
    (secret, with_header(key.as_ref()))
}

/// `F5` ‖ the 32-byte FIPS 205 public key.
fn with_header(key: &VerifyingKey<Sha2_128s>) -> Vec<u8> {
    let mut public_key = Vec::with_capacity(PUBLIC_KEY_LEN);
    public_key.push(PUBLIC_KEY_HEADER);
    public_key.extend_from_slice(&key.to_bytes());
    public_key
}

/// The 33-byte public key of a 64-byte SLH-DSA-SHA2-128s secret key, as
/// `xrpld`'s `derivePublicKey` computes it (`sphincsPublicKey`,
/// `sphincs_keys.cpp:91-119`): the key is generated again from its first 48
/// bytes, and its `PK.root` must be the secret key's last 16 bytes.
///
/// ```
/// use xrpl_core::crypto::{slhdsa, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([7; 16], KeyType::Sphincs))?;
/// assert_eq!(slhdsa::public_key(keys.private_key())?, keys.public_key());
/// // A changed byte of PK.root is refused (Sphincs.cpp:855-859).
/// let mut damaged = keys.private_key().to_vec();
/// damaged[63] ^= 1;
/// assert!(slhdsa::public_key(&damaged).is_err());
/// assert!(slhdsa::public_key(&[0; 32]).is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `private_key` is not 64 bytes;
/// [`CoreError::SigningFailed`] if its `PK.root` is not the root its seeds
/// give. The message never holds a byte of the key.
pub fn public_key(private_key: &[u8]) -> Result<Vec<u8>, CoreError> {
    let seeds = private_key
        .get(..3 * N)
        .filter(|_| private_key.len() == SECRET_KEY_LEN)
        .ok_or(CoreError::InvalidKeyLength {
            expected: SECRET_KEY_LEN,
            got: private_key.len(),
        })?;
    let (sk_seed, rest) = seeds.split_at(N);
    let (sk_prf, pk_seed) = rest.split_at(N);
    let key = SigningKey::<Sha2_128s>::slh_keygen_internal(sk_seed, sk_prf, pk_seed);
    let public_key = with_header(key.as_ref());
    // PK.root is public: an ordinary comparison.
    if public_key.get(1 + N..) != private_key.get(3 * N..) {
        return Err(CoreError::SigningFailed(String::from(
            "not an SLH-DSA-SHA2-128s secret key: its PK.root is not the root its seeds give",
        )));
    }
    Ok(public_key)
}

/// Sign `message` with a 64-byte SLH-DSA-SHA2-128s secret key, as `xrpld`'s
/// `sign` does for a `sphincs` key (`sphincsSign`, `sphincs_keys.cpp:56-71`):
/// FIPS 205 `slh_sign`, pure, with an empty context, hedged with 16 bytes
/// from the operating system's random source (`addrnd`). Returns the
/// 7856-byte signature.
///
/// For XRPL signing data (a transaction, a multi-signature, a `Batch`
/// signature, a payment channel claim, a manifest) the message is the
/// signing data itself, not a hash of it.
/// [`Keypair::sign_message`](super::Keypair::sign_message) and every
/// signing function of the crate sign this way with an SLH-DSA key.
///
/// As in `xrpld`, the secret key is not checked against its `PK.root` here
/// (a [`Keypair`](super::Keypair) checks that when it is made): a key whose
/// root is wrong gives a signature that does not verify.
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `private_key` is not 64 bytes.
///
/// # Panics
///
/// If the operating system has no random source, as for every key the
/// crate generates: there is no safe signature without one.
#[cfg(feature = "std")]
pub fn sign(private_key: &[u8], message: &[u8]) -> Result<Vec<u8>, CoreError> {
    let mut addrnd = Zeroizing::new([0u8; N]);
    super::signing::fill_random(addrnd.as_mut_slice());
    sign_with_context(private_key, message, &[], Some(&addrnd))
}

/// Sign a 32-byte digest with a 64-byte SLH-DSA-SHA2-128s secret key, as
/// `xrpld`'s `signDigest` does for a `sphincs` key (`SecretKey.cpp:580-581`):
/// the 32 bytes are the message (pure, empty context, hedged). This is how
/// a validation and a consensus proposal are signed.
///
/// ```
/// use xrpl_core::crypto::{sha512_half, slhdsa, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([6; 16], KeyType::Sphincs))?;
/// let digest = sha512_half(b"VAL\0...the validation's fields...");
/// let signature = slhdsa::sign_digest(keys.private_key(), &digest)?;
/// assert!(slhdsa::verify_digest(keys.public_key(), &digest, &signature)?);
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

/// Whether `signature` is a 33-byte SLH-DSA-SHA2-128s `public_key`'s
/// signature over `message`, as `xrpld`'s `verify` checks it for a `sphincs`
/// key (`sphincsVerify`, `sphincs_keys.cpp:73-89`): FIPS 205 `slh_verify`,
/// pure, with an empty context, against the 32 bytes after the `F5`. A
/// signature that is not exactly 7856 bytes is `Ok(false)` before anything
/// is read. Never panics.
///
/// ```
/// use xrpl_core::crypto::{slhdsa, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([8; 16], KeyType::Sphincs))?;
/// let signature = keys.sign_message(b"pay 10 XRP")?;
/// assert!(slhdsa::verify(keys.public_key(), b"pay 10 XRP", &signature)?);
/// assert!(!slhdsa::verify(keys.public_key(), b"pay 99 XRP", &signature)?);
/// // Any length but 7856 is refused (Sphincs.cpp:713-732).
/// assert!(!slhdsa::verify(keys.public_key(), b"pay 10 XRP", &signature[..7855])?);
/// assert!(!slhdsa::verify(keys.public_key(), b"pay 10 XRP", &[])?);
/// // A 33-byte key with another first byte is no SLH-DSA key.
/// let mut other = keys.public_key().to_vec();
/// other[0] = 0xF4;
/// assert!(slhdsa::verify(&other, b"pay 10 XRP", &signature).is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `public_key` is not 33 bytes;
/// [`CoreError::ValidationError`] if its first byte is not `F5`.
pub fn verify(public_key: &[u8], message: &[u8], signature: &[u8]) -> Result<bool, CoreError> {
    if public_key.len() != PUBLIC_KEY_LEN {
        return Err(CoreError::InvalidKeyLength {
            expected: PUBLIC_KEY_LEN,
            got: public_key.len(),
        });
    }
    if !is_public_key(public_key) {
        return Err(CoreError::ValidationError(String::from(
            "not an SLH-DSA-SHA2-128s public key: a 33-byte key of this kind starts 0xF5",
        )));
    }
    Ok(verify_raw(
        public_key.get(1..).unwrap_or_default(),
        message,
        &[],
        signature,
    ))
}

/// Whether `signature` is a 33-byte SLH-DSA-SHA2-128s `public_key`'s
/// [`sign_digest`] signature over a 32-byte digest, as `xrpld`'s
/// `verifyDigest` checks it (`PublicKey.cpp:434-435`).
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

/// `slh_sign` with the context string `context` (empty for XRPL) and
/// `addrnd` (None: the deterministic variant, which takes `PK.seed`).
fn sign_with_context(
    private_key: &[u8],
    message: &[u8],
    context: &[u8],
    addrnd: Option<&[u8; N]>,
) -> Result<Vec<u8>, CoreError> {
    let key = SigningKey::<Sha2_128s>::try_from(private_key).map_err(|_| {
        CoreError::InvalidKeyLength {
            expected: SECRET_KEY_LEN,
            got: private_key.len(),
        }
    })?;
    let signature = key
        .try_sign_with_context(message, context, addrnd.map(|a| a.as_slice()))
        .map_err(|_| {
            CoreError::SigningFailed(String::from(
                "an SLH-DSA context string is at most 255 bytes",
            ))
        })?;
    Ok(signature.to_bytes().to_vec())
}

/// `slh_verify` against a 32-byte FIPS 205 public key (no header), with the
/// context string `context`. Any other length of key or signature is
/// `false`.
fn verify_raw(public_key: &[u8], message: &[u8], context: &[u8], signature: &[u8]) -> bool {
    if signature.len() != SIGNATURE_LEN {
        return false;
    }
    let (Ok(key), Ok(signature)) = (
        VerifyingKey::<Sha2_128s>::try_from(public_key),
        Signature::<Sha2_128s>::try_from(signature),
    ) else {
        return false;
    };
    key.try_verify_with_context(message, context, &signature)
        .is_ok()
}

/// Not part of the API: what NIST's FIPS 205 test vectors and reproducible
/// test runs need, and nothing XRPL does. Hidden from the documentation and
/// outside the SemVer promise; it may change or go in any release.
#[doc(hidden)]
pub mod test_vectors {
    use super::{CoreError, Zeroizing, N};
    #[cfg(not(feature = "std"))]
    use alloc::vec::Vec;

    /// The 48 bytes an XRPL seed gives `slh_keygen_internal`:
    /// SHAKE256(`SEED_DOMAIN` ‖ seed).
    pub fn keygen_seed(seed: &[u8; 16]) -> Zeroizing<[u8; 3 * N]> {
        super::keygen_seed(seed)
    }

    /// FIPS 205 `slh_keygen_internal(SK.seed, SK.prf, PK.seed)` (an ACVP
    /// keyGen case): the 64-byte secret key and the 33-byte public key, `F5`
    /// first.
    pub fn keypair_from_seeds(
        sk_seed: &[u8; 16],
        sk_prf: &[u8; 16],
        pk_seed: &[u8; 16],
    ) -> (Zeroizing<Vec<u8>>, Vec<u8>) {
        let mut seed = Zeroizing::new([0u8; 3 * N]);
        for (out, byte) in seed
            .iter_mut()
            .zip(sk_seed.iter().chain(sk_prf).chain(pk_seed))
        {
            *out = *byte;
        }
        super::keypair_from_keygen_seed(&seed)
    }

    /// [`sign`](super::sign) with the 16 bytes of `addrnd` given instead of
    /// drawn from the operating system: the same code path.
    ///
    /// # Errors
    ///
    /// As [`sign`](super::sign).
    pub fn sign_with_addrnd(
        private_key: &[u8],
        message: &[u8],
        addrnd: &[u8; 16],
    ) -> Result<Vec<u8>, CoreError> {
        super::sign_with_context(private_key, message, &[], Some(addrnd))
    }

    /// FIPS 205 `slh_sign` with a context string, hedged with `addrnd` or,
    /// with None, deterministic (an ACVP sigGen case). `xrpld` always signs
    /// with an empty context and a fresh `addrnd`.
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidKeyLength`] if `private_key` is not 64 bytes;
    /// [`CoreError::SigningFailed`] for a context over 255 bytes.
    pub fn sign_with_context(
        private_key: &[u8],
        message: &[u8],
        context: &[u8],
        addrnd: Option<&[u8; 16]>,
    ) -> Result<Vec<u8>, CoreError> {
        super::sign_with_context(private_key, message, context, addrnd)
    }

    /// FIPS 205 `slh_verify` with a context string, against a 32-byte FIPS
    /// 205 public key (no `F5`), as an ACVP sigVer case gives it.
    pub fn verify_with_context(
        public_key: &[u8],
        message: &[u8],
        context: &[u8],
        signature: &[u8],
    ) -> bool {
        super::verify_raw(public_key, message, context, signature)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_key_of_the_wrong_length_is_refused() {
        for len in [0, 32, 48, 63, 65, 1281] {
            assert!(matches!(
                public_key(&vec![0; len]),
                Err(CoreError::InvalidKeyLength { expected: 64, got }) if got == len
            ));
            assert!(matches!(
                test_vectors::sign_with_addrnd(&vec![0; len], b"m", &[0; 16]),
                Err(CoreError::InvalidKeyLength { expected: 64, got }) if got == len
            ));
        }
    }

    #[test]
    fn the_seed_gives_the_keygen_input_xrpld_gives() {
        // Spec §C: the 48 bytes of the seed 00..0F, SHAKE256 of the domain and
        // the seed, as OpenSSL's EVP_shake256 gives them to xrpld.
        let seed = core::array::from_fn(|i| u8::try_from(i).unwrap());
        assert_eq!(
            hex::encode_upper(*keygen_seed(&seed)),
            "F37DE1C0705C46BED73D2EE73B595FA4B10598306C17EE6D91E92FA836E32C44\
             2E3163E853BA48FAF24874FCB9FFC10E"
        );
    }

    #[test]
    fn a_hedged_signature_differs_and_each_verifies() {
        let (secret, public_key) = derive_keypair(&[11; 16]).unwrap();
        let one = test_vectors::sign_with_addrnd(&secret, b"m", &[1; 16]).unwrap();
        assert_eq!(
            one,
            test_vectors::sign_with_addrnd(&secret, b"m", &[1; 16]).unwrap()
        );
        let two = test_vectors::sign_with_addrnd(&secret, b"m", &[2; 16]).unwrap();
        assert_ne!(one, two);
        // The randomizer R is the first 16 bytes; addrnd changes it.
        assert_ne!(one[..16], two[..16]);
        for signature in [&one, &two] {
            assert_eq!(signature.len(), SIGNATURE_LEN);
            assert!(verify(&public_key, b"m", signature).unwrap());
            assert!(!verify(&public_key, b"n", signature).unwrap());
        }
        // A context other than the empty one is another message.
        let with_context =
            test_vectors::sign_with_context(&secret, b"m", b"ctx", Some(&[1; 16])).unwrap();
        assert!(!verify(&public_key, b"m", &with_context).unwrap());
        assert!(test_vectors::verify_with_context(
            &public_key[1..],
            b"m",
            b"ctx",
            &with_context
        ));
        assert!(test_vectors::sign_with_context(&secret, b"m", &[0; 256], None).is_err());
    }

    #[test]
    fn a_key_of_another_shape_is_refused() {
        let (_, public_key) = derive_keypair(&[12; 16]).unwrap();
        for len in [0, 32, 34, 1952] {
            assert!(matches!(
                verify(&vec![0xF5; len], b"m", &[0; SIGNATURE_LEN]),
                Err(CoreError::InvalidKeyLength { expected: 33, got }) if got == len
            ));
        }
        let mut other = public_key.clone();
        for first in [0x00, 0x02, 0x03, 0xED, 0xF4, 0xF6] {
            other[0] = first;
            assert!(matches!(
                verify(&other, b"m", &[0; SIGNATURE_LEN]),
                Err(CoreError::ValidationError(_))
            ));
        }
        // Signatures of the right length but arbitrary bytes: refused, never a panic.
        for fill in [0x00, 0x5A, 0xFF] {
            assert!(!verify(&public_key, b"m", &[fill; SIGNATURE_LEN]).unwrap());
        }
    }
}
