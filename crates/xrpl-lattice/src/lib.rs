//! The lattice confidential amounts of the XRP Ledger's
//! `ConfidentialTransferLattice` amendment, in Rust.
//!
//! XRPLF's `xrpld` (AlphaNet's build `5f17c29`) moves confidential MPT
//! amounts with Module-LWE encryption and LNP22 proofs from XRPLF/lether
//! (the "Lether" port, a C library on IBM's LaZer, `c2-xrpld` @`e873392`).
//! This crate is that layer rewritten in Rust, without the C:
//!
//! - [`params`]: the ring and the sizes (q = 2⁴³ + 725, 64 coefficients,
//!   keys of 25 polynomials, ciphertexts of 29, t = 23 adds);
//! - [`wire`]: the byte forms `xrpld` reads and writes (a polynomial is 64
//!   coefficients of 44 bits, little-endian; every coefficient below q),
//!   the ciphertext arithmetic its transactors apply (`add`, `subtract`,
//!   `part_of`, `zero_balance`, `zero_transfer`, `trivial`,
//!   `amount_message`) and the message of a lattice Clawback;
//! - [`context`]: the five context hashes a proof is bound to;
//! - [`keys`]: secret keys (s, e binary), public keys b = Aᵀs + e with the
//!   protocol's fixed A, encryption `c = A r + e_u`,
//!   `v_i = ⟨b_i, r⟩ + y_i + Δ m`, and decryption;
//! - [`verify`]: the five proofs (send, refresh, convertback, clawback,
//!   register), with the verdict `xrpld` gives: LaZer's `lnp-tbox`
//!   verifier and Lether's statements, in exact arithmetic modulo q;
//! - [`prove`]: the same five proofs made, with the transaction parts
//!   beside them (a Send's and a refresh's encryptions, a Clawback's
//!   message), after the statement is checked; constant time on the
//!   secrets, its bytes not the C's (by design), its proofs accepted by
//!   this verifier and by the C's.
//!
//! Every byte this crate writes is the byte `xrpld` writes: the byte forms
//! and the arithmetic follow `src/libxrpl/protocol/LatticeConfidential.cpp`,
//! the context hashes `ConfidentialTransfer.cpp` and mpt-crypto 1.0.2, and
//! the public key and the encryption `lether_public_key` and
//! `lether_encrypt` (`xrpld/lether-common.c`), checked against LE's own
//! demo data and against the C itself (the tests; `UPSTREAM.md`).
//!
//! The code that touches secrets (key generation, encryption randomness,
//! decryption, proving) runs in constant time: no branch, index or division depends
//! on a secret. Secret keys, randomness and decrypted messages are wiped on
//! drop, and their `Debug` prints nothing secret.
//!
//! ```
//! use xrpl_lattice::{keys::SecretKey, params, wire};
//!
//! // A key from 32 bytes of the caller's randomness (here fixed, for the example).
//! let key = SecretKey::from_seed(&[7; 32]);
//! let public = key.public_key();
//! assert_eq!(public.encode().len(), params::PUBLIC_KEY_BYTES); // 8,800
//!
//! // Encrypt 1,000 as a transfer message to that key, and decrypt it.
//! let message = wire::amount_message(1_000);
//! let encryption = xrpl_lattice::keys::encrypt(&[&public], &message, &[9; 32]).ok_or("a key")?;
//! let ciphertext = wire::part_of(&encryption, 0).ok_or("one part")?;
//! assert_eq!(key.decrypt(&ciphertext).transfer_value(), 1_000);
//!
//! // Ciphertexts add: a balance starts at zero_balance (t on every coefficient).
//! let balance = wire::add(&wire::zero_balance(), &ciphertext);
//! assert_eq!(key.decrypt(&balance).balance_value(), 1_000);
//! # Ok::<(), &'static str>(())
//! ```

#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(docsrs, feature(doc_cfg))]

extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

pub mod context;
pub mod keys;
pub mod params;
mod pp;
pub mod prove;
mod ring;
pub mod verify;
pub mod wire;

/// The XRPLF/lether commit this crate follows (`c2-xrpld`, 2026-12-09,
/// "register relation with exact binary (s, e) key equations"): the commit
/// XRPLF's `xrpld` pins (`external/lether/conandata.yml`).
pub const LETHER_COMMIT: &str = "e8733926a686d872d838ee87d60523a6b98e09e5";

/// The XRPLF `xrpld` commit whose wrapper, transactors and test vectors this
/// crate follows: AlphaNet's build `3.5.0-alphanet.3+5f17c29`.
pub const XRPLD_COMMIT: &str = "5f17c293ab9a84bf7057388e1e1af7321a7593e3";
