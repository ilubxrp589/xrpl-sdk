//! Compiles the vendored PQClean Falcon-512 code and the port of xrpld's key
//! functions, as xrpld's `cmake/deps/liboqs.cmake` does (XRPLF/rippled
//! `xrplf/falcon` @f8b9b53bea, lines 32-74):
//!
//! - the nine `.c` files of `pqclean_falcon-padded-512_clean` (liboqs 0.16.0)
//!   and nothing else of liboqs: the "clean" set emulates floating point with
//!   integers (`fpr.h`), so keys and signatures are the same bytes on every
//!   CPU; the AVX2 and AArch64 sets, which use the hardware's floating point,
//!   are not built;
//! - warnings off for that code (`-w`, as xrpld), since it is not ours to
//!   change;
//! - the shims first on the include path, so PQClean's `#include
//!   "fips202.h"` and `"randombytes.h"` find `csrc/shims` (SHAKE256 and the
//!   random source, both in Rust);
//! - `csrc/xrpl_falcon_keys.c` with warnings on, PQClean's headers read as
//!   system headers.
//!
//! The C code is always optimised (`-O2`), so a debug build runs the same
//! machine code as a release build and its tests are not slow.

use std::path::PathBuf;

const PQCLEAN: &str = "vendor/pqclean_falcon-padded-512_clean";
const SHIMS: &str = "csrc/shims";
const SOURCES: [&str; 9] = [
    "codec.c",
    "common.c",
    "fft.c",
    "fpr.c",
    "keygen.c",
    "pqclean.c",
    "rng.c",
    "sign.c",
    "vrfy.c",
];
const HEADERS: [&str; 4] = ["api.h", "fpr.h", "inner.h", "LICENSE"];

fn main() {
    for file in SOURCES.iter().chain(HEADERS.iter()) {
        println!("cargo:rerun-if-changed={PQCLEAN}/{file}");
    }
    for file in [
        "csrc/xrpl_falcon_keys.c",
        "csrc/xrpl_falcon_keys.h",
        "csrc/shims/fips202.h",
        "csrc/shims/randombytes.h",
    ] {
        println!("cargo:rerun-if-changed={file}");
    }

    // Absolute paths: the compiler need not run from the package directory.
    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default());
    let pqclean_dir = root.join(PQCLEAN);
    let shims_dir = root.join(SHIMS);

    let mut pqclean = cc::Build::new();
    pqclean
        .include(&shims_dir)
        .include(&pqclean_dir)
        .files(SOURCES.iter().map(|file| pqclean_dir.join(file)))
        .opt_level(2)
        .warnings(false)
        .extra_warnings(false);
    if pqclean.get_compiler().is_like_msvc() {
        pqclean.flag("/w");
    } else {
        pqclean.flag("-w");
    }
    pqclean.compile("halcyon_xrpl_falcon_pqclean");

    let mut glue = cc::Build::new();
    glue.include(&shims_dir)
        .include(root.join("csrc"))
        .file(root.join("csrc/xrpl_falcon_keys.c"))
        .opt_level(2);
    if glue.get_compiler().is_like_msvc() {
        glue.include(&pqclean_dir);
    } else {
        glue.flag("-isystem").flag(pqclean_dir.as_os_str());
    }
    glue.compile("halcyon_xrpl_falcon_glue");
}
