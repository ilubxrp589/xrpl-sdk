//! ML-DSA-44 against NIST's own answers: every ML-DSA-44 test of the ACVP
//! vector sets for FIPS 204 key generation, signature generation and
//! signature verification (`usnistgov/ACVP-Server`, `gen-val/json-files/`,
//! at commit `c719d09ba7`), stored unchanged in `tests/vectors/acvp_ml_dsa_44_*.json`
//! with the path, commit and SHA-256 of the file they came from.
//!
//! Each test goes through the SDK's own code where the SDK can express it,
//! and through `ml-dsa` (the library the SDK uses) where it cannot:
//!
//! - **keyGen** (25): the SDK's key derivation from the FIPS 204 seed ξ
//!   (the code `derive_keypair` runs once it has hashed an XRPL seed), and
//!   the SDK's reading of the secret key back to its public key.
//! - **sigGen** (120): exact signature bytes for all eight ML-DSA-44 groups:
//!   deterministic and with a given `rnd`; the external interface (pure and
//!   HashML-DSA, with contexts) and the internal one (with a message, or an
//!   external μ). The SDK signs only pure ML-DSA with an empty context, so
//!   the tests with an empty context and pure ML-DSA go through the SDK's
//!   signing code (with the vector's `rnd` in place of the random bytes);
//!   the others go through `ml-dsa` directly, the HashML-DSA ones with `M'`
//!   built here as FIPS 204 Algorithm 4 builds it. Every test's secret key
//!   is read by the SDK, which must give the test's public key.
//! - **sigVer** (60): the expected verdict, exactly. Pure ML-DSA with an
//!   empty context through the SDK's `verify`; the rest through `ml-dsa`.
//!
//! Run with `--nocapture` to see the counts.

#![cfg(feature = "pq")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use ml_dsa::signature::rand_core::{TryCryptoRng, TryRng};
use ml_dsa::{
    EncodedSignature, EncodedVerifyingKey, ExpandedSigningKey, ExpandedSigningKeyBytes, MlDsa44,
    Signature, VerifyingKey, B32,
};
use serde_json::Value;
use xrpl_core::crypto::dilithium::{self, test_vectors};
use xrpl_core::crypto::{verify_signing_data, KeyType, Keypair};

const ACVP_COMMIT: &str = "c719d09ba78c58c8a2083f0967c23fafb2e088bc";

fn vectors(file: &str) -> Value {
    let text = match file {
        "keygen" => include_str!("vectors/acvp_ml_dsa_44_keygen.json"),
        "siggen" => include_str!("vectors/acvp_ml_dsa_44_siggen.json"),
        "sigver" => include_str!("vectors/acvp_ml_dsa_44_sigver.json"),
        _ => unreachable!(),
    };
    let v: Value = serde_json::from_str(text).unwrap();
    assert_eq!(v["source"], "usnistgov/ACVP-Server");
    assert_eq!(v["commit"], ACVP_COMMIT);
    for group in v["testGroups"].as_array().unwrap() {
        assert_eq!(group["parameterSet"], "ML-DSA-44");
    }
    v
}

fn bytes(test: &Value, name: &str) -> Vec<u8> {
    hex::decode(
        test[name]
            .as_str()
            .unwrap_or_else(|| panic!("tcId {}: no {name}", test["tcId"])),
    )
    .unwrap()
}

fn array<const N: usize>(test: &Value, name: &str) -> [u8; N] {
    bytes(test, name).try_into().unwrap()
}

/// Each test of each group, with its group.
fn tests(v: &Value) -> impl Iterator<Item = (&Value, &Value)> {
    v["testGroups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["tests"].as_array().unwrap().iter().map(move |t| (g, t)))
}

/// A secret key as `ml-dsa` reads it (`skDecode`).
#[allow(deprecated, reason = "the vectors give the 2560-byte skEncode form")]
fn ml_dsa_key(sk: &[u8]) -> ExpandedSigningKey<MlDsa44> {
    let bytes = ExpandedSigningKeyBytes::<MlDsa44>::try_from(sk).unwrap();
    ExpandedSigningKey::<MlDsa44>::from_expanded(&bytes)
}

/// The `rnd` of a vector, as the random source `ml-dsa` draws it from.
struct GivenRnd(Option<[u8; 32]>);

#[derive(Debug)]
struct Spent;

impl core::fmt::Display for Spent {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("rnd already given")
    }
}

impl core::error::Error for Spent {}

impl TryRng for GivenRnd {
    type Error = Spent;
    fn try_next_u32(&mut self) -> Result<u32, Spent> {
        Err(Spent)
    }
    fn try_next_u64(&mut self) -> Result<u64, Spent> {
        Err(Spent)
    }
    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Spent> {
        let rnd = self.0.take().ok_or(Spent)?;
        dst.copy_from_slice(&rnd);
        Ok(())
    }
}

impl TryCryptoRng for GivenRnd {}

/// A SHA-3 digest. `sha3` 0.10 is on `digest` 0.10 and `sha2` 0.11 on 0.11,
/// so each hashes through its own `Digest` trait.
fn sha3_digest<D: sha3::Digest>(message: &[u8]) -> Vec<u8> {
    D::digest(message).to_vec()
}

/// HashML-DSA's pre-hash (FIPS 204 Algorithm 4): the DER of the hash's OID
/// and the digest of `message`. SHAKE128 gives 256 bits, SHAKE256 512.
fn pre_hash(alg: &str, message: &[u8]) -> (Vec<u8>, Vec<u8>) {
    use sha2::Digest;
    use sha3::digest::{ExtendableOutput, Update, XofReader};
    let (last, digest) = match alg {
        "SHA2-224" => (0x04, sha2::Sha224::digest(message).to_vec()),
        "SHA2-256" => (0x01, sha2::Sha256::digest(message).to_vec()),
        "SHA2-384" => (0x02, sha2::Sha384::digest(message).to_vec()),
        "SHA2-512" => (0x03, sha2::Sha512::digest(message).to_vec()),
        "SHA2-512/224" => (0x05, sha2::Sha512_224::digest(message).to_vec()),
        "SHA2-512/256" => (0x06, sha2::Sha512_256::digest(message).to_vec()),
        "SHA3-224" => (0x07, sha3_digest::<sha3::Sha3_224>(message)),
        "SHA3-256" => (0x08, sha3_digest::<sha3::Sha3_256>(message)),
        "SHA3-384" => (0x09, sha3_digest::<sha3::Sha3_384>(message)),
        "SHA3-512" => (0x0A, sha3_digest::<sha3::Sha3_512>(message)),
        "SHAKE-128" => {
            let mut h = sha3::Shake128::default();
            Update::update(&mut h, message);
            let mut out = vec![0u8; 32];
            h.finalize_xof().read(&mut out);
            (0x0B, out)
        }
        "SHAKE-256" => {
            let mut h = sha3::Shake256::default();
            Update::update(&mut h, message);
            let mut out = vec![0u8; 64];
            h.finalize_xof().read(&mut out);
            (0x0C, out)
        }
        other => panic!("hash {other} is not in FIPS 204's list"),
    };
    // 2.16.840.1.101.3.4.2.<last>
    let oid = vec![
        0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, last,
    ];
    (oid, digest)
}

/// How a vector's message reaches `ML-DSA.Sign_internal` / `Verify_internal`.
enum Input {
    /// `M'` itself, in parts (FIPS 204 Algorithms 2 and 4 build it; the
    /// internal interface gives it).
    Prime(Vec<Vec<u8>>),
    /// μ itself (the internal interface with an external μ).
    Mu([u8; 64]),
}

fn input(group: &Value, test: &Value) -> Input {
    if group["signatureInterface"] == "internal" {
        return if group["externalMu"] == true {
            Input::Mu(array(test, "mu"))
        } else {
            Input::Prime(vec![bytes(test, "message")])
        };
    }
    let context = bytes(test, "context");
    let len = u8::try_from(context.len()).unwrap();
    let message = bytes(test, "message");
    match group["preHash"].as_str().unwrap() {
        "pure" => Input::Prime(vec![vec![0, len], context, message]),
        "preHash" => {
            let (oid, digest) = pre_hash(test["hashAlg"].as_str().unwrap(), &message);
            Input::Prime(vec![vec![1, len], context, oid, digest])
        }
        other => panic!("preHash {other}"),
    }
}

/// Pure ML-DSA with an empty context: what the SDK signs and verifies.
fn sdk_expresses(group: &Value, test: &Value) -> bool {
    group["signatureInterface"] == "external"
        && group["preHash"] == "pure"
        && test["context"].as_str() == Some("")
}

fn rnd(group: &Value, test: &Value) -> [u8; 32] {
    if group["deterministic"] == true {
        [0; 32]
    } else {
        array(test, "rnd")
    }
}

#[test]
fn nist_acvp_keygen_ml_dsa_44() {
    let v = vectors("keygen");
    let mut passed = 0;
    let mut total = 0;
    let mut failures = Vec::new();
    for (_, test) in tests(&v) {
        total += 1;
        let (sk, pk) = test_vectors::keypair_from_fips204_seed(&array(test, "seed"));
        let expected_pk = bytes(test, "pk");
        let expected_sk = bytes(test, "sk");
        // And the SDK reads the secret key back to the same public key.
        let read_back = Keypair::from_private_key(KeyType::Dilithium, &expected_sk)
            .map(|k| k.public_key().to_vec());
        if *sk == expected_sk && pk == expected_pk && read_back.as_ref().ok() == Some(&expected_pk)
        {
            passed += 1;
        } else {
            failures.push(format!(
                "tcId {}: seed {} -> pk {}… (expected {}…), sk equal: {}, read back: {:?}",
                test["tcId"],
                test["seed"],
                hex::encode_upper(&pk[..16]),
                hex::encode_upper(&expected_pk[..16]),
                *sk == expected_sk,
                read_back.map(|k| k == expected_pk)
            ));
        }
    }
    println!("NIST ACVP keyGen ML-DSA-44 (commit {ACVP_COMMIT}): {passed}/{total} pass, all through the SDK");
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(total, 25);
}

#[test]
fn nist_acvp_siggen_ml_dsa_44() {
    let v = vectors("siggen");
    let (mut passed, mut total, mut through_sdk) = (0, 0, 0);
    let mut failures = Vec::new();
    for (group, test) in tests(&v) {
        total += 1;
        let tc = &test["tcId"];
        let sk = bytes(test, "sk");
        let pk = bytes(test, "pk");
        let expected = bytes(test, "signature");
        let rnd = rnd(group, test);

        // The SDK reads every secret key to its public key.
        if dilithium::public_key(&sk).ok().as_ref() != Some(&pk) {
            failures.push(format!("tcId {tc}: the SDK reads sk to another public key"));
            continue;
        }

        let key = ml_dsa_key(&sk);
        let ours = match input(group, test) {
            Input::Prime(parts) => {
                let parts: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
                key.sign_internal(&parts, &B32::try_from(rnd.as_slice()).unwrap())
                    .encode()
                    .to_vec()
            }
            Input::Mu(mu) => {
                let mu = mu.as_slice().try_into().unwrap();
                if group["deterministic"] == true {
                    key.sign_mu_deterministic(&mu).encode().to_vec()
                } else {
                    key.sign_mu_randomized(&mu, &mut GivenRnd(Some(rnd)))
                        .unwrap()
                        .encode()
                        .to_vec()
                }
            }
        };
        let mut ok = ours == expected;

        if sdk_expresses(group, test) {
            through_sdk += 1;
            let message = bytes(test, "message");
            let sdk = if group["deterministic"] == true {
                test_vectors::sign_deterministic(&sk, &message).unwrap()
            } else {
                test_vectors::sign_with_rnd(&sk, &message, &rnd).unwrap()
            };
            ok &= sdk == expected;
            ok &= dilithium::verify(&pk, &message, &expected).unwrap();
            ok &= verify_signing_data(&pk, &message, &expected).unwrap();
        }

        if ok {
            passed += 1;
        } else {
            failures.push(format!(
                "tcId {tc} (group {}): signature {}… expected {}…",
                group["tgId"],
                hex::encode_upper(&ours[..16]),
                hex::encode_upper(&expected[..16])
            ));
        }
    }
    println!(
        "NIST ACVP sigGen ML-DSA-44 (commit {ACVP_COMMIT}): {passed}/{total} exact signatures; \
         {through_sdk} through the SDK's signing code (pure, empty context), the rest through \
         ml-dsa; every secret key read by the SDK to its public key"
    );
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(total, 120);
}

#[test]
fn nist_acvp_sigver_ml_dsa_44() {
    let v = vectors("sigver");
    let (mut passed, mut total, mut through_sdk) = (0, 0, 0);
    let (mut accepted, mut refused) = (0, 0);
    let mut failures = Vec::new();
    for (group, test) in tests(&v) {
        total += 1;
        let expected = test["testPassed"].as_bool().unwrap();
        let pk = bytes(test, "pk");
        let signature = bytes(test, "signature");

        let key = VerifyingKey::<MlDsa44>::decode(
            &EncodedVerifyingKey::<MlDsa44>::try_from(pk.as_slice()).unwrap(),
        );
        let decoded = EncodedSignature::<MlDsa44>::try_from(signature.as_slice())
            .ok()
            .and_then(|s| Signature::<MlDsa44>::decode(&s));
        let verdict = decoded.is_some_and(|sig| match input(group, test) {
            Input::Prime(parts) => {
                // Verify_internal takes M' whole.
                key.verify_internal(&parts.concat(), &sig)
            }
            Input::Mu(mu) => key.verify_mu(&mu.as_slice().try_into().unwrap(), &sig),
        });
        let mut ok = verdict == expected;

        if sdk_expresses(group, test) {
            through_sdk += 1;
            let message = bytes(test, "message");
            ok &= dilithium::verify(&pk, &message, &signature).unwrap() == expected;
            ok &= verify_signing_data(&pk, &message, &signature).unwrap() == expected;
        }

        if ok {
            passed += 1;
            if expected {
                accepted += 1;
            } else {
                refused += 1;
            }
        } else {
            failures.push(format!(
                "tcId {} (group {}, {}): expected {expected}, got {verdict}",
                test["tcId"], group["tgId"], test["reason"]
            ));
        }
    }
    println!(
        "NIST ACVP sigVer ML-DSA-44 (commit {ACVP_COMMIT}): {passed}/{total} verdicts as expected \
         ({accepted} valid accepted, {refused} modified refused); {through_sdk} through the \
         SDK's verify (pure, empty context), the rest through ml-dsa"
    );
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(total, 60);
}
