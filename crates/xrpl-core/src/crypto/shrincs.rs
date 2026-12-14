//! SHRINCS keys (the draft BIP SHRINCS/shrincs-bip at `f6ec72b`), the
//! post-quantum keys XRPLF's `xrplf/alphanet-shrincs` branch of `xrpld` and
//! the AlphaNet test network call `shrincs`
//! ([`KeyType::Shrincs`](crate::address::KeyType::Shrincs); `KeyType::Shrincs
//! = 7` in `KeyType.h`, internal, never on the wire). Needs the `shrincs`
//! feature.
//!
//! The references below are to XRPLF's `rippled` branch `alphanet` at
//! `a867de5e6`, whose tree is the build AlphaNet runs (`5f17c29`). `xrpld`
//! builds SHRINCS from AppliedPQC's `shrincs-rs` at
//! `4bef57d3b98d6b7520a6de905f49062dc30741e8` (`crates/shrincs/Cargo.toml`);
//! this module signs and verifies with that same code, vendored as
//! `halcyon-xrpl-shrincs`.
//!
//! | | Bytes | Encoding |
//! |---|---|---|
//! | Public key | [`PUBLIC_KEY_LEN`] (49) | [`PUBLIC_KEY_HEADER`] `F7` ‖ `pk_seed` (16) ‖ `sl_root` (16) ‖ `sf_root` (16) (`shrincsPublicKey`, `shrincs_keys.cpp:87-110`; `publicKeyType`, `PublicKey.cpp:311-312`) |
//! | Secret key | [`SECRET_KEY_LEN`] (82) | `sk_seed` ‖ `sk_prf` ‖ `pk_seed` ‖ `sl_root` ‖ structure (2, at byte 64) ‖ `sf_root`, no header (`SecretKey::kShrincsSize`) |
//! | Signature, stateless | [`STATELESS_SIGNATURE_LEN`] (5,777) | `FF` ‖ SLH-DSA (n 16, d 5, h′ 9, a 13, k 10) over `sf_root` ‖ message; a `TxnSignature` of this length has the VL prefix `D6 D0` (5,780 bytes on the wire with its field header) |
//! | Signature, stateful | [`MIN_SIGNATURE_LEN`] (548) to [`MAX_STATEFUL_SIGNATURE_LEN`] (4,619) | leaf height (< 255) ‖ `R` ‖ leaf index ‖ WOTS+C ‖ authentication path; made only by a [`StatefulSigner`] (548 to 1,031 bytes for an account key) |
//!
//! The account ID is RIPEMD-160 of SHA-256 of all 49 public key bytes, the
//! `F7` included, as for any other key.
//!
//! ## Keys from a seed, by role
//!
//! A `shrincs` seed is an ordinary family seed (`s…`, prefix `0x21`); the
//! key type is always given with it. Its 16 bytes give the 48-byte SHRINCS
//! seed (`sk_seed` ‖ `sk_prf` ‖ `pk_seed`) as SHA-512 of a **role tag** and
//! the seed, the first 48 bytes ([`shrincs_seed`]; `shrincsSecretKey`,
//! `shrincs_keys.cpp:49-59`), and each role has a fixed shape of stateful
//! tree, the two **structure** bytes, which enter the key itself:
//!
//! | [`Role`] | Tag | Structure | Stateful signatures the key allows |
//! |---|---|---|---|
//! | [`Role::Account`] (what [`Keypair::from_seed`](super::Keypair::from_seed) derives) | `XRPL SHRINCS account` | `00 1F`: unbalanced, depth 31 | 32 |
//! | [`Role::ValidatorSigning`] (`[validation_seed]`, `validation_create`) | `XRPL SHRINCS validator signing` | `00 00`: depth 0 | none |
//! | [`Role::ValidatorMaster`] (the validator-keys tool's master key) | `XRPL SHRINCS validator master` | `00 1F` | 32 |
//!
//! A `[validator_token]` holds the 48-byte SHRINCS seed of the validator's
//! signing key itself, as its `validation_secret_key` (96 hex characters):
//! [`validator_token_keypair`] makes the depth-0 key of it
//! (`loadValidatorToken`, `Manifest.cpp:447-454`). One seed gives a
//! different key in each role.
//!
//! ## Signatures: stateless by default
//!
//! A SHRINCS key has two ways to sign. The **stateless** one is SLH-DSA
//! under SHRINCS's parameters: always 5,777 bytes, and safe to repeat. The
//! **stateful** one uses one leaf of the key's tree per signature, 548
//! bytes and up, and must never use a leaf twice: two signatures under one
//! leaf let anyone who sees both forge more.
//!
//! [`Keypair`](super::Keypair), [`sign`] and [`sign_digest`] sign **only**
//! on the stateless path, like `xrpld` (which holds no counter,
//! `shrincs.h:4-6`), with an empty context and no added randomness: the
//! signature is deterministic, so signing a transaction twice gives the
//! same signature and the same transaction ID. Every path **verifies**
//! both, so a stateful signature `xrpld`, xrpl.js or the validator-keys
//! tool made (AlphaNet's validator masters and list publisher sign that
//! way) verifies here.
//!
//! ## Stateful signatures: one leaf each, never twice
//!
//! A [`StatefulSigner`] signs on the stateful path, with the leaf counter
//! it is given ([`LeafCounter`]; `LeafFile` with the `shrincs-leaf-file`
//! feature), while the key's tree has leaves left; then statelessly. An
//! account key (`00 1F`) has 32 leaves: counter `k` < 31 signs with
//! 548 + 16·`k` bytes, one more from `k` = 8, two from 16, three from 24, up
//! to 1,031 at counters 30 and 31; the 33rd signature on is stateless.
//!
//! | Counter | Leaf (index, height) | Signature |
//! |---|---|---|
//! | 0 | 1, 254 | 548 bytes |
//! | 1 | 1, 253 | 564 bytes |
//! | `k` < 31 | 1, 254 − `k` | 548 + 16`k` (+1 from `k` = 8, +2 from 16, +3 from 24) |
//! | 31 | 0, 224 | 1,031 bytes |
//! | 32 and on | none | 5,777 bytes, stateless |
//!
//! What the SDK does to keep a leaf from being used twice:
//!
//! * the counter reserves each value **durably before** the leaf signs, so
//!   a crash loses a leaf and never reuses one (`LeafFile` flushes the new
//!   count to disk, renames it into place and reads it back first);
//! * one signer at a time (`LeafFile` holds a file lock while open; a
//!   second open, here or in another process, is refused);
//! * no guessing: a counter that cannot read or write its count with
//!   certainty stops the signature, a count is never started on its own,
//!   and a counter that hands the same value out twice, or one past the
//!   key's leaves, is caught before anything is signed;
//! * every stateful signature is checked to be the one its leaf names and
//!   to verify before it is released.
//!
//! What no code can check, and must not be done: a copy or a restored
//! backup of a count in use, or the same seed signing statefully on two
//! machines or with two tools (xrpl.js's `Wallet` signs a key's first
//! transaction at counter 0, in memory only). After a restore, [`stateful_counter`] reads the counters an
//! account's past signatures used, and `LeafFile::create_at` starts a new
//! count past the highest. When in doubt, sign statelessly.
//!
//! A validator's signing key (depth 0) has no stateful leaf, and a
//! `StatefulSigner` refuses it.
//!
//! What is signed is the same as for a secp256k1 key: SHA-512Half of the
//! signing data (a transaction, a multi-signature, a `Batch` signature, a
//! payment channel claim, a manifest) is the message ([`sign`], [`verify`];
//! `SecretKey.cpp:725-729`, `PublicKey.cpp:610-612`), and a validation or a
//! proposal signs its 32-byte digest itself ([`sign_digest`],
//! [`verify_digest`]; `SecretKey.cpp:577-578`, `PublicKey.cpp:432-433`):
//! the same 32 bytes either way.
//!
//! Before anything is hashed, a signature must be 548 to 4,619 bytes or
//! exactly 5,777 ([`is_signature_len`]), as `xrpld` checks
//! (`shrincsVerify`, `shrincs_keys.cpp:76-85`); the library then checks the
//! exact length the first byte names.
//!
//! ```
//! use xrpl_core::crypto::{shrincs, KeyType, Keypair, Seed};
//!
//! // xrpld's account vector (Shrincs.cpp:450-459).
//! let seed = Seed::from_base58_with_type("snMwVWs2hZzfDUF3p2tHZ3EgmyhFs", KeyType::Shrincs)?;
//! let keys = Keypair::from_seed(&seed)?;
//! assert_eq!(
//!     hex::encode_upper(keys.public_key()),
//!     "F74526AC2F0C2CAEE6FD6CE52E362E8B09ADCB2C1D64112F1A037BBDC3659CAF3C758F54C69FB4F52AC9D82880941A69A2",
//! );
//! assert_eq!(keys.classic_address(), "rp4sjGtLGKoMGNri5vHmhx93U3hMW7gkAj");
//! let signature = keys.sign_message(b"STX\0...the fields...")?;
//! assert_eq!(signature.len(), shrincs::STATELESS_SIGNATURE_LEN);
//! assert!(shrincs::verify(keys.public_key(), b"STX\0...the fields...", &signature)?);
//! // Deterministic: the same message, the same signature.
//! assert_eq!(keys.sign_message(b"STX\0...the fields...")?, signature);
//! # Ok::<(), xrpl_core::CoreError>(())
//! ```
//!
//! ## Where the ledger takes these keys
//!
//! Only where the `QuantumShrincs` amendment is enabled ([`QUANTUM_SHRINCS`];
//! `enabledPublicKeyType`, `PublicKey.cpp:329`). A SHRINCS key may be an
//! account key, a regular key, a multi-signer, a `Batch` signer, a payment
//! channel key, and a validator's or list publisher's master or signing key
//! (`manifestKeysEnabled`, `Manifest.cpp:218-228`). It is never a node's
//! identity: a node signs a handshake per peer connection, too often for a
//! signature of 0.1 to 0.5 seconds, so `xrpld` gives a SHRINCS validator a
//! secp256k1 node key (`NodeIdentity.cpp:75-79`); this SDK has no node
//! identity to give. Its public key has both a `NodePublic` token (`sL…`,
//! 74 characters; how AlphaNet's validators are named) and an
//! `AccountPublic` token (`su…`, 74 characters), and its 82-byte secret key
//! both secret tokens (`h…`, 119 characters). A manifest of two SHRINCS keys signing
//! statelessly, with a 128-byte `Domain`, is at most 11,802 bytes, the bound
//! `xrpld` sets for a manifest in a validator list
//! ([`MAX_LISTED_MANIFEST_LEN`]). The keys add no transaction type, field,
//! ledger entry or fee.
//!
//! ## The implementation
//!
//! The keys and signatures come from AppliedPQC's `shrincs-rs`, the
//! reference implementation of a draft, at the commit `xrpld` pins; its
//! authors say it has had no audit and is not for production. The tests
//! check it against the draft's own known answers and upstream's published
//! vectors (every row), against `xrpld`'s XRPL vectors (keys of each role
//! and a stateful signature at counter 0), against xrpl.js's fixture key,
//! and against every SHRINCS signature in AlphaNet's live validator list.

use crate::CoreError;
use sha2::{Digest, Sha512};

mod leaves;
pub use leaves::{stateful_counter, LeafCounter, StatefulSigner};
#[cfg(all(feature = "shrincs-leaf-file", any(unix, windows)))]
mod leaf_file;
#[cfg(all(feature = "shrincs-leaf-file", any(unix, windows)))]
pub use leaf_file::{LeafFile, LeafFileState};
use zeroize::{Zeroize, Zeroizing};

#[cfg(not(feature = "std"))]
use alloc::{string::String, vec::Vec};

/// The first byte of every SHRINCS public key on the ledger
/// (`kShrincsPublicKeyHeader`, `Protocol.h:722-724`): `F7`, then the 48-byte
/// SHRINCS public key.
///
/// ```
/// assert_eq!(xrpl_core::crypto::shrincs::PUBLIC_KEY_HEADER, 0xF7);
/// ```
pub const PUBLIC_KEY_HEADER: u8 = 0xF7;

/// The length of a SHRINCS public key on the ledger: 49 bytes,
/// [`PUBLIC_KEY_HEADER`] and `pk_seed ‖ sl_root ‖ sf_root`
/// (`PublicKey::kShrincsSize`). A `SigningPubKey` of this length has the VL
/// prefix `31`.
///
/// ```
/// assert_eq!(xrpl_core::crypto::shrincs::PUBLIC_KEY_LEN, 49);
/// ```
pub const PUBLIC_KEY_LEN: usize = 49;

/// The length of a SHRINCS secret key: 82 bytes, `sk_seed ‖ sk_prf ‖ pk_seed
/// ‖ sl_root ‖ structure ‖ sf_root`, with no header byte
/// (`SecretKey::kShrincsSize`). (xrpl.js writes it with an `F7` in front, 83
/// bytes; `xrpld`'s tokens and this SDK hold the 82.)
///
/// ```
/// assert_eq!(xrpl_core::crypto::shrincs::SECRET_KEY_LEN, 82);
/// ```
pub const SECRET_KEY_LEN: usize = 82;

/// The length of a SHRINCS seed, the input of key generation: `sk_seed ‖
/// sk_prf ‖ pk_seed`, 16 bytes each (`kShrincsSeedSize`). A
/// `[validator_token]`'s `validation_secret_key` is one.
///
/// ```
/// assert_eq!(xrpl_core::crypto::shrincs::SHRINCS_SEED_LEN, 48);
/// ```
pub const SHRINCS_SEED_LEN: usize = 48;

/// The length of every stateless SHRINCS signature, the only kind this
/// module makes (`PublicKey::kShrincsStatelessSignatureSize`): 5,777 bytes,
/// [`STATELESS_INDICATOR`] first.
///
/// ```
/// assert_eq!(xrpl_core::crypto::shrincs::STATELESS_SIGNATURE_LEN, 5777);
/// ```
pub const STATELESS_SIGNATURE_LEN: usize = 5777;

/// The length of the shortest SHRINCS signature: a stateful one at the
/// first leaf (`PublicKey::kShrincsMinSignatureSize`).
///
/// ```
/// assert_eq!(xrpl_core::crypto::shrincs::MIN_SIGNATURE_LEN, 548);
/// ```
pub const MIN_SIGNATURE_LEN: usize = 548;

/// The length of the longest stateful SHRINCS signature
/// (`PublicKey::kShrincsMaxStatefulSignatureSize`).
///
/// ```
/// assert_eq!(xrpl_core::crypto::shrincs::MAX_STATEFUL_SIGNATURE_LEN, 4619);
/// ```
pub const MAX_STATEFUL_SIGNATURE_LEN: usize = 4619;

/// The first byte of a stateless signature, `FF`. A stateful signature's
/// first byte is the height of its leaf, below 255.
///
/// ```
/// assert_eq!(xrpl_core::crypto::shrincs::STATELESS_INDICATOR, 0xFF);
/// ```
pub const STATELESS_INDICATOR: u8 = 0xFF;

/// The largest manifest `xrpld` takes in a validator list while
/// `QuantumShrincs` is enabled (`kMaxShrincsManifestBytes`,
/// `Manifest.h:280-302`): `Version` 4 + `Sequence` 5 + two 51-byte keys +
/// two stateless signatures (5,780 + 5,781 bytes with their field headers)
/// + a 128-byte `Domain` (130). A stateful master signature makes the
///   manifest smaller.
///
/// ```
/// assert_eq!(xrpl_core::crypto::shrincs::MAX_LISTED_MANIFEST_LEN, 11_802);
/// ```
pub const MAX_LISTED_MANIFEST_LEN: usize = 11_802;

/// The name of the amendment under which the XRP Ledger takes SHRINCS keys
/// (`QuantumShrincs`, AlphaNet; `features.macro:18`). Its ID
/// ([`amendment_id`](crate::hashes::amendment_id)) is what a ledger's
/// `Amendments` entry lists.
///
/// ```
/// use xrpl_core::crypto::shrincs::QUANTUM_SHRINCS;
/// use xrpl_core::hashes::amendment_id;
///
/// assert_eq!(amendment_id(QUANTUM_SHRINCS).to_string(),
///     "D95A1651167EC3C34C8B603B850C710B85EAA88FEF207D8405097064FE760B89");
/// ```
pub const QUANTUM_SHRINCS: &str = "QuantumShrincs";

/// Where the two structure bytes are in a secret key.
const STRUCTURE_OFFSET: usize = 64;

/// The role a seed's SHRINCS key plays. Each has its own tag, which SHA-512
/// takes before the seed, and its own fixed tree (`shrincs.h:33-41`;
/// `SecretKey.cpp:897-899`; the validator-keys tool's `SigningKeys.h:28`).
/// The same seed gives a different key in each.
///
/// ```
/// use xrpl_core::crypto::shrincs::Role;
///
/// assert_eq!(Role::Account.tag(), b"XRPL SHRINCS account");
/// assert_eq!(Role::Account.structure(), [0x00, 0x1F]);
/// assert_eq!(Role::ValidatorSigning.structure(), [0x00, 0x00]);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Role {
    /// An account key (`generateSecretKey`, `wallet_propose`, `sign` with a
    /// seed, xrpl.js's `deriveKeypair`): tag `XRPL SHRINCS account`, an
    /// unbalanced tree of depth 31 (`00 1F`).
    Account,
    /// A validator's signing key (`generateValidatorSecretKey`, from
    /// `[validation_seed]` or `validation_create`): tag `XRPL SHRINCS
    /// validator signing`, depth 0 (`00 00`), a tree with no stateful leaf.
    ValidatorSigning,
    /// A validator's master key as XRPLF's validator-keys tool makes it:
    /// tag `XRPL SHRINCS validator master`, `00 1F`.
    ValidatorMaster,
}

impl Role {
    /// The ASCII tag SHA-512 takes before the 16 seed bytes, with no length
    /// byte and no terminator.
    #[must_use]
    pub const fn tag(self) -> &'static [u8] {
        match self {
            Role::Account => b"XRPL SHRINCS account",
            Role::ValidatorSigning => b"XRPL SHRINCS validator signing",
            Role::ValidatorMaster => b"XRPL SHRINCS validator master",
        }
    }

    /// The structure bytes (shape, depth) of the role's tree: shape `00` is
    /// unbalanced, and depth `d` gives `d + 1` stateful leaves (none at
    /// depth 0).
    #[must_use]
    pub const fn structure(self) -> [u8; 2] {
        match self {
            Role::Account | Role::ValidatorMaster => [0x00, 0x1F],
            Role::ValidatorSigning => [0x00, 0x00],
        }
    }
}

/// Which path made a SHRINCS signature, read from its first bytes
/// ([`signature_path`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SignaturePath {
    /// A stateless signature: 5,777 bytes, `FF` first.
    Stateless,
    /// A stateful signature, from one leaf of the key's tree: the leaf's
    /// height (255 − its depth) and index, both in clear in the signature.
    Stateful {
        /// The first byte: 255 − the leaf's depth.
        leaf_height: u8,
        /// The leaf's index at its depth, big-endian in the bytes after `R`.
        leaf_index: u64,
    },
}

/// Whether `bytes` is a SHRINCS public key as `xrpld` recognises one: exactly
/// 49 bytes, the first `F7` (`publicKeyType`, `PublicKey.cpp:311-312`).
///
/// ```
/// use xrpl_core::crypto::shrincs::is_public_key;
///
/// let mut key = [0u8; 49];
/// key[0] = 0xF7;
/// assert!(is_public_key(&key));
/// key[0] = 0xF6;
/// assert!(!is_public_key(&key));
/// assert!(!is_public_key(&[0xF7; 48]));
/// ```
#[must_use]
pub fn is_public_key(bytes: &[u8]) -> bool {
    bytes.len() == PUBLIC_KEY_LEN && bytes.first() == Some(&PUBLIC_KEY_HEADER)
}

/// Whether a signature of `len` bytes may be a SHRINCS signature: 548 to
/// 4,619 bytes (stateful) or exactly 5,777 (stateless), the check `xrpld`
/// makes before it reads a byte (`shrincsVerify`, `shrincs_keys.cpp:76-85`;
/// the peer pre-check, `PeerImp.cpp:132-137`).
///
/// ```
/// use xrpl_core::crypto::shrincs::is_signature_len;
///
/// assert!(is_signature_len(548) && is_signature_len(4619) && is_signature_len(5777));
/// for len in [0, 547, 4620, 5776, 5778] {
///     assert!(!is_signature_len(len));
/// }
/// ```
#[must_use]
pub fn is_signature_len(len: usize) -> bool {
    (MIN_SIGNATURE_LEN..=MAX_STATEFUL_SIGNATURE_LEN).contains(&len)
        || len == STATELESS_SIGNATURE_LEN
}

/// The path that made `signature`, and for a stateful one its leaf, read
/// from its first bytes; `None` if it is not of a length [`is_signature_len`]
/// takes or too short for its index. It says nothing about whether the
/// signature verifies.
///
/// For the account and master keys' tree (unbalanced, depth 31), counter
/// `k` < 31 is the leaf of index 1 at height 254 − `k`, and counter 31 the
/// leaf of index 0 at height 224 (the draft's `shrincs_sf_leaf_select`).
///
/// ```
/// use xrpl_core::crypto::shrincs::{signature_path, SignaturePath};
///
/// let mut stateful = vec![0u8; 548];
/// stateful[0] = 0xFE; // height 254: depth 1, one index byte
/// stateful[17] = 1;
/// assert_eq!(
///     signature_path(&stateful),
///     Some(SignaturePath::Stateful { leaf_height: 0xFE, leaf_index: 1 }),
/// );
/// let mut stateless = vec![0u8; 5777];
/// stateless[0] = 0xFF;
/// assert_eq!(signature_path(&stateless), Some(SignaturePath::Stateless));
/// assert_eq!(signature_path(&stateless[..5776]), None);
/// ```
#[must_use]
pub fn signature_path(signature: &[u8]) -> Option<SignaturePath> {
    if !is_signature_len(signature.len()) {
        return None;
    }
    let leaf_height = *signature.first()?;
    if leaf_height == STATELESS_INDICATOR {
        return (signature.len() == STATELESS_SIGNATURE_LEN).then_some(SignaturePath::Stateless);
    }
    // After the height and the 16-byte R: ceil(min(depth, 64) / 8) index bytes.
    let depth = usize::from(STATELESS_INDICATOR - leaf_height);
    let index_len = depth.min(64).div_ceil(8);
    let index = signature.get(17..17 + index_len)?;
    let leaf_index = index
        .iter()
        .fold(0u64, |acc, byte| (acc << 8) | u64::from(*byte));
    Some(SignaturePath::Stateful {
        leaf_height,
        leaf_index,
    })
}

/// The 48-byte SHRINCS seed a 16-byte XRPL seed gives in a role:
/// SHA-512(`role.tag()` ‖ seed), the first 48 bytes, in a buffer wiped on
/// drop (`shrincsSecretKey`, `shrincs_keys.cpp:49-59`).
///
/// ```
/// use xrpl_core::crypto::shrincs::{shrincs_seed, Role};
///
/// let seed = shrincs_seed(&[0; 16], Role::Account);
/// assert_eq!(seed.len(), 48);
/// assert_ne!(*seed, *shrincs_seed(&[0; 16], Role::ValidatorSigning));
/// ```
#[must_use]
pub fn shrincs_seed(seed: &[u8; 16], role: Role) -> Zeroizing<[u8; SHRINCS_SEED_LEN]> {
    let mut hasher = Sha512::new();
    hasher.update(role.tag());
    hasher.update(seed);
    let mut full = hasher.finalize();
    let digest: &mut [u8] = full.as_mut();
    let mut out = Zeroizing::new([0u8; SHRINCS_SEED_LEN]);
    for (out, byte) in out.iter_mut().zip(digest.iter()) {
        *out = *byte;
    }
    digest.zeroize();
    out
}

/// Derive the SHRINCS account key pair of a 16-byte XRPL seed, as `xrpld`'s
/// `generateKeyPair(KeyType::Shrincs, seed)` and xrpl.js's `deriveKeypair`
/// do: [`Role::Account`]. Returns the 82-byte secret key, in a buffer wiped
/// on drop, and the 49-byte public key.
///
/// ```
/// use xrpl_core::crypto::shrincs;
///
/// // xrpl.js's fixture seed sp6JdwovBCsiwnMhXuvZGZtPUoGVj: entropy 00..0F.
/// let seed = [0u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
/// let (secret, public_key) = shrincs::derive_keypair(&seed)?;
/// assert_eq!(
///     hex::encode_upper(&public_key),
///     "F7B6634E0CC6D85B10662ED7FD042A993AEE8FD3DC98C1C4A6BF98B47D06E86E448C8C174D13B73B013757E9ECCE4CE8BC",
/// );
/// assert_eq!(secret[64..66], [0x00, 0x1F]);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// None in practice: every seed gives a key pair (the `Result` matches the
/// other key types' `derive_keypair`).
pub fn derive_keypair(seed: &[u8; 16]) -> Result<(Zeroizing<Vec<u8>>, Vec<u8>), CoreError> {
    derive_role_keypair(seed, Role::Account)
}

/// Derive the SHRINCS key pair of a 16-byte XRPL seed in `role`: the
/// role's [`shrincs_seed`] and its structure. Returns the 82-byte secret
/// key, in a buffer wiped on drop, and the 49-byte public key.
///
/// ```
/// use xrpl_core::crypto::{shrincs, KeyType, Seed};
///
/// // xrpld's validator signing vector (Shrincs.cpp:461-466).
/// let seed = Seed::from_base58_with_type("shUwVw52ofnCUX5m7kPTKzJdr4HEH", KeyType::Shrincs)?;
/// let (_, public_key) = shrincs::derive_role_keypair(seed.as_bytes(), shrincs::Role::ValidatorSigning)?;
/// assert_eq!(
///     hex::encode_upper(public_key),
///     "F7439F5C5A1EC5D836F576D0D7049AFDFC9864573E8C9C49F138937FBB10739313103CC30E26F9C295457E72FEBCAB4722",
/// );
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// None in practice (see [`derive_keypair`]).
pub fn derive_role_keypair(
    seed: &[u8; 16],
    role: Role,
) -> Result<(Zeroizing<Vec<u8>>, Vec<u8>), CoreError> {
    keypair_from_shrincs_seed(shrincs_seed(seed, role).as_slice(), role.structure())
}

/// The depth-0 SHRINCS key pair of a `[validator_token]`'s
/// `validation_secret_key`, which is the 48-byte SHRINCS seed of the
/// validator's signing key (`shrincsValidatorSecretKey`,
/// `SecretKey.cpp:1020-1027`; `loadValidatorToken`, `Manifest.cpp:447-454`).
///
/// ```
/// use xrpl_core::crypto::shrincs;
///
/// // xrpld's token vector: the SHRINCS seed 00 01 .. 2F (Shrincs.cpp:468-471).
/// let seed: Vec<u8> = (0..48).collect();
/// let (_, public_key) = shrincs::validator_token_keypair(&seed)?;
/// assert_eq!(
///     hex::encode_upper(public_key),
///     "F7202122232425262728292A2B2C2D2E2F017BD5A63A0EC4689A6E7AB02A58182B5E9F327B1A1F0911749BD72E9C504663",
/// );
/// assert!(shrincs::validator_token_keypair(&seed[..47]).is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `shrincs_seed` is not 48 bytes.
pub fn validator_token_keypair(
    shrincs_seed: &[u8],
) -> Result<(Zeroizing<Vec<u8>>, Vec<u8>), CoreError> {
    keypair_from_shrincs_seed(shrincs_seed, Role::ValidatorSigning.structure())
}

/// A [`Keypair`](super::Keypair) of a seed's SHRINCS key in `role`
/// ([`Keypair::from_seed`](super::Keypair::from_seed) gives the
/// [`Role::Account`] key). It signs and verifies as any SHRINCS key pair.
///
/// ```
/// use xrpl_core::crypto::{shrincs, KeyType, Keypair, Seed};
///
/// let seed = Seed::from_bytes([3; 16], KeyType::Shrincs);
/// let account = Keypair::from_seed(&seed)?;
/// assert_eq!(shrincs::keypair(&seed, shrincs::Role::Account)?.public_key(), account.public_key());
/// let signing = shrincs::keypair(&seed, shrincs::Role::ValidatorSigning)?;
/// assert_ne!(signing.public_key(), account.public_key());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidSeed`] if `seed` is not a [`KeyType::Shrincs`](crate::address::KeyType::Shrincs)
/// seed.
pub fn keypair(seed: &super::Seed, role: Role) -> Result<super::Keypair, CoreError> {
    if seed.key_type() != crate::address::KeyType::Shrincs {
        return Err(CoreError::InvalidSeed(String::from(
            "a SHRINCS key pair needs a seed of key type shrincs",
        )));
    }
    let (secret, public_key) = derive_role_keypair(seed.as_bytes(), role)?;
    Ok(super::Keypair::from_shrincs_parts(secret, public_key))
}

/// The key pair of a 48-byte SHRINCS seed and a tree's two structure bytes:
/// `shrincs_keygen` (`shrincsSecretKey`, `shrincs_keys.cpp:33-47`).
fn keypair_from_shrincs_seed(
    shrincs_seed: &[u8],
    structure: [u8; 2],
) -> Result<(Zeroizing<Vec<u8>>, Vec<u8>), CoreError> {
    let seed: &[u8; SHRINCS_SEED_LEN] =
        shrincs_seed
            .try_into()
            .map_err(|_| CoreError::InvalidKeyLength {
                expected: SHRINCS_SEED_LEN,
                got: shrincs_seed.len(),
            })?;
    let structure = xrpl_shrincs::Structure::from_bytes(structure).map_err(|_| {
        CoreError::ValidationError(String::from(
            "not a SHRINCS tree structure: a shape byte the draft does not define, or a balanced \
             tree deeper than 64",
        ))
    })?;
    let (mut secret, public_key) = xrpl_shrincs::keygen(seed, structure).map_err(|_| {
        CoreError::ValidationError(String::from(
            "a SHRINCS tree of more than 2^16 leaves, which xrpld does not generate",
        ))
    })?;
    let out = Zeroizing::new(secret.to_vec());
    secret.zeroize();
    Ok((out, with_header(&public_key)))
}

/// `F7` ‖ the 48-byte SHRINCS public key.
fn with_header(public_key: &[u8; 48]) -> Vec<u8> {
    let mut out = Vec::with_capacity(PUBLIC_KEY_LEN);
    out.push(PUBLIC_KEY_HEADER);
    out.extend_from_slice(public_key);
    out
}

/// The 49-byte public key of an 82-byte SHRINCS secret key, as `xrpld`'s
/// `derivePublicKey` computes it (`shrincsPublicKey`,
/// `shrincs_keys.cpp:87-110`): the secret key is generated again from its
/// first 48 bytes and its structure bytes, and must equal the one given,
/// all 82 bytes. Its PRF key (bytes 16 to 31) only randomizes signatures and
/// enters no root, so any PRF key passes, with the same public key: in
/// `xrpld` too.
///
/// ```
/// use xrpl_core::crypto::{shrincs, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([7; 16], KeyType::Shrincs))?;
/// assert_eq!(shrincs::public_key(keys.private_key())?, keys.public_key());
/// // A changed sf_root (byte 66) or depth (byte 65) is refused (Shrincs.cpp:663-676).
/// for offset in [66, 65] {
///     let mut damaged = keys.private_key().to_vec();
///     damaged[offset] ^= 1;
///     assert!(shrincs::public_key(&damaged).is_err());
/// }
/// assert!(shrincs::public_key(&[0; 32]).is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `private_key` is not 82 bytes;
/// [`CoreError::SigningFailed`] if it is not the secret key its seed and
/// structure give. The message never holds a byte of the key.
pub fn public_key(private_key: &[u8]) -> Result<Vec<u8>, CoreError> {
    let not_shrincs = || {
        CoreError::SigningFailed(String::from(
            "not a SHRINCS secret key: generated again from its seed and structure, it differs",
        ))
    };
    if private_key.len() != SECRET_KEY_LEN {
        return Err(CoreError::InvalidKeyLength {
            expected: SECRET_KEY_LEN,
            got: private_key.len(),
        });
    }
    let seed = private_key
        .get(..SHRINCS_SEED_LEN)
        .ok_or_else(not_shrincs)?;
    let structure: [u8; 2] = private_key
        .get(STRUCTURE_OFFSET..STRUCTURE_OFFSET + 2)
        .and_then(|s| s.try_into().ok())
        .ok_or_else(not_shrincs)?;
    let (again, public_key) =
        keypair_from_shrincs_seed(seed, structure).map_err(|_| not_shrincs())?;
    // Every byte compared, whatever differs first.
    let differs = again
        .iter()
        .zip(private_key)
        .fold(0u8, |acc, (a, b)| acc | (a ^ b));
    if differs != 0 {
        return Err(not_shrincs());
    }
    Ok(public_key)
}

/// Sign `message` with an 82-byte SHRINCS secret key, as `xrpld`'s `sign`
/// does for a `shrincs` key (`SecretKey.cpp:725-729`): the stateless path
/// over SHA-512Half of `message`, with an empty context and no added
/// randomness. Returns the 5,777-byte signature, the same one every time.
///
/// For XRPL signing data (a transaction, a multi-signature, a `Batch`
/// signature, a payment channel claim, a manifest), `message` is the
/// signing data; [`Keypair::sign_message`](super::Keypair::sign_message)
/// and every signing function of the crate sign this way with a SHRINCS key.
/// It needs no random source, so it signs without the `std` feature too.
///
/// As in `xrpld`, the secret key is not checked against its roots here (a
/// [`Keypair`](super::Keypair) checks that when it is made): a key whose
/// roots are wrong gives a signature that does not verify.
///
/// ```
/// use xrpl_core::crypto::{sha512_half, shrincs, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([5; 16], KeyType::Shrincs))?;
/// let signature = shrincs::sign(keys.private_key(), b"pay 10 XRP")?;
/// assert_eq!(signature[0], shrincs::STATELESS_INDICATOR);
/// // The message signed is SHA-512Half of the data.
/// assert_eq!(shrincs::sign_digest(keys.private_key(), &sha512_half(b"pay 10 XRP"))?, signature);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `private_key` is not 82 bytes;
/// [`CoreError::SigningFailed`] if its structure bytes name no tree.
pub fn sign(private_key: &[u8], message: &[u8]) -> Result<Vec<u8>, CoreError> {
    sign_stateless(private_key, &super::sha512_half(message))
}

/// Sign a 32-byte digest with an 82-byte SHRINCS secret key, as `xrpld`'s
/// `signDigest` does for a `shrincs` key (`SecretKey.cpp:577-578`): the 32
/// bytes are the message (stateless, empty context, deterministic). This is
/// how a validation and a consensus proposal are signed; [`sign`] over data
/// signs SHA-512Half of it, the same 32 bytes.
///
/// ```
/// use xrpl_core::crypto::{sha512_half, shrincs, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([6; 16], KeyType::Shrincs))?;
/// let digest = sha512_half(b"VAL\0...the validation's fields...");
/// let signature = shrincs::sign_digest(keys.private_key(), &digest)?;
/// assert!(shrincs::verify_digest(keys.public_key(), &digest, &signature)?);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// As [`sign`].
pub fn sign_digest(private_key: &[u8], digest: &[u8; 32]) -> Result<Vec<u8>, CoreError> {
    sign_stateless(private_key, digest)
}

/// `shrincs_sign` on the stateless path over `message` itself
/// (`sign_stateless`, `crates/shrincs/src/lib.rs:53-64`).
fn sign_stateless(private_key: &[u8], message: &[u8]) -> Result<Vec<u8>, CoreError> {
    let key: &[u8; SECRET_KEY_LEN] =
        private_key
            .try_into()
            .map_err(|_| CoreError::InvalidKeyLength {
                expected: SECRET_KEY_LEN,
                got: private_key.len(),
            })?;
    let signature = xrpl_shrincs::sign(message, &[], key, None, None).map_err(|_| {
        CoreError::SigningFailed(String::from(
            "not a SHRINCS secret key: its structure bytes name no tree",
        ))
    })?;
    if signature.len() != STATELESS_SIGNATURE_LEN {
        return Err(CoreError::SigningFailed(String::from(
            "a stateless SHRINCS signature is 5777 bytes",
        )));
    }
    Ok(signature)
}

/// Whether `signature` is a 49-byte SHRINCS `public_key`'s signature over
/// `message`, of either path, as `xrpld`'s `verify` checks it for a
/// `shrincs` key (`PublicKey.cpp:610-612`, then `shrincsVerify`): the
/// message is SHA-512Half of `message`, the context empty. A signature of a
/// length [`is_signature_len`] refuses is `Ok(false)` before anything is
/// hashed. Never panics.
///
/// ```
/// use xrpl_core::crypto::{shrincs, KeyType, Keypair, Seed};
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([8; 16], KeyType::Shrincs))?;
/// let signature = keys.sign_message(b"pay 10 XRP")?;
/// assert!(shrincs::verify(keys.public_key(), b"pay 10 XRP", &signature)?);
/// assert!(!shrincs::verify(keys.public_key(), b"pay 99 XRP", &signature)?);
/// // Lengths xrpld refuses (Shrincs.cpp:637-647).
/// for len in [0, 547, 4620, 5776] {
///     assert!(!shrincs::verify(keys.public_key(), b"pay 10 XRP", &signature[..len])?);
/// }
/// // A 49-byte key with another first byte is no SHRINCS key.
/// let mut other = keys.public_key().to_vec();
/// other[0] = 0xF6;
/// assert!(shrincs::verify(&other, b"pay 10 XRP", &signature).is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidKeyLength`] if `public_key` is not 49 bytes;
/// [`CoreError::ValidationError`] if its first byte is not `F7`.
pub fn verify(public_key: &[u8], message: &[u8], signature: &[u8]) -> Result<bool, CoreError> {
    verify_digest(public_key, &super::sha512_half(message), signature)
}

/// Whether `signature` is a 49-byte SHRINCS `public_key`'s signature over a
/// 32-byte digest, of either path, as `xrpld`'s `verifyDigest` checks it
/// (`PublicKey.cpp:432-433`): a validation's, a proposal's, or (the same
/// bytes) [`verify`]'s SHA-512Half of data.
///
/// # Errors
///
/// As [`verify`].
pub fn verify_digest(
    public_key: &[u8],
    digest: &[u8; 32],
    signature: &[u8],
) -> Result<bool, CoreError> {
    Ok(verify_raw(checked_key(public_key)?, digest, signature))
}

/// The 48 bytes after the `F7` of a SHRINCS public key.
fn checked_key(public_key: &[u8]) -> Result<&[u8; 48], CoreError> {
    if public_key.len() != PUBLIC_KEY_LEN {
        return Err(CoreError::InvalidKeyLength {
            expected: PUBLIC_KEY_LEN,
            got: public_key.len(),
        });
    }
    if !is_public_key(public_key) {
        return Err(CoreError::ValidationError(String::from(
            "not a SHRINCS public key: a 49-byte key of this kind starts 0xF7",
        )));
    }
    public_key
        .get(1..)
        .and_then(|k| k.try_into().ok())
        .ok_or(CoreError::InvalidKeyLength {
            expected: PUBLIC_KEY_LEN,
            got: public_key.len(),
        })
}

/// `xrpld`'s length gate, then `shrincs_verify` over `message` itself with
/// an empty context.
fn verify_raw(public_key: &[u8; 48], message: &[u8], signature: &[u8]) -> bool {
    is_signature_len(signature.len()) && xrpl_shrincs::verify(message, signature, &[], public_key)
}

/// Not part of the API: what the draft's test vectors need, and nothing
/// XRPL does. Hidden from the documentation and outside the SemVer
/// promise; it may change or go in any release. It has no stateful signing:
/// that is [`StatefulSigner`]'s alone.
#[doc(hidden)]
pub mod test_vectors {
    use super::{CoreError, Zeroizing, SHRINCS_SEED_LEN};
    #[cfg(not(feature = "std"))]
    use alloc::vec::Vec;

    /// `shrincs_keygen` of a 48-byte SHRINCS seed and any structure up to
    /// 2^16 leaves: the 82-byte secret key and the 49-byte public key (`F7`
    /// first).
    ///
    /// # Errors
    ///
    /// For a seed that is not 48 bytes, or a structure the draft does not
    /// define or of more than 2^16 leaves.
    pub fn keygen(
        seed: &[u8; SHRINCS_SEED_LEN],
        structure: [u8; 2],
    ) -> Result<(Zeroizing<Vec<u8>>, Vec<u8>), CoreError> {
        super::keypair_from_shrincs_seed(seed, structure)
    }

    /// A stateless signature over `message` itself (no SHA-512Half),
    /// deterministic, empty context: the draft's stateless vector rows.
    ///
    /// # Errors
    ///
    /// As [`sign`](super::sign).
    pub fn sign_stateless_raw(private_key: &[u8], message: &[u8]) -> Result<Vec<u8>, CoreError> {
        super::sign_stateless(private_key, message)
    }

    /// `xrpld`'s length gate, then `shrincs_verify` over `message` itself
    /// (no SHA-512Half), empty context, against a 49-byte key.
    ///
    /// # Errors
    ///
    /// As [`verify`](super::verify) for the key.
    pub fn verify_raw(
        public_key: &[u8],
        message: &[u8],
        signature: &[u8],
    ) -> Result<bool, CoreError> {
        Ok(super::verify_raw(
            super::checked_key(public_key)?,
            message,
            signature,
        ))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn the_role_seeds_are_sha512_of_tag_and_seed() {
        for role in [Role::Account, Role::ValidatorSigning, Role::ValidatorMaster] {
            let mut hasher = Sha512::new();
            hasher.update(role.tag());
            hasher.update([9u8; 16]);
            let full = hasher.finalize();
            assert_eq!(shrincs_seed(&[9; 16], role).as_slice(), &full[..48]);
        }
    }

    #[test]
    fn a_depth_zero_key_signs_statelessly_and_has_no_stateful_leaf() {
        let (secret, public_key) = derive_role_keypair(&[4; 16], Role::ValidatorSigning).unwrap();
        assert_eq!(&secret[64..66], &[0x00, 0x00]);
        let signature = sign(&secret, b"m").unwrap();
        assert_eq!(signature_path(&signature), Some(SignaturePath::Stateless));
        assert!(verify(&public_key, b"m", &signature).unwrap());
        // The structure must name a tree: a shape byte of 2 does not.
        let mut bad = secret.to_vec();
        bad[64] = 2;
        assert!(matches!(sign(&bad, b"m"), Err(CoreError::SigningFailed(_))));
        assert!(public_key_is_refused(&bad));
    }

    fn public_key_is_refused(secret: &[u8]) -> bool {
        matches!(public_key(secret), Err(CoreError::SigningFailed(_)))
    }

    #[test]
    fn signatures_of_arbitrary_bytes_are_refused_not_a_panic() {
        let (_, public_key) = derive_keypair(&[12; 16]).unwrap();
        for len in [548, 549, 580, 4619, 5777] {
            for fill in [0x00, 0x5A, 0xFE, 0xFF] {
                assert!(!verify(&public_key, b"m", &vec![fill; len]).unwrap());
            }
        }
        for len in [0, 1, 32, 48, 50, 98] {
            assert!(matches!(
                verify(&vec![0xF7; len], b"m", &[0; 5777]),
                Err(CoreError::InvalidKeyLength { expected: 49, got }) if got == len
            ));
        }
    }
}
