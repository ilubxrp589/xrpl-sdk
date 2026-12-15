//! The ring, the sizes and the limits, as `xrpld` and XRPLF/lether define
//! them (`include/xrpl/protocol/LatticeConfidential.h` and `Protocol.h` at
//! `xrpld` `5f17c29`; `xrpld/lether.h` at lether `e873392`).
//!
//! The ring is R_q = Z_q\[x\]/(x⁶⁴ + 1) with q = 2⁴³ + 725. A public key has
//! [`RANDOMNESS_RANK`] polynomials, a secret key and the `c` (or `u`) of a
//! ciphertext [`KEY_RANK`].
//!
//! ```
//! use xrpl_lattice::params;
//!
//! assert_eq!(params::Q, (1 << 43) + 725);
//! assert_eq!(params::POLY_BYTES, 352);
//! assert_eq!(params::PUBLIC_KEY_BYTES, 8_800);
//! assert_eq!(params::CIPHERTEXT_BYTES, 10_208);
//! assert_eq!(params::DELTA, 183_251_937_978); // round(q / (2t + 2))
//! ```

/// Coefficients of a polynomial (`kDegree`, `LETHER_D`).
pub const DEGREE: usize = 64;

/// The modulus q = 2⁴³ + 725 (`kModulus`, `LETHER_Q`).
pub const Q: u64 = 8_796_093_022_933;

/// Bits of a coefficient in its byte form: q is just above 2⁴³
/// (`kCoefficientBits`, `LETHER_COEFF_BITS`).
pub const COEFFICIENT_BITS: usize = 44;

/// Polynomials in a secret key and in the `c` (or `u`) of a ciphertext
/// (`kKeyRank`, `LETHER_M`).
pub const KEY_RANK: usize = 28;

/// Polynomials in a public key and in the randomness `r` (`kRandomnessRank`,
/// `LETHER_N`).
pub const RANDOMNESS_RANK: usize = 25;

/// t: the largest number of fresh ciphertexts whose sum decrypts
/// (`kMaxAdds`, `kLatticeMaxAdds`, `LETHER_T`). A balance message carries t
/// on every coefficient; a message coefficient is at most 2t.
pub const MAX_ADDS: u8 = 23;

/// Bits of a confidential amount (`kAmountBits`, `LETHER_K`).
pub const AMOUNT_BITS: usize = 32;

/// The largest confidential amount, and the largest total of an issuance's
/// confidential balances (`kLatticeMaxAmount`).
pub const MAX_AMOUNT: u64 = 0xFFFF_FFFF;

/// Parts of a Send's encryption: sender, destination, issuer
/// (`kSendParts`).
pub const SEND_PARTS: usize = 3;

/// Parts of a refresh's encryption: holder, issuer (`kRefreshParts`).
pub const REFRESH_PARTS: usize = 2;

/// Bytes of one polynomial (`kPolyBytes`, `kLatticePartLength`): 64 × 44
/// bits.
pub const POLY_BYTES: usize = DEGREE * COEFFICIENT_BITS / 8;

/// Bytes of a public key (`kPublicKeyBytes`).
pub const PUBLIC_KEY_BYTES: usize = RANDOMNESS_RANK * POLY_BYTES;

/// Bytes of a ciphertext (u, v) (`kCiphertextBytes`).
pub const CIPHERTEXT_BYTES: usize = (KEY_RANK + 1) * POLY_BYTES;

/// Bytes of an encryption with `parts` parts: c, then each part.
#[must_use]
pub const fn encryption_bytes(parts: usize) -> usize {
    (KEY_RANK + parts) * POLY_BYTES
}

/// Bytes of a Send's joined encryption (`SenderEncryptedAmount` ‖
/// `DestinationEncryptedAmount` ‖ `IssuerEncryptedAmount`): 10,912.
pub const SEND_ENCRYPTION_BYTES: usize = encryption_bytes(SEND_PARTS);

/// Bytes of a refresh's joined encryption (`HolderEncryptedAmount` ‖
/// `IssuerEncryptedAmount`): 10,560.
pub const REFRESH_ENCRYPTION_BYTES: usize = encryption_bytes(REFRESH_PARTS);

/// Bytes of a message in its byte form, one coefficient a byte
/// (`kMessageBytes`, `kLatticeMessageLength`): the end of a lattice
/// Clawback's `ZKProof`.
pub const MESSAGE_BYTES: usize = DEGREE;

/// The largest proof a verifier reads (`kMaxProofBytes`,
/// `kLatticeMaxProofLength`, `LETHER_MAX_PROOF_BYTES`).
pub const MAX_PROOF_BYTES: usize = 49_152;

/// round(a / b) for a ≥ 0, b > 0, halves away from zero (`round_div`,
/// `xrpld/lether-common.c:9-13`).
const fn round_div(a: u64, b: u64) -> u64 {
    (2 * a + b) / (2 * b)
}

/// Δ = round(q / (2t + 2)) = 183,251,937,978 (`lether_delta`): a message
/// coefficient m is encrypted as Δ m.
pub const DELTA: u64 = round_div(Q, 2 * MAX_ADDS as u64 + 2);

/// round(q / (4t + 4)) = 91,625,968,989 (`lether_half`): the largest
/// decryption noise.
pub const HALF: u64 = round_div(Q, 4 * MAX_ADDS as u64 + 4);

/// The modulus of a message coefficient's decryption, 2t + 2 = 48.
pub const MESSAGE_MODULUS: u8 = 2 * MAX_ADDS + 2;

/// Whether a proof of `len` bytes is of a length a verifier reads: 1 to
/// [`MAX_PROOF_BYTES`] (`isLatticeProofLength`, `ConfidentialTransfer.cpp`).
///
/// ```
/// use xrpl_lattice::params::is_proof_length;
///
/// assert!(!is_proof_length(0));
/// assert!(is_proof_length(1) && is_proof_length(49_152));
/// assert!(!is_proof_length(49_153));
/// ```
#[must_use]
pub const fn is_proof_length(len: usize) -> bool {
    len != 0 && len <= MAX_PROOF_BYTES
}

// The relations between the constants that xrpld's wrapper static_asserts
// (`LatticeConfidential.cpp:23-44`).
const _: () = {
    assert!(Q < (1 << COEFFICIENT_BITS));
    assert!(Q > (1 << (COEFFICIENT_BITS - 1)));
    assert!((DEGREE * COEFFICIENT_BITS).is_multiple_of(8));
    assert!(POLY_BYTES == 352);
    assert!(PUBLIC_KEY_BYTES == 8_800);
    assert!(CIPHERTEXT_BYTES == 10_208);
    assert!(SEND_ENCRYPTION_BYTES == 10_912);
    assert!(REFRESH_ENCRYPTION_BYTES == 10_560);
    assert!(DELTA == 183_251_937_978);
    assert!(HALF == 91_625_968_989);
    assert!(MESSAGE_MODULUS == 48);
};
