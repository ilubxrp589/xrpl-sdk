//! Stateful SHRINCS signatures: one leaf of the key's tree per signature,
//! never the same leaf twice. The rules are in the [module
//! documentation](super#stateful-signatures-one-leaf-each-never-twice).

use super::{
    checked_key, sign_stateless, signature_path, verify_raw, SignaturePath, SECRET_KEY_LEN,
    STRUCTURE_OFFSET,
};
use crate::address::KeyType;
use crate::crypto::{sha512_half, Keypair, SigningKey};
use crate::CoreError;
#[cfg(not(feature = "std"))]
use alloc::{format, string::String, vec::Vec};
#[cfg(target_has_atomic = "32")]
use core::sync::atomic::{AtomicU32, Ordering};
use xrpl_shrincs::fxmss::leaf_select;
use xrpl_shrincs::params::FXMSS_SHAPE_UNBALANCED;
use xrpl_shrincs::Structure;

/// A durable count of the stateful leaves one SHRINCS key has used: the
/// one thing stateful signing depends on.
///
/// A [`StatefulSigner`] asks it for a counter value before every stateful
/// signature, and signs with the leaf that value names. Two signatures
/// under one leaf let anyone who sees both forge others, so an
/// implementation must keep these promises:
///
/// * [`reserve`](Self::reserve) never returns a value it returned before
///   for this key: not after a crash, a power cut or a restart, and not to
///   another thread or process. The new count is on durable storage
///   **before** `reserve` returns (a value reserved and never used is a
///   leaf lost, which is safe; a value used twice is not).
/// * It is the only counter for this key: not a copy, not a backup
///   restored, not a second counter for the same seed on another machine.
///   No code can check this; whoever runs the key must.
/// * When it is not sure, it fails: an error stops the signature, and the
///   key can still sign statelessly with its [`Keypair`].
///
/// `shrincs::LeafFile` (the `shrincs-leaf-file` feature) is one
/// that keeps the count in a file; a database row or a hardware counter
/// can be another.
pub trait LeafCounter {
    /// The 49-byte public key (`F7` first) this counter counts for.
    fn public_key(&self) -> &[u8];

    /// Reserve the next counter value durably and return it, or `Ok(None)`
    /// once `budget` values have been reserved (the key's stateful leaves
    /// are all used; the signer falls back to a stateless signature). The
    /// new count must be on durable storage before this returns.
    ///
    /// # Errors
    ///
    /// Whenever the count cannot be read or written with certainty; the
    /// signer then signs nothing.
    fn reserve(&self, budget: u64) -> Result<Option<u64>, CoreError>;

    /// The next value [`reserve`](Self::reserve) would return, without
    /// reserving it: for display.
    ///
    /// # Errors
    ///
    /// When the count cannot be read with certainty.
    fn next(&self) -> Result<u64, CoreError>;
}

impl<T: LeafCounter + ?Sized> LeafCounter for &T {
    fn public_key(&self) -> &[u8] {
        T::public_key(self)
    }

    fn reserve(&self, budget: u64) -> Result<Option<u64>, CoreError> {
        T::reserve(self, budget)
    }

    fn next(&self) -> Result<u64, CoreError> {
        T::next(self)
    }
}

/// A SHRINCS key that signs on the **stateful** path while its tree has
/// leaves left: 548 to 1,031 bytes for an account key (32 leaves), against
/// 5,777 for a stateless signature. After the last leaf it signs
/// statelessly, as [`Keypair`] always does.
///
/// It is a [`SigningKey`], so every signing function of the crate takes it:
/// a transaction, a multi-signature, a `Batch` signature, a payment channel
/// claim. What it signs is what a SHRINCS [`Keypair`] signs (SHA-512Half of
/// the signing data, or a 32-byte digest itself with
/// [`sign_digest`](Self::sign_digest)), and `xrpld` verifies either path
/// against the same public key.
///
/// Each signature takes these steps, in this order, and stops at the first
/// that fails, releasing nothing:
///
/// 1. the counter reserves a value durably ([`LeafCounter::reserve`]);
/// 2. the value must be one the key has a leaf for, and one this signer has
///    not been handed before (a check of the counter, in this process);
/// 3. the leaf it names signs;
/// 4. the signature must be stateful, at that leaf, and verify against the
///    public key.
///
/// A crash after step 1 loses that leaf and never reuses it. Unlike a
/// stateless signature, a stateful one is not repeatable: signing the same
/// transaction twice takes two leaves and gives two signatures, so two
/// transaction IDs (only one can apply, as for any transaction signed twice
/// with one `Sequence`).
///
/// ```
/// use std::sync::Mutex;
/// use xrpl_core::crypto::shrincs::{self, LeafCounter, StatefulSigner};
/// use xrpl_core::crypto::{sign_transaction, verify_transaction, KeyType, Keypair, Seed};
/// use xrpl_core::CoreError;
///
/// /// A counter in memory: for this example only. A real one is durable
/// /// (see `LeafCounter`), such as `shrincs::LeafFile`.
/// struct InMemory(Vec<u8>, Mutex<u64>);
/// impl LeafCounter for InMemory {
///     fn public_key(&self) -> &[u8] {
///         &self.0
///     }
///     fn reserve(&self, budget: u64) -> Result<Option<u64>, CoreError> {
///         let mut next = self.1.lock().unwrap();
///         if *next >= budget {
///             return Ok(None);
///         }
///         *next += 1;
///         Ok(Some(*next - 1))
///     }
///     fn next(&self) -> Result<u64, CoreError> {
///         Ok(*self.1.lock().unwrap())
///     }
/// }
///
/// let keys = Keypair::from_seed(&Seed::from_bytes([9; 16], KeyType::Shrincs))?;
/// let account = keys.classic_address();
/// let counter = InMemory(keys.public_key().to_vec(), Mutex::new(0));
/// let signer = StatefulSigner::new(keys, counter)?;
/// assert_eq!(signer.budget(), 32);
///
/// let tx = serde_json::json!({
///     "TransactionType": "Payment",
///     "Account": account,
///     "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "Amount": "1000000", "Fee": "20", "Sequence": 1,
/// });
/// let signed = sign_transaction(&tx, &signer)?;
/// let signature = hex::decode(signed["TxnSignature"].as_str().unwrap()).unwrap();
/// assert_eq!(signature.len(), 548); // leaf 0: the smallest
/// assert_eq!(shrincs::stateful_counter([0x00, 0x1F], &signature), Some(0));
/// assert!(verify_transaction(&signed)?);
/// assert_eq!(signer.remaining()?, 31);
/// # Ok::<(), CoreError>(())
/// ```
pub struct StatefulSigner<C: LeafCounter> {
    keypair: Keypair,
    counter: C,
    structure: Structure,
    budget: u64,
    /// One bit per leaf: set when the counter hands this signer its value.
    #[cfg(target_has_atomic = "32")]
    handed_out: Vec<AtomicU32>,
}

/// Bytes as upper-case hex, for `Debug`.
struct Hex<'a>(&'a [u8]);

impl core::fmt::Debug for Hex<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        self.0.iter().try_for_each(|b| write!(f, "{b:02X}"))
    }
}

/// The public key and the budget; never the secret key or the counter.
impl<C: LeafCounter> core::fmt::Debug for StatefulSigner<C> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("StatefulSigner")
            .field("public_key", &Hex(self.keypair.public_key()))
            .field("budget", &self.budget)
            .finish_non_exhaustive()
    }
}

fn refused(what: String) -> CoreError {
    CoreError::SigningFailed(what)
}

impl<C: LeafCounter> StatefulSigner<C> {
    /// A stateful signer of a SHRINCS key pair and the counter of its leaves.
    ///
    /// # Errors
    ///
    /// [`CoreError::SigningFailed`] if `keypair` is not a SHRINCS key pair,
    /// if `counter` counts for another public key, or if the key's tree has
    /// no stateful leaf (a validator signing key, depth 0: it signs
    /// statelessly only) or more than 2^16 leaves.
    pub fn new(keypair: Keypair, counter: C) -> Result<Self, CoreError> {
        if keypair.key_type() != KeyType::Shrincs {
            return Err(refused(String::from(
                "a stateful signer takes a SHRINCS key pair",
            )));
        }
        if counter.public_key() != keypair.public_key() {
            return Err(refused(String::from(
                "the leaf counter counts for another public key than this key pair's",
            )));
        }
        let structure = keypair
            .private_key()
            .get(STRUCTURE_OFFSET..STRUCTURE_OFFSET + 2)
            .and_then(|s| <[u8; 2]>::try_from(s).ok())
            .and_then(|s| Structure::from_bytes(s).ok())
            .ok_or_else(|| refused(String::from("not a SHRINCS secret key")))?;
        if structure.leaves() > u128::from(xrpl_shrincs::DEFAULT_MAX_LEAVES) {
            return Err(refused(String::from(
                "a SHRINCS tree of more than 2^16 leaves, which no XRPL key has",
            )));
        }
        // At most 2^16, so it fits.
        let budget = u64::try_from(structure.budget()).unwrap_or(0);
        if budget == 0 {
            return Err(refused(String::from(
                "this key's tree has no stateful leaf (depth 0, a validator signing key): it \
                 signs statelessly only, with its Keypair",
            )));
        }
        Ok(Self {
            keypair,
            counter,
            structure,
            budget,
            #[cfg(target_has_atomic = "32")]
            handed_out: (0..budget.div_ceil(32))
                .map(|_| AtomicU32::new(0))
                .collect(),
        })
    }

    /// The 49-byte public key.
    #[must_use]
    pub fn public_key(&self) -> &[u8] {
        self.keypair.public_key()
    }

    /// How many stateful signatures the key's tree allows in all: 32 for an
    /// account key (`00 1F`).
    #[must_use]
    pub fn budget(&self) -> u64 {
        self.budget
    }

    /// How many stateful signatures are left, by the counter's count.
    ///
    /// # Errors
    ///
    /// As [`LeafCounter::next`].
    pub fn remaining(&self) -> Result<u64, CoreError> {
        Ok(self.budget.saturating_sub(self.counter.next()?))
    }

    /// The leaf counter.
    #[must_use]
    pub fn counter(&self) -> &C {
        &self.counter
    }

    /// Sign XRPL signing data: SHA-512Half of `data`, on the stateful path
    /// while a leaf is left. The same as [`SigningKey::sign_signing_data`].
    ///
    /// # Errors
    ///
    /// The counter's error, or [`CoreError::SigningFailed`] when a step of
    /// the signature fails; nothing is released then.
    pub fn sign_message(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
        self.sign32(&sha512_half(data))
    }

    /// Sign a 32-byte digest itself (a manifest's or a validation's), on the
    /// stateful path while a leaf is left: as
    /// [`shrincs::sign_digest`](super::sign_digest) signs it statelessly.
    ///
    /// # Errors
    ///
    /// As [`sign_message`](Self::sign_message).
    pub fn sign_digest(&self, digest: &[u8; 32]) -> Result<Vec<u8>, CoreError> {
        self.sign32(digest)
    }

    fn sign32(&self, message: &[u8; 32]) -> Result<Vec<u8>, CoreError> {
        let secret: &[u8; SECRET_KEY_LEN] =
            self.keypair
                .private_key()
                .try_into()
                .map_err(|_| CoreError::InvalidKeyLength {
                    expected: SECRET_KEY_LEN,
                    got: self.keypair.private_key().len(),
                })?;
        // 1. Reserved, durably, before anything is signed.
        let Some(counter) = self.counter.reserve(self.budget)? else {
            return sign_stateless(secret, message);
        };
        // 2. A value the key has a leaf for, handed out once.
        if counter >= self.budget {
            return Err(refused(format!(
                "the leaf counter returned {counter}; this key has {} leaves (0 to {}); nothing \
                 was signed",
                self.budget,
                self.budget - 1
            )));
        }
        self.claim(counter)?;
        let (leaf_index, leaf_height) = leaf_select(self.structure, counter).ok_or_else(|| {
            refused(format!(
                "counter {counter} names no leaf of this key; nothing was signed"
            ))
        })?;
        // 3. The leaf signs.
        let signature =
            xrpl_shrincs::sign(message, &[], secret, Some(counter), None).map_err(|_| {
                refused(format!(
                    "SHRINCS stateful signing failed at counter {counter} (that leaf stays used)"
                ))
            })?;
        // 4. Stateful, at that leaf, and valid, or it is not released.
        if signature_path(&signature)
            != Some(SignaturePath::Stateful {
                leaf_height,
                leaf_index,
            })
        {
            return Err(refused(format!(
                "the signature at counter {counter} is not the stateful one its leaf names; not \
                 released"
            )));
        }
        if !verify_raw(checked_key(self.keypair.public_key())?, message, &signature) {
            return Err(refused(format!(
                "the signature at counter {counter} does not verify; not released"
            )));
        }
        Ok(signature)
    }

    /// Mark `counter` handed out to this signer; refuse it the second time.
    #[cfg(target_has_atomic = "32")]
    fn claim(&self, counter: u64) -> Result<(), CoreError> {
        let word = usize::try_from(counter / 32)
            .ok()
            .and_then(|w| self.handed_out.get(w))
            .ok_or_else(|| refused(format!("counter {counter} is past this key's leaves")))?;
        let bit = 1u32 << (counter % 32);
        if word.fetch_or(bit, Ordering::AcqRel) & bit != 0 {
            return Err(refused(format!(
                "the leaf counter handed out {counter} a second time; refused, nothing was signed"
            )));
        }
        Ok(())
    }

    #[cfg(not(target_has_atomic = "32"))]
    #[allow(clippy::unused_self, clippy::unnecessary_wraps)]
    fn claim(&self, _counter: u64) -> Result<(), CoreError> {
        Ok(())
    }
}

impl<C: LeafCounter> SigningKey for StatefulSigner<C> {
    fn public_key(&self) -> &[u8] {
        self.keypair.public_key()
    }

    fn sign_signing_data(&self, data: &[u8]) -> Result<Vec<u8>, CoreError> {
        self.sign_message(data)
    }
}

/// The counter value a stateful SHRINCS `signature` was made with, for a key
/// whose tree has the two `structure` bytes (`[0x00, 0x1F]` for an account
/// or validator master key), read from the leaf it names; `None` for a
/// stateless signature, or one whose leaf is not of that tree.
///
/// It reads the bytes and checks nothing else: run it over signatures the
/// ledger has already accepted, such as an account's history, to find the
/// counters its key has used (after a restore, say: the next safe value is
/// one past the highest).
///
/// ```
/// use xrpl_core::crypto::shrincs::stateful_counter;
///
/// // Counter 5 of an account key: the leaf of index 1 at height 249.
/// let mut signature = vec![0u8; 628];
/// signature[0] = 249;
/// signature[17] = 1;
/// assert_eq!(stateful_counter([0x00, 0x1F], &signature), Some(5));
/// // A stateless signature has no counter.
/// let mut stateless = vec![0u8; 5777];
/// stateless[0] = 0xFF;
/// assert_eq!(stateful_counter([0x00, 0x1F], &stateless), None);
/// ```
#[must_use]
pub fn stateful_counter(structure: [u8; 2], signature: &[u8]) -> Option<u64> {
    let Some(SignaturePath::Stateful {
        leaf_height,
        leaf_index,
    }) = signature_path(signature)
    else {
        return None;
    };
    let tree = Structure::from_bytes(structure).ok()?;
    let counter = if structure[0] == FXMSS_SHAPE_UNBALANCED {
        match leaf_index {
            1 => u64::from(254u8.checked_sub(leaf_height)?),
            0 => u64::from(tree.depth()),
            _ => return None,
        }
    } else {
        leaf_index
    };
    (leaf_select(tree, counter) == Some((leaf_index, leaf_height))).then_some(counter)
}
