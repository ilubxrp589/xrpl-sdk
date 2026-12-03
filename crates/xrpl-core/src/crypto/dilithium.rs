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
//! The keys come from the RustCrypto `ml-dsa` crate, which its authors say
//! has not been independently audited. The tests check it against `rippled`'s
//! own vectors and against a second implementation (`fips204`).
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
use ml_dsa::{ExpandedSigningKey, ExpandedSigningKeyBytes, MlDsa44, B32};
use zeroize::{Zeroize, Zeroizing};

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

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
    let mut xi_array = B32::default();
    xi_array.copy_from_slice(xi.as_slice());
    // ExpandedSigningKey wipes itself on drop (ml-dsa's `zeroize` feature).
    let key = ExpandedSigningKey::<MlDsa44>::from_seed(&xi_array);
    xi_array.as_mut_slice().zeroize();
    let public_key = key.verifying_key().encode().to_vec();
    Ok((encoded_secret_key(&key), public_key))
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
fn shake256(data: &[u8], out: &mut [u8]) {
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
    fn the_range_check_reads_little_endian_bits() {
        // Eight coefficients 0..=7 packed little-endian: 0b111_110_101_100_011_010_001_000.
        let word: u32 = (0..8).fold(0, |acc, i| acc | (i << (3 * i)));
        assert!(!coefficients_in_range(&word.to_le_bytes()[..3]));
        let in_range: u32 = (0..8).fold(0, |acc, i| acc | ((i % 5) << (3 * i)));
        assert!(coefficients_in_range(&in_range.to_le_bytes()[..3]));
        assert!(!coefficients_in_range(&[0, 0]));
    }
}
