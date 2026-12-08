//! The vendored PQClean files are the ones liboqs 0.16.0 ships
//! (`5a1a854b0dc9f2141bdc771c555ee60c37950183`,
//! `src/sig/falcon/pqclean_falcon-padded-512_clean/`), byte for byte: an edit
//! to any of them fails here. The hashes are those of `vendor/README.md` and
//! `vendor/SHA256SUMS`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use sha2::{Digest, Sha256};

macro_rules! vendored {
    ($name:literal) => {
        (
            $name,
            &include_bytes!(concat!("../vendor/pqclean_falcon-padded-512_clean/", $name))[..],
        )
    };
}

/// Each vendored file and its SHA-256 at the pin.
const PINNED: [(&str, &str); 13] = [
    (
        "api.h",
        "65369cf11a9fe625ac6a62c84cb33a8852f888b353af7d59286cb067a76fba1b",
    ),
    (
        "codec.c",
        "8c3c3aa53b00baa8a745f34f89bca5068d2fcdb650bb74e84621f850f5869765",
    ),
    (
        "common.c",
        "33cabbc6a9bf9f6d6317d2a18eae33e78a301150e05eae057a14638c3e2e9e9d",
    ),
    (
        "fft.c",
        "fb101df89f537ede4a66e4c14b37961024a522ca0c5180b2c222ab61ffb602ac",
    ),
    (
        "fpr.c",
        "7e3d9cccd9c579d844fd32fcb84fdfbdb3d7c78fa6ecb64be095d7fddff04031",
    ),
    (
        "fpr.h",
        "6d4ffddd5036b74a2f724f90a31a86a43c607916f39bb650f64090e013e2864f",
    ),
    (
        "inner.h",
        "8023d7f0d63d655e084d0ccba956ea738ef00176ffa06f999cd478ffbb33bbb3",
    ),
    (
        "keygen.c",
        "e9e4763247b99167a4b5be785702a9bc7e9319083772ea361ca76a1e5a4af47c",
    ),
    (
        "LICENSE",
        "22da67750d11d64e523e0f8eff2327ffc74784a0987c0e54588859fccd68e6b9",
    ),
    (
        "pqclean.c",
        "1e5d690e95379d7b3091fad3eab154987160a2c5f06203db877fce761969edea",
    ),
    (
        "rng.c",
        "36aadfb0381fbfedf0dbea364678b1634133e2062a6309b085d0bb54964a0bf9",
    ),
    (
        "sign.c",
        "9e6c8805733482f0b77dda1d5cd103cc916cabf93ffa144aba90345befc0ba3e",
    ),
    (
        "vrfy.c",
        "d5f0383f62babf0c6f5db0967f608711cdef9984c2d869f6744eed71e7e2535f",
    ),
];

fn files() -> [(&'static str, &'static [u8]); 13] {
    [
        vendored!("api.h"),
        vendored!("codec.c"),
        vendored!("common.c"),
        vendored!("fft.c"),
        vendored!("fpr.c"),
        vendored!("fpr.h"),
        vendored!("inner.h"),
        vendored!("keygen.c"),
        vendored!("LICENSE"),
        vendored!("pqclean.c"),
        vendored!("rng.c"),
        vendored!("sign.c"),
        vendored!("vrfy.c"),
    ]
}

#[test]
fn every_vendored_file_is_the_pinned_one() {
    for ((name, bytes), (pinned_name, pinned)) in files().iter().zip(PINNED) {
        assert_eq!(*name, pinned_name);
        assert_eq!(hex::encode(Sha256::digest(bytes)), pinned, "{name} changed");
    }
}

#[test]
fn sha256sums_lists_the_same_files_and_hashes() {
    let listed: Vec<(String, String)> = include_str!("../vendor/SHA256SUMS")
        .lines()
        .map(|line| {
            let (hash, name) = line.split_once("  ").unwrap();
            (name.to_string(), hash.to_string())
        })
        .collect();
    let mut pinned: Vec<(String, String)> = PINNED
        .iter()
        .map(|(n, h)| (n.to_string(), h.to_string()))
        .collect();
    let mut sorted = listed.clone();
    sorted.sort();
    pinned.sort();
    assert_eq!(sorted, pinned);
}

/// The code is the "padded" Falcon-512 of PQClean, with the sizes `xrpld`
/// pins with `static_assert`s (`FalconAlgorithm.cpp:25-32`).
#[test]
fn the_api_header_is_falcon_padded_512() {
    let api = core::str::from_utf8(files()[0].1).unwrap();
    for line in [
        "#define PQCLEAN_FALCONPADDED512_CLEAN_CRYPTO_SECRETKEYBYTES   1281",
        "#define PQCLEAN_FALCONPADDED512_CLEAN_CRYPTO_PUBLICKEYBYTES   897",
        "#define PQCLEAN_FALCONPADDED512_CLEAN_CRYPTO_BYTES            666",
        "#define PQCLEAN_FALCONPADDED512_CLEAN_CRYPTO_ALGNAME          \"Falcon-padded-512\"",
    ] {
        assert!(api.contains(line), "{line}");
    }
    assert_eq!(xrpl_falcon::PUBLIC_KEY_LEN, 897);
    assert_eq!(xrpl_falcon::SECRET_KEY_LEN, 1281);
    assert_eq!(xrpl_falcon::SIGNATURE_LEN, 666);
}
