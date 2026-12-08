//! A second, independent Falcon implementation agrees with this one: Thomas
//! Pornin's `fn-dsa` 0.3.0 in its "original Falcon" mode
//! (`HASH_ID_ORIGINAL_FALCON` with `DOMAIN_NONE`: the message hashed as
//! SHAKE256(nonce ‖ M), header `0x39`, exactly 666 bytes), its own Rust
//! code, not PQClean's C.
//!
//! - From each of this crate's secret keys, `fn-dsa` computes the same public
//!   key (its own decoding of f, g, F and its own h = g/f).
//! - `fn-dsa` verifies this crate's signatures, and this crate verifies
//!   `fn-dsa`'s.
//!
//! `fn-dsa`'s key generation is another algorithm (ntrugen), so it cannot
//! check seeded keys, and its signatures are not PQClean's bytes for the same
//! randomness (it seeds its sampler with 56 bytes, not 48); both verify.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use fn_dsa::{
    CryptoRng, RngCore, RngError, SigningKey, SigningKey512, VerifyingKey, VerifyingKey512,
    DOMAIN_NONE, HASH_ID_ORIGINAL_FALCON,
};
use shake::{ExtendableOutput, Shake256, Shake256Reader, Update, XofReader};
use xrpl_falcon::{keypair_from_xrpl_seed, sign, verify, PUBLIC_KEY_LEN, SIGNATURE_LEN};

/// A reproducible random source for `fn-dsa`: SHAKE256 of a label.
struct ShakeRng(Shake256Reader);

impl ShakeRng {
    fn new(label: &[u8]) -> Self {
        let mut hasher = Shake256::default();
        hasher.update(label);
        ShakeRng(hasher.finalize_xof())
    }
}

impl RngCore for ShakeRng {
    fn next_u32(&mut self) -> u32 {
        let mut b = [0u8; 4];
        self.fill_bytes(&mut b);
        u32::from_le_bytes(b)
    }

    fn next_u64(&mut self) -> u64 {
        let mut b = [0u8; 8];
        self.fill_bytes(&mut b);
        u64::from_le_bytes(b)
    }

    fn fill_bytes(&mut self, dest: &mut [u8]) {
        self.0.read(dest);
    }

    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), RngError> {
        self.fill_bytes(dest);
        Ok(())
    }
}

impl CryptoRng for ShakeRng {}

fn fn_dsa_verify(public_key: &[u8], message: &[u8], signature: &[u8]) -> bool {
    VerifyingKey512::decode(public_key)
        .is_some_and(|key| key.verify(signature, &DOMAIN_NONE, &HASH_ID_ORIGINAL_FALCON, message))
}

/// Messages of the shapes the XRP Ledger signs: empty, a 32-byte digest
/// (validations, proposals, the handshake), signing data of a few hundred
/// bytes, and a long one.
fn messages(i: u8) -> Vec<Vec<u8>> {
    vec![
        Vec::new(),
        vec![i; 32],
        [&b"STX\0"[..], &[i; 300][..]].concat(),
        vec![i ^ 0x5A; 5000],
    ]
}

#[test]
fn fn_dsa_derives_the_same_public_key_from_each_secret_key() {
    for i in 0u8..32 {
        let (secret, public) = keypair_from_xrpl_seed(&[i; 16]).unwrap();
        let key = SigningKey512::decode(&*secret).expect("fn-dsa reads the secret key");
        let mut derived = [0u8; PUBLIC_KEY_LEN];
        key.to_verifying_key(&mut derived);
        assert_eq!(derived, public, "seed {i}");
    }
}

#[test]
fn fn_dsa_verifies_this_crates_signatures() {
    for i in 0u8..16 {
        let (secret, public) = keypair_from_xrpl_seed(&[i.wrapping_add(100); 16]).unwrap();
        for message in messages(i) {
            let signature = sign(&*secret, &message, &[i; 40], &[i ^ 0xFF; 48]).unwrap();
            assert!(fn_dsa_verify(&public, &message, &signature), "key {i}");
            let mut other = message.clone();
            other.push(0);
            assert!(!fn_dsa_verify(&public, &other, &signature), "key {i}");
        }
    }
}

#[test]
fn this_crate_verifies_fn_dsas_signatures() {
    for i in 0u8..16 {
        let (secret, public) = keypair_from_xrpl_seed(&[i.wrapping_add(200); 16]).unwrap();
        let mut key = SigningKey512::decode(&*secret).unwrap();
        let mut rng = ShakeRng::new(&[i]);
        for message in messages(i) {
            let mut signature = [0u8; SIGNATURE_LEN];
            key.sign(
                &mut rng,
                &DOMAIN_NONE,
                &HASH_ID_ORIGINAL_FALCON,
                &message,
                &mut signature,
            );
            assert_eq!(signature[0], 0x39);
            assert!(verify(&public, &message, &signature), "key {i}");
            let mut other = message.clone();
            other.push(1);
            assert!(!verify(&public, &other, &signature), "key {i}");
        }
    }
}

/// The NIST known-answer signature (liboqs 0.16.0, entry 0) verifies in
/// fn-dsa too.
#[test]
fn fn_dsa_verifies_the_known_answer() {
    let kat = include_str!("vectors/falcon_padded_512_kat0.rsp");
    let field = |name: &str| {
        hex::decode(
            kat.lines()
                .find_map(|l| l.strip_prefix(&format!("{name} = ")))
                .unwrap(),
        )
        .unwrap()
    };
    let (public, message, sm) = (field("pk"), field("msg"), field("sm"));
    assert!(fn_dsa_verify(&public, &message, &sm[..666]));
    assert!(verify(&public, &message, &sm[..666]));
}
