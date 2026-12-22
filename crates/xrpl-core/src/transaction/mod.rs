//! Transactions:
//!
//! - [`models`]: a typed struct for each of `rippled` 3.5.0's 86 transaction
//!   types, generated from its own definitions, with every field and flag,
//!   `new` for the required fields and `with_…` for the rest, and
//!   [`models::TxModel::validate`] for `rippled`'s checks that need no ledger.
//! - [`batch`]: `Batch` (XLS-56) — inner transactions, `BatchSigners`, the fee.
//! - [`loan`]: `LoanSet` (XLS-66) — the counterparty's `CounterpartySignature`.
//! - [`sponsor`]: a sponsor's `SponsorSignature`.
//! - `pq_key_set` (the `pq` feature): `PQKeySet`, publishing an ML-DSA-44 key
//!   to sign by reference (XRPLF's `xrplf/quantum` branch).
//! - `passkey` (the `passkey` feature): a transaction signed by a passkey, a
//!   WebAuthn assertion in a `PasskeySignature` (xrpld 5f17c29, AlphaNet).
//! - [`cost`]: what `rippled` charges for a transaction.
//! - [`metadata`]: what a transaction in a ledger did ([`TransactionMetadata`]).
//!
//! Any transaction can also be written directly as `rippled`'s JSON.

#[cfg(feature = "std")]
pub mod batch;
#[cfg(feature = "std")]
pub mod cost;
#[cfg(feature = "std")]
pub mod loan;
#[cfg(feature = "std")]
pub mod metadata;
#[cfg(feature = "std")]
pub mod migrate;
#[cfg(feature = "std")]
pub mod models;
#[cfg(feature = "passkey")]
pub mod passkey;
#[cfg(all(feature = "std", feature = "pq"))]
pub mod pq_key_set;
#[cfg(feature = "std")]
pub mod recover;
#[cfg(feature = "std")]
pub mod sponsor;

#[cfg(feature = "std")]
pub use metadata::{AffectedNode, DeliveredAmount, TransactionMetadata};

/// A transaction in any form this crate builds, as the `rippled` JSON the
/// signers, `autofill` and the codec take: a typed model
/// ([`models::Payment`], …) or a [`models::Tx`], each checked with
/// [`models::TxModel::validate`] first, or JSON (`serde_json::Value`, as
/// is).
///
/// ```
/// use xrpl_core::transaction::models;
/// use xrpl_core::transaction::ToTxJson;
/// use xrpl_core::types::Amount;
///
/// let payment = models::Payment::new(
///     "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     Amount::xrp(1_000_000)?,
/// );
/// let json = payment.to_tx_json()?;
/// assert_eq!(json["TransactionType"], "Payment");
/// assert_eq!(json.to_tx_json()?, json);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[cfg(feature = "std")]
pub trait ToTxJson {
    /// The transaction as `rippled` JSON, `TransactionType` included.
    ///
    /// ```
    /// use xrpl_core::transaction::{models, ToTxJson};
    /// use xrpl_core::types::Amount;
    ///
    /// let payment = models::Payment::new(
    ///     "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
    ///     "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
    ///     Amount::xrp(1_000_000)?,
    /// );
    /// let json = payment.to_tx_json()?;
    /// assert_eq!(json["TransactionType"], "Payment");
    /// assert_eq!(json["Destination"], "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe");
    /// assert_eq!(json["Amount"], "1000000");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// A [`CoreError`](crate::CoreError) when a model fails its checks
    /// ([`models::TxModel::validate`]) or does not serialize.
    fn to_tx_json(&self) -> Result<serde_json::Value, crate::CoreError>;
}

#[cfg(feature = "std")]
impl ToTxJson for serde_json::Value {
    fn to_tx_json(&self) -> Result<serde_json::Value, crate::CoreError> {
        Ok(self.clone())
    }
}

#[cfg(feature = "std")]
impl ToTxJson for models::Tx {
    fn to_tx_json(&self) -> Result<serde_json::Value, crate::CoreError> {
        self.validate()?;
        self.to_value()
    }
}

#[cfg(feature = "std")]
impl<T: models::TxModel> ToTxJson for T {
    fn to_tx_json(&self) -> Result<serde_json::Value, crate::CoreError> {
        self.validate()?;
        self.to_json()
    }
}
