//! Signatures and public keys `xrpld` refuses, refused here, and by a
//! second implementation (`fn-dsa` 0.3.0 in "original Falcon" mode): one
//! encoding per signature.
//!
//! - Only exactly 666 bytes (`verifyFalcon`, `FalconAlgorithm.cpp:51-61` of
//!   XRPLF/rippled `xrplf/falcon`): the unpadded compressed form, which
//!   PQClean's own verifier accepts, is refused, as `xrpld`'s test
//!   `one_encoding_per_signature` (`Falcon.cpp:305-336`) shows.
//! - Padding bytes must be zero (`pqclean.c:254-260` of liboqs 0.16.0).
//! - `comp_decode` (`codec.c:398-466`) refuses "-0", a value above 2047 and
//!   a nonzero unused bit in its last byte.
//! - A public key starts `0x09` and its coefficients are below 12289
//!   (`modq_decode`, `codec.c:76-111`).
//!
//! The tests take signatures apart with a plain Rust reading of
//! `comp_encode`, checked first to rebuild PQClean's bytes exactly.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use fn_dsa::{VerifyingKey, VerifyingKey512, DOMAIN_NONE, HASH_ID_ORIGINAL_FALCON};
use xrpl_falcon::test_support::pqclean_verify;
use xrpl_falcon::{keypair_from_xrpl_seed, sign, verify, Keypair, SIGNATURE_LEN};

/// One coefficient of `s2` as `comp_encode` writes it: the sign bit, and
/// the absolute value (which an encoder of our own may set out of range).
type Coefficient = (bool, u16);

/// Where `s2` starts: after the header byte and the 40-byte nonce.
const S2: usize = 41;

/// `comp_encode` (`codec.c:302-394`), without its range check: per
/// coefficient the sign bit, the low 7 bits of |x| (most significant
/// first), then |x| >> 7 zeros and a one; bits packed from the top of each
/// byte, the last byte padded with zero bits.
fn encode(coefficients: &[Coefficient]) -> Vec<u8> {
    let mut bits = Vec::new();
    for &(negative, magnitude) in coefficients {
        bits.push(negative);
        bits.extend((0..7).rev().map(|i| (magnitude >> i) & 1 == 1));
        bits.extend(std::iter::repeat_n(false, usize::from(magnitude >> 7)));
        bits.push(true);
    }
    let mut out = vec![0u8; bits.len().div_ceil(8)];
    for (i, bit) in bits.iter().enumerate() {
        if *bit {
            out[i / 8] |= 0x80 >> (i % 8);
        }
    }
    out
}

/// `comp_decode` without its checks: the 512 coefficients, and how many bits
/// they took.
fn decode(bytes: &[u8]) -> (Vec<Coefficient>, usize) {
    let bit = |i: usize| (bytes[i / 8] >> (7 - i % 8)) & 1 == 1;
    let mut pos = 0;
    let mut out = Vec::with_capacity(512);
    for _ in 0..512 {
        let negative = bit(pos);
        pos += 1;
        let mut magnitude = 0u16;
        for _ in 0..7 {
            magnitude = (magnitude << 1) | u16::from(bit(pos));
            pos += 1;
        }
        while !bit(pos) {
            magnitude += 128;
            pos += 1;
        }
        pos += 1;
        out.push((negative, magnitude));
    }
    (out, pos)
}

/// `signature` with its `s2` replaced by `coefficients`, padded to 666.
fn with_s2(signature: &[u8; 666], coefficients: &[Coefficient]) -> Option<[u8; 666]> {
    let s2 = encode(coefficients);
    if S2 + s2.len() > SIGNATURE_LEN {
        return None;
    }
    let mut out = *signature;
    out[S2..].fill(0);
    out[S2..S2 + s2.len()].copy_from_slice(&s2);
    Some(out)
}

const MESSAGE: &[u8] = b"STX\0 a transaction's signing data";

fn keys() -> Keypair {
    keypair_from_xrpl_seed(&[0x11; 16]).unwrap()
}

/// A signature of [`MESSAGE`] from the sampler seed `n`.
fn signature(keys: &Keypair, n: u8) -> [u8; 666] {
    sign(&*keys.0, MESSAGE, &[0x22; 40], &[n; 48]).unwrap()
}

/// `fn-dsa`'s verdict, in the mode that is round-3 Falcon.
fn fn_dsa_verify(public_key: &[u8], message: &[u8], signature: &[u8]) -> bool {
    VerifyingKey512::decode(public_key)
        .is_some_and(|key| key.verify(signature, &DOMAIN_NONE, &HASH_ID_ORIGINAL_FALCON, message))
}

/// Refused by this crate (xrpld's rule), by PQClean's bare verifier and by
/// fn-dsa.
fn refused_by_all(public_key: &[u8], signature: &[u8], why: &str) {
    assert!(!verify(public_key, MESSAGE, signature), "{why}");
    assert!(!pqclean_verify(public_key, MESSAGE, signature), "{why}");
    assert!(!fn_dsa_verify(public_key, MESSAGE, signature), "{why}");
}

#[test]
fn the_test_codec_rebuilds_pqcleans_bytes() {
    let keys = keys();
    for n in 0..16 {
        let signature = signature(&keys, n);
        let (coefficients, bits) = decode(&signature[S2..]);
        assert!(coefficients.iter().all(|&(_, m)| m <= 2047));
        assert!(!coefficients.contains(&(true, 0)));
        assert_eq!(with_s2(&signature, &coefficients), Some(signature));
        // Everything after the last byte s2 uses is padding, all zero.
        assert!(signature[S2 + bits.div_ceil(8)..].iter().all(|&b| b == 0));
        assert!(verify(&keys.1, MESSAGE, &signature));
        assert!(fn_dsa_verify(&keys.1, MESSAGE, &signature));
    }
}

/// "-0": a zero coefficient written with its sign bit set. Same length,
/// same value, a second encoding: refused.
#[test]
fn minus_zero_is_refused() {
    let keys = keys();
    let mut found = 0;
    for n in 0..=255u8 {
        let signature = signature(&keys, n);
        let (mut coefficients, _) = decode(&signature[S2..]);
        let Some(i) = coefficients.iter().position(|&c| c == (false, 0)) else {
            continue;
        };
        coefficients[i] = (true, 0);
        let minus_zero = with_s2(&signature, &coefficients).unwrap();
        assert_ne!(minus_zero, signature);
        refused_by_all(&keys.1, &minus_zero, "-0");
        found += 1;
        if found == 4 {
            break;
        }
    }
    assert!(found > 0, "no zero coefficient in 256 signatures");
}

/// A coefficient of 2048 (16 continuation zeros) is past what comp_decode
/// reads.
#[test]
fn a_coefficient_above_2047_is_refused() {
    let keys = keys();
    let signature = signature(&keys, 1);
    let (mut coefficients, _) = decode(&signature[S2..]);
    let mut tested = 0;
    for value in [2048, 2049, 4095] {
        coefficients[0] = (false, value);
        // Longer than the original: test it if it still fits in 666 bytes.
        if let Some(wide) = with_s2(&signature, &coefficients) {
            refused_by_all(&keys.1, &wide, "|x| > 2047");
            tested += 1;
        }
    }
    assert!(tested > 0);
}

/// The bits after the last coefficient in its last byte must be zero, and so
/// must every padding byte.
#[test]
fn unused_bits_and_padding_must_be_zero() {
    let keys = keys();
    let mut checked = 0;
    for n in 0..32 {
        let signature = signature(&keys, n);
        let (_, bits) = decode(&signature[S2..]);
        let end = S2 + bits.div_ceil(8);
        if bits % 8 != 0 {
            let mut dirty = signature;
            dirty[end - 1] |= 1;
            refused_by_all(&keys.1, &dirty, "unused bit");
            checked += 1;
        }
        for at in [end, SIGNATURE_LEN - 1] {
            if at < SIGNATURE_LEN {
                let mut dirty = signature;
                dirty[at] = 0x01;
                refused_by_all(&keys.1, &dirty, "padding");
            }
        }
    }
    assert!(checked >= 16, "only {checked} signatures ended mid-byte");
}

/// The unpadded compressed form of a good signature: PQClean's verifier
/// takes it, `xrpld` does not, so a transaction's ID cannot be changed by
/// re-encoding its signature.
#[test]
fn the_compressed_form_is_refused() {
    let keys = keys();
    let signature = signature(&keys, 2);
    let (_, bits) = decode(&signature[S2..]);
    let compressed = &signature[..S2 + bits.div_ceil(8)];
    assert!(compressed.len() < SIGNATURE_LEN);
    assert!(pqclean_verify(&keys.1, MESSAGE, compressed));
    assert!(!verify(&keys.1, MESSAGE, compressed));
    assert!(!fn_dsa_verify(&keys.1, MESSAGE, compressed));
}

#[test]
fn only_exactly_666_bytes_are_read() {
    let keys = keys();
    let signature = signature(&keys, 3);
    assert!(verify(&keys.1, MESSAGE, &signature));
    for len in [0, 1, 40, 41, 42, 600, 665] {
        assert!(!verify(&keys.1, MESSAGE, &signature[..len]), "{len}");
    }
    let mut longer = signature.to_vec();
    longer.push(0);
    refused_by_all(&keys.1, &longer, "667 bytes");
    longer.extend([0; 333]);
    refused_by_all(&keys.1, &longer, "1000 bytes");
}

#[test]
fn another_header_is_refused() {
    let keys = keys();
    let signature = signature(&keys, 4);
    // 0x29: Falcon-512's uncompressed format; 0x3A: Falcon-1024's.
    for header in [0x29, 0x3A, 0x59, 0x09, 0x00, 0xFF] {
        let mut other = signature;
        other[0] = header;
        refused_by_all(&keys.1, &other, "header");
    }
}

/// One bit flipped anywhere: refused, and never a panic.
#[test]
fn every_single_bit_flip_is_refused() {
    let keys = keys();
    let signature = signature(&keys, 5);
    for byte in 0..SIGNATURE_LEN {
        let mut flipped = signature;
        flipped[byte] ^= 1 << (byte % 8);
        assert!(!verify(&keys.1, MESSAGE, &flipped), "byte {byte}");
    }
}

#[test]
fn random_bytes_are_refused_without_a_panic() {
    let keys = keys();
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    for _ in 0..200 {
        let mut bytes = [0u8; SIGNATURE_LEN];
        for byte in bytes.iter_mut() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *byte = state.to_le_bytes()[0];
        }
        bytes[0] = 0x39;
        assert!(!verify(&keys.1, MESSAGE, &bytes));
    }
    for fill in [0x00, 0xFF] {
        let mut bytes = [fill; SIGNATURE_LEN];
        bytes[0] = 0x39;
        refused_by_all(&keys.1, &bytes, "constant");
    }
}

#[test]
fn malformed_public_keys_are_refused() {
    let keys = keys();
    let signature = signature(&keys, 6);
    // 897 bytes starting 0x0A is not a key (Falcon.cpp:240-246).
    let mut other = keys.1;
    other[0] = 0x0A;
    refused_by_all(&other, &signature, "header");
    // A coefficient of 12289 or more (the first, 14 bits from byte 1).
    let mut other = keys.1;
    other[1] = 0xFF;
    other[2] |= 0xFC;
    refused_by_all(&other, &signature, "coefficient >= q");
    // Another length.
    assert!(!verify(&keys.1[..896], MESSAGE, &signature));
    let mut longer = keys.1.to_vec();
    longer.push(0);
    assert!(!verify(&longer, MESSAGE, &signature));
    // Another key.
    let (_, other) = keypair_from_xrpl_seed(&[0x12; 16]).unwrap();
    refused_by_all(&other, &signature, "another key");
}
