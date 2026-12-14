//! The hash suite is a parameter, and swapping it changes the scheme.
//!
//! These tests exist to make that concrete rather than to be read as
//! encouragement: only `Shrincs256` is SHRINCS.

use xrpl_shrincs::{hash::Sha256, params::*, Shrincs, Shrincs256, Structure};

#[test]
fn the_default_entry_points_are_the_specified_scheme() {
    assert_eq!(Shrincs256::HASH, "SHA-256");
    let seed = [1u8; SEED_SIZE];
    let (sk_free, pk_free) = xrpl_shrincs::keygen(&seed, Structure::balanced(2).unwrap()).unwrap();
    let (sk_expl, pk_expl) =
        Shrincs::<Sha256>::keygen(&seed, Structure::balanced(2).unwrap()).unwrap();
    assert_eq!(sk_free, sk_expl, "the free functions must be Shrincs256");
    assert_eq!(pk_free, pk_expl);
}
