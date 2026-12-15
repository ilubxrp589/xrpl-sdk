//! The context hashes, against the three of AlphaNet's lattice drill
//! (2026-12-11; their register proofs verified on the ledger, so they are
//! the hashes xrpld computed) and against the layout of each, as
//! `ConfidentialTransfer.cpp` (xrpld `5f17c29`) and mpt-crypto 1.0.2
//! (`mpt_utility.cpp`) write it: big-endian integers, raw IDs, SHA-512Half.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use sha2::{Digest, Sha512};
use xrpl_lattice::context;

fn id<const N: usize>(text: &str) -> [u8; N] {
    hex::decode(text).unwrap().try_into().unwrap()
}

fn sha512_half(bytes: &[u8]) -> [u8; 32] {
    Sha512::digest(bytes)[..32].try_into().unwrap()
}

const ISSUANCE: &str = "000FD01A918B00CFB79D277E49DE7D0C751D63C008FE16E2";
const ISSUER: &str = "918B00CFB79D277E49DE7D0C751D63C008FE16E2"; // rNGZVveXUTKg9sFUsFJMzQ5LwNKEoo1QbL
const ALICE: &str = "985C9AD80D956BD4BA2DA863EFA28D194F417EBE"; // rNtceTV9Q8xeNTCU4Gkcx8SCDHF2H1DtJN
const BOB: &str = "7800863C4A93D7C87253ED6A72DEBD94853DB79C"; // rBAW5TE652zbRV3dMUc5WpGyNhrvt8Y3dT

#[test]
fn the_drill_s_register_contexts() {
    let issuance = id::<24>(ISSUANCE);
    // The issuer's MPTokenIssuanceSet (Sequence 1036316, tx 5FB55B44…).
    assert_eq!(
        hex::encode_upper(context::issuance_set(&id(ISSUER), &issuance, 1_036_316)),
        "121CD0E625850C2C21C73638474F7672D070A408560D7CB94239807DF9681533"
    );
    // Alice's first ConfidentialMPTConvert (1036317, 3DCBEA56…).
    assert_eq!(
        hex::encode_upper(context::convert(&id(ALICE), &issuance, 1_036_317)),
        "F8605605CF285C07990F6DF3CE1FB322D27A83285A9F8A4E69744BE252D9D03F"
    );
    // Bob's (1036319, 15719501…).
    assert_eq!(
        hex::encode_upper(context::convert(&id(BOB), &issuance, 1_036_319)),
        "97C5137C8E4E1A5ED7E083CF7C6658650E3704A30C9EBE897B81F86A8D4F0E77"
    );
}

#[test]
fn each_context_is_its_layout() {
    let issuance: [u8; 24] = core::array::from_fn(|i| 0xA0 ^ u8::try_from(i).unwrap());
    let account: [u8; 20] = core::array::from_fn(|i| 0x10 + u8::try_from(i).unwrap());
    let other: [u8; 20] = core::array::from_fn(|i| 0xF0 - u8::try_from(i).unwrap());
    let seq = 0x0102_0304u32;
    let version = 0x0A0B_0C0Du32;
    let head = |ty: u16, who: &[u8; 20]| -> Vec<u8> {
        let mut v = ty.to_be_bytes().to_vec();
        v.extend_from_slice(who);
        v.extend_from_slice(&issuance);
        v.extend_from_slice(&seq.to_be_bytes());
        v
    };
    // Register (Convert 85, IssuanceSet 56): 50 bytes.
    let pre = head(85, &account);
    assert_eq!(pre.len(), 50);
    assert_eq!(
        context::convert(&account, &issuance, seq),
        sha512_half(&pre)
    );
    let pre = head(56, &account);
    assert_eq!(
        context::issuance_set(&account, &issuance, seq),
        sha512_half(&pre)
    );
    // Refresh (MergeInbox 86): 54 bytes, the version last.
    let mut pre = head(86, &account);
    pre.extend_from_slice(&version.to_be_bytes());
    assert_eq!(pre.len(), 54);
    assert_eq!(
        context::merge_inbox(&account, &issuance, seq, version),
        sha512_half(&pre)
    );
    // ConvertBack 87: the account twice, then the version; 74 bytes.
    let mut pre = head(87, &account);
    pre.extend_from_slice(&account);
    pre.extend_from_slice(&version.to_be_bytes());
    assert_eq!(pre.len(), 74);
    assert_eq!(
        context::convert_back(&account, &issuance, seq, version),
        sha512_half(&pre)
    );
    // Send 88: the destination, then the sender's version.
    let mut pre = head(88, &account);
    pre.extend_from_slice(&other);
    pre.extend_from_slice(&version.to_be_bytes());
    assert_eq!(
        context::send(&account, &issuance, seq, &other, version),
        sha512_half(&pre)
    );
    // Clawback 89: the issuer, the holder, then a zero word.
    let mut pre = head(89, &account);
    pre.extend_from_slice(&other);
    pre.extend_from_slice(&0u32.to_be_bytes());
    assert_eq!(
        context::clawback(&account, &issuance, seq, &other),
        sha512_half(&pre)
    );

    // Every field is bound: a change of any one changes the hash.
    let base = context::send(&account, &issuance, seq, &other, version);
    assert_ne!(base, context::send(&other, &issuance, seq, &other, version));
    let mut issuance2 = issuance;
    issuance2[23] ^= 1;
    assert_ne!(
        base,
        context::send(&account, &issuance2, seq, &other, version)
    );
    assert_ne!(
        base,
        context::send(&account, &issuance, seq + 1, &other, version)
    );
    assert_ne!(
        base,
        context::send(&account, &issuance, seq, &account, version)
    );
    assert_ne!(
        base,
        context::send(&account, &issuance, seq, &other, version + 1)
    );
}
