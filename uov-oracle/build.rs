//! Compile pqov fac2ec1's reference code (OV-Ip, pkc) as `xrpld` compiles it
//! (`cmake/deps/pqov.cmake`, the `pqov_ref` and `pqov_aes_ffs` objects at
//! xrplf/alphanet-uov-falcon 8b755aec22), with the oracle's shim in place of
//! `utils_randombytes.c`. SHAKE256 comes from OpenSSL (pqov's default,
//! `_UTILS_OPENSSL_`), as in `xrpld`.
//!
//! PQOV_SRC must name a git checkout of https://github.com/pqov/pqov at exactly
//! fac2ec1fe6d8ea508eab4b98eb5341e1eed930a4, with its sources unmodified;
//! anything else stops the build. The sources are compiled from there and
//! never copied into this repository.

use std::path::PathBuf;
use std::process::Command;

const PQOV_COMMIT: &str = "fac2ec1fe6d8ea508eab4b98eb5341e1eed930a4";

/// The files `pqov.cmake` compiles into `pqov_ref`, without
/// `utils/utils_randombytes.c` (the shim supplies `randombytes`), plus the
/// portable AES of `pqov_aes_ffs`.
const SOURCES: &[&str] = &[
    "src/blas_matrix.c",
    "src/ov.c",
    "src/ov_keypair.c",
    "src/ov_keypair_computation.c",
    "src/ov_publicmap.c",
    "src/parallel_matrix_op.c",
    "src/ref/blas_matrix_ref.c",
    "utils/utils_hash.c",
    "utils/utils_prng.c",
    "utils/aes128_4r_ffs.c",
];

fn git(src: &PathBuf, args: &[&str]) -> std::process::Output {
    Command::new("git")
        .arg("-C")
        .arg(src)
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("uov-oracle: cannot run git in PQOV_SRC: {e}"))
}

fn main() {
    println!("cargo:rerun-if-env-changed=PQOV_SRC");
    println!("cargo:rerun-if-changed=csrc/oracle_shim.c");
    let src = PathBuf::from(std::env::var("PQOV_SRC").unwrap_or_else(|_| {
        panic!("uov-oracle: set PQOV_SRC to a pqov checkout at {PQOV_COMMIT}")
    }));
    let head = git(&src, &["rev-parse", "HEAD"]);
    let head = String::from_utf8_lossy(&head.stdout).trim().to_string();
    assert_eq!(
        head, PQOV_COMMIT,
        "uov-oracle: PQOV_SRC is at {head}, not {PQOV_COMMIT}"
    );
    let clean = git(&src, &["diff", "--quiet", "HEAD", "--", "src", "utils"]);
    assert!(
        clean.status.success(),
        "uov-oracle: PQOV_SRC has changes under src/ or utils/; the oracle compiles pqov as pinned"
    );
    let mut build = cc::Build::new();
    for file in SOURCES {
        let path = src.join(file);
        println!("cargo:rerun-if-changed={}", path.display());
        build.file(path);
    }
    build
        .file("csrc/oracle_shim.c")
        .include(src.join("src"))
        .include(src.join("utils"))
        .include(src.join("src/ref"))
        .define("_OV256_119_45", None)
        .define("_OV_PKC", None)
        .flag_if_supported("-std=c99")
        .opt_level(2)
        .warnings(false)
        .compile("pqov_ref_oracle");
    println!("cargo:rustc-link-lib=crypto");
}
