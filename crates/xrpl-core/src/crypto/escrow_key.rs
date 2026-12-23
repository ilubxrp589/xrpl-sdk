//! Escrows a key releases (feature `pq`; experimental): the condition that names a key, and the fulfillment that key
//! signs, as XRPLF's `xrplf/escrow-key-condition` branch reads them (9e1d6a1f12, 16 December 2026; its
//! `EscrowKeyCondition` amendment is on no public network yet, AlphaNet included).
//!
//! Until now an escrow's `Condition` is a hash, and whoever learns the secret behind it can finish the escrow. Here it is
//! the hash of a public key: only a signature by that key finishes it, and the signature names one escrow of one network,
//! so it is of no use anywhere else. The key need not belong to an account.
//!
//! The condition names no algorithm. The branch takes any key of the server's own table: secp256k1 and Ed25519 there; with
//! XRPLF's post-quantum branches merged, theirs too. These functions make and check it for every key this build knows, but
//! for UOV: that key is always named by a reference, which verifies nothing by itself.
//!
//! ```
//! use xrpl_core::crypto::{escrow_key, Keypair, Seed};
//!
//! let keys = Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?)?;
//! // EscrowCreate: `Condition`.
//! let condition = escrow_key::condition(keys.public_key())?;
//! // EscrowFinish of the escrow that rDx69… made with sequence 84, on network 21,337: `Fulfillment`.
//! let owner = "rDx69ebzbowuqztksVDmZXjizTd12BVr4x";
//! let fulfillment = escrow_key::sign(21_337, owner, 84, &keys)?;
//! assert!(escrow_key::verify(21_337, owner, 84, &condition, &fulfillment)?);
//! // It finishes no other escrow.
//! assert!(!escrow_key::verify(21_337, owner, 85, &condition, &fulfillment)?);
//! # Ok::<(), xrpl_core::CoreError>(())
//! ```

use super::signing::verify_signing_data;
use super::signing_key::{checked_public_key, sign_with, SigningKey};
use crate::hashes::keylet;
use crate::CoreError;
use sha2::{Digest, Sha256};

/// `HashPrefix::EscrowCondition` ("ECD\0").
const PREFIX_ESCROW_CONDITION: [u8; 4] = *b"ECD\0";
/// The context tag of a key-signature condition and fulfillment (`Type::KeySignature`, 5), constructed.
const KEY_SIGNATURE: u8 = 0xA5;
/// The context tags of their two fields, primitive.
const FIRST: u8 = 0x80;
const SECOND: u8 = 0x81;

/// `value` as a DER element: its tag, its length in the fewest octets, its bytes.
fn der(tag: u8, value: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    match u8::try_from(value.len()) {
        Ok(short @ 0..=0x7F) => out.push(short),
        _ => {
            let octets = fewest_octets(value.len());
            // How many octets of length follow: at most the 8 of a `u64`.
            out.extend(u8::try_from(octets.len()).map(|n| 0x80 | n));
            out.extend_from_slice(&octets);
        }
    }
    out.extend_from_slice(value);
    out
}

/// A number, big-endian, without leading zeros (none for 0).
fn fewest_octets(n: usize) -> Vec<u8> {
    n.to_be_bytes()
        .into_iter()
        .skip_while(|b| *b == 0)
        .collect()
}

/// The element `tag` at the start of `bytes`, and what follows it: `parsePreamble` and `parseOctetString` of the branch,
/// which take a length written in more octets than it needs, but not zero in the long form.
fn element(tag: u8, bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (first, rest) = bytes.split_first()?;
    let (length, rest) = rest.split_first()?;
    if *first != tag {
        return None;
    }
    let (length, rest) = if length & 0x80 == 0 {
        (usize::from(*length), rest)
    } else {
        let (octets, rest) = rest.split_at_checked(usize::from(length & 0x7F))?;
        if octets.len() > size_of::<u64>() {
            return None;
        }
        let n = octets.iter().fold(0u64, |n, b| n << 8 | u64::from(*b));
        (usize::try_from(n).ok().filter(|n| *n != 0)?, rest)
    };
    rest.split_at_checked(length)
}

/// The condition of a key's bytes: the SHA-256 of the DER sequence that holds the key, and the key's size as the cost.
fn condition_of(public_key: &[u8]) -> Vec<u8> {
    let fingerprint = Sha256::digest(der(0x30, &der(FIRST, public_key)));
    let mut cost = fewest_octets(public_key.len());
    if cost.first().is_none_or(|b| b & 0x80 != 0) {
        // A DER integer is signed.
        cost.insert(0, 0);
    }
    der(
        KEY_SIGNATURE,
        &[der(FIRST, &fingerprint), der(SECOND, &cost)].concat(),
    )
}

/// What the key signs: "ECD\0" ‖ network ID ‖ the escrow's ledger key.
fn message(network_id: u32, owner: &str, sequence: u32) -> Result<Vec<u8>, CoreError> {
    let escrow = keylet::escrow(owner, sequence)?;
    Ok([
        &PREFIX_ESCROW_CONDITION[..],
        &network_id.to_be_bytes(),
        &escrow.0,
    ]
    .concat())
}

/// The key itself, not a reference to one.
fn inline_key(public_key: &[u8]) -> Result<&[u8], CoreError> {
    let key = checked_public_key(public_key)?;
    if super::pq_key::account_reference_key_id(key).is_some() {
        return Err(CoreError::SigningKeyFailed(
            "it is a reference to a key (F1 and a key id), and an escrow's condition holds a hash \
             of the key itself: pass the key"
                .into(),
        ));
    }
    Ok(key)
}

/// The `Condition` of an escrow that `public_key` releases, in hex: `EscrowCreate`'s, and the same again on `EscrowFinish`.
///
/// # Errors
///
/// [`CoreError::SigningKeyFailed`] for bytes that are no public key this build knows, for a weak Ed25519 key (anyone can sign
/// for it), and for a reference to a key (an account reference, a UOV key's).
pub fn condition(public_key: &[u8]) -> Result<String, CoreError> {
    Ok(hex::encode_upper(condition_of(inline_key(public_key)?)))
}

/// `key`'s `Fulfillment` for the escrow that `owner` made with `sequence` (the `OfferSequence` of its `EscrowFinish`; the
/// ticket's number when it was made with a ticket) on network `network_id`, in hex.
///
/// An `EscrowFinish` pays for its fulfillment by the byte: a base fee times 32 and one more for each 16 bytes
/// ([`transaction::cost`](crate::transaction::cost)), which a post-quantum signature makes a few thousand drops.
///
/// # Errors
///
/// Those of [`condition`] for the key, [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`) if `owner` is
/// not a classic address, and the key's own.
pub fn sign<K: SigningKey + ?Sized>(
    network_id: u32,
    owner: &str,
    sequence: u32,
    key: &K,
) -> Result<String, CoreError> {
    let public_key = inline_key(key.public_key())?;
    let signature = sign_with(key, &message(network_id, owner, sequence)?)?;
    let fields = [der(FIRST, public_key), der(SECOND, &signature)].concat();
    Ok(hex::encode_upper(der(KEY_SIGNATURE, &fields)))
}

/// Whether `fulfillment` finishes the escrow that `owner` made with `sequence` under `condition` on network `network_id`:
/// both are well formed, the fulfillment's key is the one the condition names, and its signature is good.
///
/// # Errors
///
/// [`CoreError::InvalidHex`] if either is not hex, and [`CoreError::InvalidAddress`] (or `InvalidBase58`,
/// `InvalidChecksum`) if `owner` is not a classic address. Anything malformed inside is `Ok(false)`, as it is for `xrpld`.
pub fn verify(
    network_id: u32,
    owner: &str,
    sequence: u32,
    condition: &str,
    fulfillment: &str,
) -> Result<bool, CoreError> {
    let read = |s: &str| hex::decode(s).map_err(|e| CoreError::InvalidHex(e.to_string()));
    let (condition, fulfillment) = (read(condition)?, read(fulfillment)?);
    let message = message(network_id, owner, sequence)?;
    let fields = || {
        let (inside, after) = element(KEY_SIGNATURE, &fulfillment)?;
        let (public_key, rest) = element(FIRST, inside)?;
        let (signature, end) = element(SECOND, rest)?;
        (after.is_empty() && end.is_empty()).then_some((public_key, signature))
    };
    let Some((public_key, signature)) = fields() else {
        return Ok(false);
    };
    // The one encoding of the key's condition: this build writes and compares it whole.
    if condition != condition_of(public_key) || inline_key(public_key).is_err() {
        return Ok(false);
    }
    Ok(verify_signing_data(public_key, &message, signature).unwrap_or(false))
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]
mod tests {
    use super::*;
    use crate::crypto::{KeyType, Keypair, Seed};
    use sha2::{Digest, Sha256};

    const OWNER: &str = "rDx69ebzbowuqztksVDmZXjizTd12BVr4x";
    const NETWORK: u32 = 21_337;

    fn key(n: u8, kind: KeyType) -> Keypair {
        Keypair::from_seed(&Seed::from_bytes([n; 16], kind)).unwrap()
    }

    fn kinds() -> Vec<KeyType> {
        vec![
            KeyType::Secp256k1,
            KeyType::Ed25519,
            KeyType::Dilithium,
            #[cfg(feature = "falcon")]
            KeyType::Falcon,
            #[cfg(feature = "mldsa65")]
            KeyType::MlDsa65,
            #[cfg(feature = "slhdsa")]
            KeyType::Sphincs,
            #[cfg(feature = "shrincs")]
            KeyType::Shrincs,
        ]
    }

    /// `KeySignature_test.cpp`, `testAlgorithms`: the condition is 39 bytes for a key under 128 bytes and 40 above, its cost
    /// is the key's size, its fingerprint the SHA-256 of the DER sequence that holds the key.
    #[test]
    fn a_condition_names_the_key_by_its_hash_and_size() {
        for (n, kind) in kinds().into_iter().enumerate() {
            let k = key(n as u8 + 1, kind);
            let pk = k.public_key();
            let c = hex::decode(condition(pk).unwrap()).unwrap();
            assert_eq!(c.len(), if pk.len() < 128 { 39 } else { 40 }, "{kind:?}");
            let der_len = |l: usize| match l {
                0..=127 => vec![l as u8],
                128..=255 => vec![0x81, l as u8],
                _ => vec![0x82, (l >> 8) as u8, l as u8],
            };
            let field = [&[0x80][..], &der_len(pk.len()), pk].concat();
            let hash = Sha256::digest([&[0x30][..], &der_len(field.len()), &field].concat());
            let cost = if pk.len() < 128 {
                vec![pk.len() as u8]
            } else {
                (pk.len() as u16).to_be_bytes().to_vec()
            };
            let fields = [&[0x80, 32][..], &hash, &[0x81, cost.len() as u8], &cost].concat();
            assert_eq!(
                c,
                [&[0xA5, fields.len() as u8][..], &fields].concat(),
                "{kind:?}"
            );
        }
    }

    /// Its signature is over `ECD\0`, the network and the escrow's key, and finishes that escrow alone.
    #[test]
    fn a_fulfillment_finishes_one_escrow_of_one_network() {
        for (n, kind) in kinds().into_iter().enumerate() {
            let k = key(n as u8 + 11, kind);
            let c = condition(k.public_key()).unwrap();
            let f = sign(NETWORK, OWNER, 84, &k).unwrap();
            assert!(verify(NETWORK, OWNER, 84, &c, &f).unwrap(), "{kind:?}");
            assert!(
                !verify(NETWORK - 1, OWNER, 84, &c, &f).unwrap(),
                "{kind:?}: another network"
            );
            assert!(
                !verify(NETWORK, OWNER, 85, &c, &f).unwrap(),
                "{kind:?}: another escrow"
            );
            assert!(
                !verify(NETWORK, "rLFtVprxUEfsH54eCWKsZrEQzMDsx1wqso", 84, &c, &f).unwrap(),
                "{kind:?}: another owner"
            );
            let other = condition(key(99, kind).public_key()).unwrap();
            assert!(
                !verify(NETWORK, OWNER, 84, &other, &f).unwrap(),
                "{kind:?}: another key's condition"
            );
            // The message, spelled out.
            let raw = hex::decode(&f).unwrap();
            let escrow = keylet::escrow(OWNER, 84).unwrap();
            let message = [&b"ECD\0"[..], &NETWORK.to_be_bytes(), &escrow.0].concat();
            let at = raw
                .windows(k.public_key().len())
                .position(|w| w == k.public_key())
                .unwrap()
                + k.public_key().len();
            let skip = match raw[at + 1] {
                0x82 => 4,
                0x81 => 3,
                _ => 2,
            };
            assert!(
                verify_signing_data(k.public_key(), &message, &raw[at + skip..]).unwrap(),
                "{kind:?}: the message"
            );
        }
    }

    /// The condition does not say which algorithm: it is the key's own bytes that count.
    #[test]
    fn a_key_of_another_kind_does_not_do() {
        let (a, b) = (key(21, KeyType::Secp256k1), key(21, KeyType::Ed25519));
        let f = sign(NETWORK, OWNER, 84, &b).unwrap();
        assert!(!verify(NETWORK, OWNER, 84, &condition(a.public_key()).unwrap(), &f).unwrap());
    }

    /// `testMalformed` and `testWeakEd25519Key`, and the byte flips a finisher could try.
    #[test]
    fn what_is_malformed_finishes_nothing() {
        let k = key(31, KeyType::Ed25519);
        let (c, f) = (
            condition(k.public_key()).unwrap(),
            sign(NETWORK, OWNER, 84, &k).unwrap(),
        );
        let no = |c: &str, f: &str, why: &str| {
            assert!(!verify(NETWORK, OWNER, 84, c, f).unwrap(), "{why}")
        };
        for (bad, why) in [
            ("A5028000", "no signature"),
            ("A50481008000", "the signature before the key"),
            ("A50480058100", "a key longer than the rest"),
            ("A50A80850100000001AA8100", "a length of 2^32 + 1"),
            ("A506800081008000", "a third field"),
            ("A0028000", "a preimage"),
            ("", "nothing"),
        ] {
            no(&c, bad, why);
        }
        no("", &f, "no condition");
        no(&format!("{c}00"), &f, "a byte after the condition");
        no(&c, &format!("{f}00"), "a byte after the fulfillment");
        // The same key as a preimage condition's hash would have it.
        no(&format!("A0{}", &c[2..]), &f, "another type of condition");
        // Any one bit of the fulfillment.
        let raw = hex::decode(&f).unwrap();
        for i in 0..raw.len() {
            let mut x = raw.clone();
            x[i] ^= 1;
            no(&c, &hex::encode(&x), &format!("byte {i} changed"));
        }
        assert!(verify(NETWORK, OWNER, 84, &c.to_lowercase(), &f.to_lowercase()).unwrap());
        assert!(matches!(
            verify(NETWORK, OWNER, 84, "zz", &f),
            Err(CoreError::InvalidHex(_))
        ));

        // The neutral point of the curve, with which one signature is good for every message.
        let mut weak = [0u8; 33];
        (weak[0], weak[1]) = (0xED, 1);
        assert!(matches!(
            condition(&weak),
            Err(CoreError::SigningKeyFailed(_))
        ));
        assert!(matches!(
            condition(&[5; 33]),
            Err(CoreError::SigningKeyFailed(_))
        ));
        assert!(matches!(
            condition(&[]),
            Err(CoreError::SigningKeyFailed(_))
        ));
        // A key named by reference.
        let uov = key(41, KeyType::Uov);
        assert!(matches!(
            condition(uov.public_key()),
            Err(CoreError::SigningKeyFailed(_))
        ));
        assert!(matches!(
            sign(NETWORK, OWNER, 84, &uov),
            Err(CoreError::SigningKeyFailed(_))
        ));
    }
}
