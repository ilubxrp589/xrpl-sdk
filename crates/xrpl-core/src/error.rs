//! The error type of every fallible function in this crate.

#[cfg(not(feature = "std"))]
use alloc::{boxed::Box, string::String};

/// Everything a core function can fail with. New variants may be added
/// in minor releases (`#[non_exhaustive]`): match with a `_` arm.
///
/// ```
/// use xrpl_core::address::decode_account_id;
/// use xrpl_core::CoreError;
///
/// // The last character mistyped.
/// match decode_account_id("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTx") {
///     Err(CoreError::InvalidChecksum { .. }) => {}
///     Err(other) => panic!("another error: {other}"),
///     Ok(_) => panic!("a typo was accepted"),
/// }
/// let err = decode_account_id("0OIl").unwrap_err();
/// assert!(matches!(err, CoreError::InvalidBase58(_)));
/// assert!(err.to_string().starts_with("invalid base58"));
/// ```
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CoreError {
    /// Not valid base58.
    #[error("invalid base58: {0}")]
    InvalidBase58(String),

    /// A base58check checksum does not match.
    #[error("invalid checksum: expected {expected:?}, got {got:?}")]
    InvalidChecksum {
        /// The checksum the payload hashes to.
        expected: [u8; 4],
        /// The checksum the string carries.
        got: [u8; 4],
    },

    /// Not a valid address.
    #[error("invalid account address: {0}")]
    InvalidAddress(String),

    /// Not a valid seed.
    #[error("invalid seed: {0}")]
    InvalidSeed(String),

    /// The codec could not encode or decode the value.
    #[error("codec error: {0}")]
    CodecError(String),

    /// Not a valid amount.
    #[error("invalid amount: {0}")]
    InvalidAmount(String),

    /// A field the definitions, or a type, do not have.
    #[error("unknown field: {0}")]
    UnknownField(String),

    /// Not a valid BIP-39 recovery phrase (the error names a word's
    /// position, never the word).
    #[error("invalid recovery phrase: {0}")]
    InvalidMnemonic(String),

    /// Not a valid BIP-32 derivation path.
    #[error("invalid derivation path: {0}")]
    InvalidDerivationPath(String),

    /// No key could be derived from the seed.
    #[error("key derivation failed")]
    KeyDerivationFailed,

    /// Signing or verifying failed.
    #[error("signing failed: {0}")]
    SigningFailed(String),

    /// A [`SigningKey`](crate::crypto::SigningKey) or
    /// [`AsyncSigningKey`](crate::crypto::AsyncSigningKey) of your own
    /// failed (a KMS that refused, a device that was unplugged: wrap its
    /// error with `.into()`), gave a public key that is not one the XRP
    /// Ledger takes, or gave a signature that does not verify.
    #[error("the signing key failed: {0}")]
    SigningKeyFailed(Box<dyn core::error::Error + Send + Sync + 'static>),

    /// A key (public or secret) of the wrong length.
    #[error("invalid key length: expected {expected} bytes, got {got}")]
    InvalidKeyLength {
        /// The length the key should have.
        expected: usize,
        /// The length it has.
        got: usize,
    },

    /// Not a valid currency code.
    #[error("invalid currency: {0}")]
    InvalidCurrency(String),

    /// Not valid hex.
    #[error("invalid hex: {0}")]
    InvalidHex(String),

    /// A value that breaks a rule (for example an unsigned transaction to hash).
    #[error("validation error: {0}")]
    ValidationError(String),

    /// The codec definitions in use are not the ones the transaction's
    /// network uses (its `NetworkID` belongs to another numbering profile), or
    /// a `server_definitions` answer does not hash to the hash it carries.
    /// Nothing was encoded or decoded: the same name has other numbers there.
    #[error("wrong definitions: {0}")]
    WrongDefinitions(String),

    /// A public key whose bytes name no key type this build knows: for
    /// example 33 bytes whose first byte is not `0x02`/`0x03` (secp256k1),
    /// `0xED` (Ed25519) or, with the `slhdsa` feature, `0xF5`. Nothing
    /// verifies against it. (Until this variant, such a key reached the
    /// secp256k1 check and was reported as [`CoreError::InvalidKeyLength`]
    /// with `expected: 33, got: 33`.)
    ///
    /// ```
    /// use xrpl_core::crypto::verify_signing_data;
    /// use xrpl_core::CoreError;
    ///
    /// let mut key = [0u8; 33];
    /// key[0] = 0xF4;
    /// let refused = verify_signing_data(&key, b"data", &[0; 70]).unwrap_err();
    /// assert!(matches!(refused, CoreError::UnknownKeyType(_)));
    /// assert!(refused.to_string().starts_with("unknown key type: a 33-byte public key starting 0xF4"));
    /// ```
    #[error("unknown key type: {0}")]
    UnknownKeyType(String),
}
