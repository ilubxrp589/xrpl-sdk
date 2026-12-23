//! Keys and signatures. A [`Seed`] (16 bytes, `s…` in base58) derives a
//! [`Keypair`] the way `rippled`'s `wallet_propose` does, for Ed25519 or
//! secp256k1 (and, with the `pq` feature, ML-DSA-44: `KeyType::Dilithium`,
//! the experimental post-quantum keys of `rippled`'s `xrplf/quantum` branch;
//! see the `dilithium` module; UOV, `KeyType::Uov`, of XRPLF's UOV
//! branches and AlphaNet, see the `uov` and `pq_key` modules; and, with the
//! `falcon` feature, Falcon-512: `KeyType::Falcon`, of XRPLF's `xrplf/falcon`
//! branch and AlphaNet, see the `falcon` module; with the `mldsa65` feature,
//! ML-DSA-65: `KeyType::MlDsa65`, an AlphaNet account key, see the `mldsa65`
//! module; with the `slhdsa` feature, SLH-DSA-SHA2-128s: `KeyType::Sphincs`,
//! of AlphaNet, see the `slhdsa` module; with the `shrincs` feature,
//! SHRINCS: `KeyType::Shrincs`, of AlphaNet, see the `shrincs` module; with
//! the `passkey` feature, P-256: `KeyType::P256`, a passkey's key, see the
//! `p256` module and `transaction::passkey`).
//! [`Keypair::sign_signing_data`] signs as `rippled` verifies:
//! secp256k1 (and SHRINCS) over SHA-512Half of the data, Ed25519 (and
//! ML-DSA-44, UOV, Falcon-512, ML-DSA-65 and SLH-DSA) over the data itself,
//! P-256 with ECDSA over SHA-256 of the data.
//! [`channel`] signs and verifies payment channel claims.
//!
//! A key can also come from the backups other wallets show:
//!
//! | Backup | Example | Read with |
//! |---|---|---|
//! | XRPL seed | `sEdT…` | [`Seed::from_base58`] |
//! | Secret numbers (Xaman) | `399150 474506 …` (8 × 6 digits) | [`Seed::from_secret_numbers`] ([`secret_numbers`]) |
//! | RFC 1751 key (`rippled`'s `master_key`) | `YOKE DREW DIME …` (12 words) | [`Seed::from_rfc1751`] ([`rfc1751`]) |
//! | BIP-39 recovery phrase (Ledger, multi-coin wallets) | `abandon ability …` (12–24 words) | [`Keypair::from_mnemonic`] ([`mnemonic`], [`hd`]) |
//!
//! The first three hold an XRPL seed and need the key type said; a BIP-39
//! phrase derives a secp256k1 key along a BIP-32 path.
//!
//! A key that never leaves an HSM, a cloud KMS or a hardware wallet signs
//! too: implement [`SigningKey`] (or [`AsyncSigningKey`], for a remote one)
//! and pass it wherever a [`Keypair`] goes ([`sign_transaction`],
//! [`sign_for_multisigning`], batch and channel-claim signing, the SDK's
//! `sign_and_submit`).

#[cfg(feature = "std")]
pub mod channel;
#[cfg(feature = "pq")]
pub mod dilithium;
/// Ed25519 keys and signatures.
pub mod ed25519;
#[cfg(all(feature = "pq", feature = "std"))]
pub mod escrow_key;
#[cfg(feature = "falcon")]
pub mod falcon;
pub mod hd;
#[cfg(feature = "mldsa65")]
pub mod mldsa65;
pub mod mnemonic;
#[cfg(feature = "passkey")]
pub mod p256;
#[cfg(feature = "pq")]
pub mod pq_key;
pub mod rfc1751;
/// secp256k1 keys and signatures (DER, low-S).
pub mod secp256k1;
pub mod secret_numbers;
#[cfg(feature = "shrincs")]
pub mod shrincs;
/// Seeds, key pairs and transaction signing.
pub mod signing;
pub(crate) mod signing_key;
#[cfg(feature = "slhdsa")]
pub mod slhdsa;
#[cfg(feature = "pq")]
pub mod uov;
#[cfg(feature = "std")]
pub(crate) mod verifier;
mod wordlists;

pub use crate::address::KeyType;
#[cfg(feature = "std")]
pub use channel::{
    sign_payment_channel_claim, sign_payment_channel_claim_async, verify_payment_channel_claim,
};
pub use signing::{sha512_half, verify_signing_data, Keypair, Seed};
#[cfg(feature = "std")]
pub use signing::{
    sign_for_multisigning, sign_for_multisigning_async, sign_transaction, sign_transaction_async,
    verify_transaction, MAX_MULTISIGNERS,
};
#[cfg(all(feature = "std", feature = "pq"))]
pub use signing::{verify_transaction_with_keys, SignatureCheck};
pub use signing_key::{AsyncSigningKey, SigningKey};

use sha2::{Digest, Sha512};
use zeroize::{Zeroize, Zeroizing};

/// SHA-512Half of `parts` (concatenated), for secret inputs: the half is
/// returned in a buffer wiped on drop, and the full digest is wiped here.
pub(crate) fn secret_sha512_half(parts: &[&[u8]]) -> Zeroizing<[u8; 32]> {
    let mut hasher = Sha512::new();
    for part in parts {
        hasher.update(part);
    }
    let mut full = hasher.finalize();
    let digest: &mut [u8] = full.as_mut();
    let mut half = Zeroizing::new([0u8; 32]);
    for (out, byte) in half.iter_mut().zip(digest.iter()) {
        *out = *byte;
    }
    digest.zeroize();
    half
}
