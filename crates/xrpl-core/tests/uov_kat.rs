//! UOV against pqov's own known answers: the whole NIST known-answer file of
//! OV-Ip-pkc, `PQCsignKAT_278087.rsp` (100 entries), regenerated here byte for
//! byte through the SDK and hashed.
//!
//! pqov's `run_pqcgenkat.sh` builds `PQCgenKAT_sign` (NIST's generator,
//! `nist-submission-project/PQCgenKAT_sign.c`) with `VARIANT=2 PARAM=3
//! KAT=1` and records the SHA-256 of the `.rsp` it writes in `SHA256SUMS`;
//! at `fac2ec1fe6d8ea508eab4b98eb5341e1eed930a4`, the commit `xrpld` pins,
//! that line is `cf1de4ef…f592 3 2 KAT/Ip-pkc`, one digest for every
//! implementation (ref, amd64, ssse3, avx2, neon). The generator:
//!
//! 1. seeds NIST's AES-256 CTR_DRBG (`utils/nistkat/rng.c`) with the bytes
//!    0 … 47 and draws, for each count i, a 48-byte seed and a message of
//!    33·(i+1) bytes;
//! 2. for each count, reseeds the DRBG with that seed, makes a key pair
//!    (`crypto_sign_keypair`: 32 bytes from the DRBG as `sk_seed`, then
//!    `generate_keypair_pkc`) and signs the message (`crypto_sign`: a 16-byte
//!    salt from the DRBG; `sm` = message ‖ signature);
//! 3. writes `count`, `seed`, `mlen`, `msg`, `pk` (46,591 bytes), `sk`
//!    (278,087 bytes, the expanded secret key), `smlen` and `sm` as upper-case
//!    hex.
//!
//! This test does the same with the SDK's `uov::keypair`, `SecretKey::to_bytes`
//! and `SecretKey::sign_with_salt`, verifies each signature with `uov::verify`
//! as `crypto_sign_open` does, and compares the SHA-256 of each entry with
//! `tests/vectors/uov_kat_ip_pkc.json` (made from the `.rsp` pqov's own build
//! wrote) and the SHA-256 of the whole text with pqov's `SHA256SUMS`. So it
//! covers seeded key generation, the full secret-key layout, signing with a
//! salt and verification, 100 times.
//!
//! It takes a few seconds in a release build and minutes in a debug build:
//! a debug build checks the first entries (`UOV_KAT_ENTRIES`, default 3;
//! `all` for every one), a release build all 100 and the file digest.

#![cfg(feature = "pq")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use aes::cipher::{BlockEncrypt, KeyInit};
use aes::Aes256;
use serde_json::Value;
use sha2::{Digest, Sha256};
use xrpl_core::crypto::uov;

/// `SHA256SUMS:5` of pqov `fac2ec1`: `<digest> 3 2 KAT/Ip-pkc`.
const IP_PKC_RSP_SHA256: &str = "cf1de4ef6b4ec3476b36889b355423fa1dc01f18853d239fea5925028153f592";

/// NIST's AES-256 CTR_DRBG as the KAT generators use it (`rng.c`:
/// `randombytes_init` with no personalization, `randombytes`).
struct Drbg {
    key: [u8; 32],
    v: [u8; 16],
}

impl Drbg {
    fn new(entropy: &[u8; 48]) -> Self {
        let mut drbg = Drbg {
            key: [0; 32],
            v: [0; 16],
        };
        drbg.update(Some(entropy));
        drbg
    }

    fn increment(v: &mut [u8; 16]) {
        for byte in v.iter_mut().rev() {
            if *byte == 0xFF {
                *byte = 0;
            } else {
                *byte += 1;
                break;
            }
        }
    }

    fn block(&mut self, cipher: &Aes256) -> [u8; 16] {
        Self::increment(&mut self.v);
        let mut block = self.v.into();
        cipher.encrypt_block(&mut block);
        let mut out = [0u8; 16];
        out.copy_from_slice(&block);
        out
    }

    /// `AES256_CTR_DRBG_Update`.
    fn update(&mut self, provided: Option<&[u8; 48]>) {
        let cipher = Aes256::new(&self.key.into());
        let mut temp = [0u8; 48];
        for chunk in temp.chunks_exact_mut(16) {
            chunk.copy_from_slice(&self.block(&cipher));
        }
        if let Some(provided) = provided {
            for (t, p) in temp.iter_mut().zip(provided) {
                *t ^= p;
            }
        }
        self.key.copy_from_slice(&temp[..32]);
        self.v.copy_from_slice(&temp[32..]);
    }

    /// `randombytes`.
    fn fill(&mut self, out: &mut [u8]) {
        let cipher = Aes256::new(&self.key.into());
        for chunk in out.chunks_mut(16) {
            let block = self.block(&cipher);
            chunk.copy_from_slice(&block[..chunk.len()]);
        }
        self.update(None);
    }
}

/// One entry of the `.rsp`, exactly as `PQCgenKAT_sign` writes it
/// (`fprintBstr`: the label, upper-case hex, a newline), and whether its
/// signature verified.
fn entry(count: usize, seed: &[u8; 48], msg: &[u8]) -> (String, bool) {
    let mut drbg = Drbg::new(seed);
    let mut sk_seed = [0u8; uov::SEED_LEN];
    drbg.fill(&mut sk_seed);
    let (public_key, secret) = uov::keypair(&sk_seed);
    let mut salt = [0u8; uov::SALT_LEN];
    drbg.fill(&mut salt);
    let signature = secret.sign_with_salt(msg, &salt).unwrap();
    let verified = uov::verify(&public_key, msg, &signature).unwrap();
    let mut sm = msg.to_vec();
    sm.extend_from_slice(&signature);
    let text = format!(
        "count = {count}\nseed = {}\nmlen = {}\nmsg = {}\npk = {}\nsk = {}\nsmlen = {}\nsm = {}\n\n",
        hex::encode_upper(seed),
        msg.len(),
        hex::encode_upper(msg),
        hex::encode_upper(&public_key),
        hex::encode_upper(&*secret.to_bytes()),
        sm.len(),
        hex::encode_upper(&sm),
    );
    (text, verified)
}

/// How many entries to check: every one in a release build; in a debug
/// build `UOV_KAT_ENTRIES` (a number, or `all`), 3 by default.
fn entries_to_check() -> usize {
    if !cfg!(debug_assertions) {
        return 100;
    }
    match std::env::var("UOV_KAT_ENTRIES").as_deref() {
        Ok("all") => 100,
        Ok(n) => n.parse().unwrap_or(3).min(100),
        Err(_) => 3,
    }
}

#[test]
fn pqov_ip_pkc_known_answers() {
    let fixture: Value = serde_json::from_str(include_str!("vectors/uov_kat_ip_pkc.json")).unwrap();
    assert_eq!(fixture["rsp_sha256"], IP_PKC_RSP_SHA256);
    let entry_digests = fixture["entry_sha256"].as_array().unwrap();
    assert_eq!(entry_digests.len(), 100);

    // Pass 1 (the .req): the seeds and messages, from the DRBG seeded 0..47.
    let entropy: [u8; 48] = core::array::from_fn(|i| u8::try_from(i).unwrap());
    let mut main = Drbg::new(&entropy);
    let mut requests = Vec::new();
    for i in 0..100 {
        let mut seed = [0u8; 48];
        main.fill(&mut seed);
        let mut msg = vec![0u8; 33 * (i + 1)];
        main.fill(&mut msg);
        requests.push((seed, msg));
    }

    // Pass 2 (the .rsp).
    let checked = entries_to_check();
    let mut file = Sha256::new();
    file.update(b"# OV(256,119,45)-pkc\n\n");
    for (count, (seed, msg)) in requests.iter().enumerate().take(checked) {
        let (text, verified) = entry(count, seed, msg);
        assert!(
            verified,
            "count {count}: crypto_sign_open would refuse the signature"
        );
        assert_eq!(
            hex::encode(Sha256::digest(text.as_bytes())),
            entry_digests[count].as_str().unwrap(),
            "count {count}: the entry differs from pqov's"
        );
        file.update(text.as_bytes());
    }
    if checked == 100 {
        assert_eq!(hex::encode(file.finalize()), IP_PKC_RSP_SHA256);
    }
    println!("pqov OV-Ip-pkc KAT: {checked} of 100 entries equal pqov's");
}

/// The DRBG reproduces the first seed of every NIST KAT `.req` (a value
/// all the round-1 signature submissions share).
#[test]
fn the_nist_drbg() {
    let entropy: [u8; 48] = core::array::from_fn(|i| u8::try_from(i).unwrap());
    let mut drbg = Drbg::new(&entropy);
    let mut seed = [0u8; 48];
    drbg.fill(&mut seed);
    assert_eq!(
        hex::encode_upper(seed),
        "061550234D158C5EC95595FE04EF7A25767F2E24CC2BC479D09D86DC9ABCFDE7\
         056A8C266F9EF97ED08541DBD2E1FFA1"
    );
}
