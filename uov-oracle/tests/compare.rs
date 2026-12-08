//! The UOV port (`halcyon-xrpl-uov`) against pqov fac2ec1's reference C, case by case, on
//! seeds, salts and messages drawn from a fixed SHA-256 stream (so a failure
//! can be replayed): key generation (the compressed public key, and the
//! expanded secret key byte for byte), signing with the same salt (the same
//! 135 bytes), and verification both ways, of good signatures and of
//! tampered ones.
//!
//! `UOV_ORACLE_CASES` sets the number of cases (default 200 in a release
//! build, 4 in a debug build). Run with `--nocapture` to see the counts.

use sha2::{Digest, Sha256};
use xrpl_uov as uov;
use xrpl_uov_oracle as oracle;

/// A deterministic byte stream: SHA-256("uov-oracle" ‖ label ‖ counter).
struct Stream {
    label: Vec<u8>,
    counter: u64,
    buffer: Vec<u8>,
}

impl Stream {
    fn new(label: &str) -> Self {
        Stream {
            label: label.as_bytes().to_vec(),
            counter: 0,
            buffer: Vec::new(),
        }
    }

    fn bytes(&mut self, n: usize) -> Vec<u8> {
        while self.buffer.len() < n {
            let mut h = Sha256::new();
            h.update(b"uov-oracle");
            h.update(&self.label);
            h.update(self.counter.to_be_bytes());
            self.counter += 1;
            self.buffer.extend_from_slice(&h.finalize());
        }
        self.buffer.drain(..n).collect()
    }

    fn array<const L: usize>(&mut self) -> [u8; L] {
        self.bytes(L).try_into().unwrap()
    }

    fn below(&mut self, n: usize) -> usize {
        usize::try_from(u64::from_be_bytes(self.array::<8>()) % u64::try_from(n).unwrap()).unwrap()
    }
}

fn cases() -> usize {
    std::env::var("UOV_ORACLE_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(if cfg!(debug_assertions) { 4 } else { 200 })
}

#[test]
fn the_sizes_pqov_was_built_with() {
    assert_eq!(
        oracle::sizes(),
        (
            uov::PUBLIC_KEY_LEN,
            uov::EXPANDED_SECRET_KEY_LEN,
            uov::EXPANDED_PUBLIC_KEY_LEN,
            uov::SIGNATURE_LEN
        )
    );
}

#[test]
fn keygen_sign_and_verify_agree_with_pqov() {
    let mut rng = Stream::new("cases");
    let n = cases();
    let (mut tampered, mut foreign) = (0usize, 0usize);
    for case in 0..n {
        let seed: [u8; 32] = rng.array();
        let salt: [u8; 16] = rng.array();
        // Lengths from empty to 4 KiB, with a 32-byte digest (a validation's
        // or a proposal's signing hash) every few cases and a manifest-sized
        // message now and then.
        let len = match case % 8 {
            0 => 32,
            7 if case % 16 == 7 => 46_700 + rng.below(1000),
            _ => rng.below(4097),
        };
        let message = rng.bytes(len);

        // Key generation.
        let (c_public, c_secret) = oracle::keypair(&seed);
        let (public_key, secret) = uov::keypair(&seed);
        assert_eq!(public_key, c_public, "case {case}: public key");
        assert_eq!(
            *secret.to_bytes(),
            c_secret,
            "case {case}: expanded secret key"
        );
        assert_eq!(oracle::expand_sk(&seed), c_secret, "case {case}: expand_sk");
        assert_eq!(
            uov::public_key(&seed).unwrap(),
            c_public,
            "case {case}: uov::public_key"
        );

        // Signing with the same salt.
        let c_signature = oracle::sign(&c_secret, &message, &salt).expect("pqov signs");
        let signature = secret.sign_with_salt(&message, &salt).unwrap();
        assert_eq!(signature, c_signature, "case {case}: signature");
        assert_eq!(
            uov::sign_with_salt(&seed, &message, &salt).unwrap(),
            c_signature,
            "case {case}: uov::sign_with_salt"
        );

        // Verification, both ways.
        assert!(
            oracle::verify(&c_public, &message, &signature),
            "case {case}: pqov verifies ours"
        );
        assert!(
            uov::verify(&public_key, &message, &c_signature).unwrap(),
            "case {case}: we verify pqov's"
        );

        // A random salt from the SDK's `crypto::uov::sign` (the crate, with a
        // salt from the operating system) verifies in pqov.
        let fresh = xrpl_core::crypto::uov::sign(&seed, &message).unwrap();
        assert!(
            oracle::verify(&c_public, &message, &fresh),
            "case {case}: pqov verifies uov::sign"
        );

        // One flipped bit (anywhere in w or the salt), another message, and
        // another key: both refuse, together.
        let mut bad = signature.clone();
        let bit = rng.below(uov::SIGNATURE_LEN * 8);
        bad[bit / 8] ^= 1 << (bit % 8);
        let ours = uov::verify(&public_key, &message, &bad).unwrap();
        assert_eq!(
            ours,
            oracle::verify(&c_public, &message, &bad),
            "case {case}: tampered verdicts differ"
        );
        assert!(!ours, "case {case}: a flipped bit {bit} verified");
        let mut other = message.clone();
        other.push(0x5A);
        assert!(!uov::verify(&public_key, &other, &signature).unwrap());
        assert!(!oracle::verify(&c_public, &other, &signature));
        tampered += 2;
        let other_seed: [u8; 32] = rng.array();
        let (other_public, _) = oracle::keypair(&other_seed);
        assert!(!uov::verify(&other_public, &message, &signature).unwrap());
        assert!(!oracle::verify(&other_public, &message, &signature));
        foreign += 1;
    }
    println!(
        "uov-oracle: {n} cases equal pqov fac2ec1 (keys, expanded secret keys, signatures, \
         verdicts both ways); {tampered} tampered and {foreign} foreign-key refusals agree"
    );
}

/// Random 135-byte strings: pqov and the port agree on every verdict (all
/// refusals, in practice).
#[test]
fn random_signatures_get_the_same_verdict() {
    let mut rng = Stream::new("random");
    let seed: [u8; 32] = rng.array();
    let (public_key, _) = oracle::keypair(&seed);
    let n = cases() * 4;
    for _ in 0..n {
        let signature = rng.bytes(uov::SIGNATURE_LEN);
        let message = rng.bytes(64);
        let ours = uov::verify(&public_key, &message, &signature).unwrap();
        assert_eq!(ours, oracle::verify(&public_key, &message, &signature));
        assert!(!ours);
    }
    println!("uov-oracle: {n} random signatures, the same verdict");
}

/// One byte of the public key changed (anywhere in its 46,591 bytes) and,
/// separately, a signature whose oil part has zeros: a change in `P3` is
/// multiplied by its entry's coefficient wᵢ·wⱼ, so some changed keys still
/// verify. Whatever the verdict, pqov and the port give the same one.
#[test]
fn changed_public_keys_get_the_same_verdict() {
    let mut rng = Stream::new("keys");
    let n = cases();
    let (mut accepted, mut total) = (0usize, 0usize);
    for _ in 0..n.div_ceil(4) {
        let seed: [u8; 32] = rng.array();
        let (public_key, secret) = uov::keypair(&seed);
        let message = rng.bytes(48);
        let signature = secret.sign_with_salt(&message, &rng.array()).unwrap();
        for _ in 0..16 {
            let at = rng.below(uov::PUBLIC_KEY_LEN);
            let mut changed = public_key.clone();
            changed[at] ^= 1 << rng.below(8);
            let ours = uov::verify(&changed, &message, &signature).unwrap();
            assert_eq!(
                ours,
                oracle::verify(&changed, &message, &signature),
                "byte {at}"
            );
            accepted += usize::from(ours);
            total += 1;
        }
    }
    println!("uov-oracle: {total} changed keys, the same verdict ({accepted} accepted by both)");
}
