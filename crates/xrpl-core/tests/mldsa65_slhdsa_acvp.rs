//! ML-DSA-65 and SLH-DSA-SHA2-128s against NIST's own answers: the ACVP
//! vector sets at tag `v1.1.0.41` of `usnistgov/ACVP-Server` (the tag
//! rippled's `MLDSA65.cpp` and `Sphincs.cpp` cite), stored unchanged in
//! `tests/vectors/acvp_ml_dsa_65_*.json` and
//! `tests/vectors/acvp_slh_dsa_sha2_128s_*.json` with the path, commit and
//! SHA-256 of the file they came from. Each group holds rippled's own cases,
//! which are checked by `tcId` too.
//!
//! - **ML-DSA-65 keyGen** (tgId 2, 25 tests): the SDK's key derivation from
//!   ξ, the SDK's reading of the secret key back to its public key, and
//!   `fips204`'s keys from the same ξ.
//! - **ML-DSA-65 sigVer** (tgId 3: external interface, pure; 15 tests): the
//!   expected verdict, through the SDK's `verify` when the context is empty
//!   (the mode `xrpld` uses) and through `ml-dsa` with the test's context
//!   otherwise.
//! - **SLH-DSA keyGen** (tgId 1, 10 tests): `slh_keygen_internal` as the SDK
//!   calls it, and the SDK's reading of the secret key back.
//! - **SLH-DSA sigGen** (tgId 19, deterministic, and tgId 55, with
//!   `additionalRandomness`; external, pure; 7 tests each): the exact
//!   signature bytes through the SDK's signing code, with the test's context
//!   and randomness.
//! - **SLH-DSA sigVer** (tgId 19, external, pure; 14 tests): the expected
//!   verdict through the SDK.
//!
//! Run with `--nocapture` to see the counts.

#![cfg(any(feature = "mldsa65", feature = "slhdsa"))]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::Value;
use xrpl_core::crypto::verify_signing_data;

const ACVP_COMMIT: &str = "b121fee031dc65d32c96f4109a42a10dacbe2076";

fn check_source(v: &Value, parameter_set: &str) {
    assert_eq!(v["source"], "usnistgov/ACVP-Server");
    assert_eq!(v["commit"], ACVP_COMMIT);
    assert_eq!(v["tag"], "v1.1.0.41");
    for group in v["testGroups"].as_array().unwrap() {
        assert_eq!(group["parameterSet"], parameter_set);
    }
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

/// Whether the vectors hold a test `tc` in group `tg`.
fn holds(v: &Value, tg: u64, tc: u64) -> bool {
    tests(v).any(|(g, t)| g["tgId"] == tg && t["tcId"] == tc)
}

#[cfg(feature = "mldsa65")]
mod ml_dsa_65 {
    use super::*;
    use ml_dsa::{EncodedSignature, EncodedVerifyingKey, MlDsa65, Signature, VerifyingKey};
    use xrpl_core::crypto::mldsa65::{self, test_vectors};

    fn vectors(mode: &str) -> Value {
        let text = match mode {
            "keygen" => include_str!("vectors/acvp_ml_dsa_65_keygen.json"),
            "sigver" => include_str!("vectors/acvp_ml_dsa_65_sigver.json"),
            _ => unreachable!(),
        };
        let v: Value = serde_json::from_str(text).unwrap();
        check_source(&v, "ML-DSA-65");
        v
    }

    #[test]
    fn nist_acvp_keygen_ml_dsa_65() {
        use fips204::traits::{KeyGen, SerDes};
        let v = vectors("keygen");
        assert!(holds(&v, 2, 26), "rippled's case (MLDSA65.cpp)");
        let mut passed = 0;
        for (_, test) in tests(&v) {
            let tc = &test["tcId"];
            let xi: [u8; 32] = array(test, "seed");
            let (pk, sk) = (bytes(test, "pk"), bytes(test, "sk"));
            let (secret, public_key) = test_vectors::keypair_from_fips204_seed(&xi);
            assert_eq!(public_key, pk, "tcId {tc}: public key");
            assert_eq!(*secret, sk, "tcId {tc}: secret key");
            assert_eq!(
                mldsa65::public_key(&sk).unwrap(),
                pk,
                "tcId {tc}: read back"
            );
            let (fpk, fsk) = fips204::ml_dsa_65::KG::keygen_from_seed(&xi);
            assert_eq!(
                (fpk.into_bytes().to_vec(), fsk.into_bytes().to_vec()),
                (pk, sk)
            );
            passed += 1;
        }
        println!(
            "NIST ACVP keyGen ML-DSA-65 ({ACVP_COMMIT}): {passed}/25 through the SDK and fips204"
        );
        assert_eq!(passed, 25);
    }

    #[test]
    fn nist_acvp_sigver_ml_dsa_65() {
        let v = vectors("sigver");
        assert!(holds(&v, 3, 35), "rippled's case (MLDSA65.cpp)");
        let (mut passed, mut through_sdk, mut accepted, mut refused) = (0, 0, 0, 0);
        for (group, test) in tests(&v) {
            assert_eq!(group["signatureInterface"], "external");
            assert_eq!(group["preHash"], "pure");
            let tc = &test["tcId"];
            let expected = test["testPassed"].as_bool().unwrap();
            let (pk, message, context) = (
                bytes(test, "pk"),
                bytes(test, "message"),
                bytes(test, "context"),
            );
            let signature = bytes(test, "signature");

            let key = VerifyingKey::<MlDsa65>::decode(
                &EncodedVerifyingKey::<MlDsa65>::try_from(pk.as_slice()).unwrap(),
            );
            let verdict = EncodedSignature::<MlDsa65>::try_from(signature.as_slice())
                .ok()
                .and_then(|s| Signature::<MlDsa65>::decode(&s))
                .is_some_and(|sig| key.verify_with_context(&message, &context, &sig));
            assert_eq!(verdict, expected, "tcId {tc} ({})", test["reason"]);
            if context.is_empty() {
                through_sdk += 1;
                assert_eq!(
                    mldsa65::verify(&pk, &message, &signature).unwrap(),
                    expected
                );
                assert_eq!(
                    verify_signing_data(&pk, &message, &signature).unwrap(),
                    expected
                );
            }
            if expected {
                // The SDK reads the test's secret key to its public key.
                assert_eq!(
                    mldsa65::public_key(&bytes(test, "sk")).unwrap(),
                    pk,
                    "tcId {tc}"
                );
                accepted += 1;
            } else {
                refused += 1;
            }
            passed += 1;
        }
        println!(
            "NIST ACVP sigVer ML-DSA-65 ({ACVP_COMMIT}): {passed}/15 as expected ({accepted} \
             accepted, {refused} refused); {through_sdk} with an empty context through the SDK"
        );
        assert_eq!(passed, 15);
        assert!(through_sdk >= 1);
    }
}

#[cfg(feature = "slhdsa")]
mod slh_dsa {
    use super::*;
    use xrpl_core::crypto::sha512_half;
    use xrpl_core::crypto::slhdsa::{self, test_vectors};

    fn vectors(mode: &str) -> Value {
        let text = match mode {
            "keygen" => include_str!("vectors/acvp_slh_dsa_sha2_128s_keygen.json"),
            "siggen" => include_str!("vectors/acvp_slh_dsa_sha2_128s_siggen.json"),
            "sigver" => include_str!("vectors/acvp_slh_dsa_sha2_128s_sigver.json"),
            _ => unreachable!(),
        };
        let v: Value = serde_json::from_str(text).unwrap();
        check_source(&v, "SLH-DSA-SHA2-128s");
        v
    }

    fn with_header(pk: &[u8]) -> Vec<u8> {
        let mut key = vec![slhdsa::PUBLIC_KEY_HEADER];
        key.extend_from_slice(pk);
        key
    }

    #[test]
    fn nist_acvp_keygen_slh_dsa_sha2_128s() {
        let v = vectors("keygen");
        assert!(holds(&v, 1, 1), "rippled's case (Sphincs.cpp)");
        let mut passed = 0;
        for (_, test) in tests(&v) {
            let tc = &test["tcId"];
            let (secret, public_key) = test_vectors::keypair_from_seeds(
                &array(test, "skSeed"),
                &array(test, "skPrf"),
                &array(test, "pkSeed"),
            );
            let (sk, pk) = (bytes(test, "sk"), bytes(test, "pk"));
            assert_eq!(*secret, sk, "tcId {tc}: secret key");
            assert_eq!(public_key, with_header(&pk), "tcId {tc}: public key");
            assert_eq!(
                slhdsa::public_key(&sk).unwrap(),
                with_header(&pk),
                "tcId {tc}"
            );
            passed += 1;
        }
        println!("NIST ACVP keyGen SLH-DSA-SHA2-128s ({ACVP_COMMIT}): {passed}/10 through the SDK");
        assert_eq!(passed, 10);
    }

    #[test]
    fn nist_acvp_siggen_slh_dsa_sha2_128s() {
        let v = vectors("siggen");
        // rippled's case, pinned there by the signature's SHA-512Half.
        let (_, rippled) = tests(&v)
            .find(|(g, t)| g["tgId"] == 19 && t["tcId"] == 157)
            .unwrap();
        assert_eq!(
            hex::encode_upper(sha512_half(&bytes(rippled, "signature"))),
            "D7327EAB357FF98E9B0C12150485CD0B57363579997925D18D400F647031A8E4"
        );
        let (mut passed, mut deterministic, mut hedged, mut empty_context) = (0, 0, 0, 0);
        for (group, test) in tests(&v) {
            assert_eq!(group["signatureInterface"], "external");
            assert_eq!(group["preHash"], "pure");
            let tc = &test["tcId"];
            let (sk, pk) = (bytes(test, "sk"), bytes(test, "pk"));
            let (message, context) = (bytes(test, "message"), bytes(test, "context"));
            let expected = bytes(test, "signature");
            assert_eq!(
                slhdsa::public_key(&sk).unwrap(),
                with_header(&pk),
                "tcId {tc}"
            );
            let addrnd: Option<[u8; 16]> = if group["deterministic"] == true {
                deterministic += 1;
                None
            } else {
                hedged += 1;
                Some(array(test, "additionalRandomness"))
            };
            let signature =
                test_vectors::sign_with_context(&sk, &message, &context, addrnd.as_ref()).unwrap();
            assert_eq!(signature, expected, "tcId {tc}: signature");
            if let (true, Some(addrnd)) = (context.is_empty(), addrnd) {
                // The code path every XRPL signature takes.
                empty_context += 1;
                let ours = test_vectors::sign_with_addrnd(&sk, &message, &addrnd).unwrap();
                assert_eq!(ours, expected, "tcId {tc}: sign_with_addrnd");
            }
            assert!(test_vectors::verify_with_context(
                &pk, &message, &context, &signature
            ));
            passed += 1;
        }
        println!(
            "NIST ACVP sigGen SLH-DSA-SHA2-128s ({ACVP_COMMIT}): {passed}/14 byte-identical \
             ({deterministic} deterministic, {hedged} with additionalRandomness; \
             {empty_context} hedged with an empty context, as XRPL signs)"
        );
        assert_eq!(passed, 14);
    }

    #[test]
    fn nist_acvp_sigver_slh_dsa_sha2_128s() {
        let v = vectors("sigver");
        let reason = |tc: u64| {
            tests(&v)
                .find(|(g, t)| g["tgId"] == 19 && t["tcId"] == tc)
                .map(|(_, t)| (t["testPassed"].clone(), t["reason"].clone()))
                .unwrap()
        };
        assert_eq!(reason(266).0, true, "rippled's passing case");
        assert_eq!(
            reason(253),
            (Value::Bool(false), Value::from("modified signature - R"))
        );
        let (mut passed, mut accepted, mut refused, mut through_verify) = (0, 0, 0, 0);
        for (_, test) in tests(&v) {
            let tc = &test["tcId"];
            let expected = test["testPassed"].as_bool().unwrap();
            let pk = bytes(test, "pk");
            let (message, context) = (bytes(test, "message"), bytes(test, "context"));
            let signature = bytes(test, "signature");
            assert_eq!(
                test_vectors::verify_with_context(&pk, &message, &context, &signature),
                expected,
                "tcId {tc} ({})",
                test["reason"]
            );
            if context.is_empty() {
                through_verify += 1;
                let key = with_header(&pk);
                assert_eq!(
                    slhdsa::verify(&key, &message, &signature).unwrap(),
                    expected
                );
                assert_eq!(
                    verify_signing_data(&key, &message, &signature).unwrap(),
                    expected
                );
            }
            if expected {
                accepted += 1;
            } else {
                refused += 1;
            }
            passed += 1;
        }
        println!(
            "NIST ACVP sigVer SLH-DSA-SHA2-128s ({ACVP_COMMIT}): {passed}/14 as expected \
             ({accepted} accepted, {refused} refused); {through_verify} with an empty context \
             through the SDK's verify"
        );
        assert_eq!(passed, 14);
    }
}
