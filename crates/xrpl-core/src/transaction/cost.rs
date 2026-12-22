//! What `rippled` charges for a transaction: its base cost, as `rippled`
//! 3.5.0's `calculateBaseFee` computes it, before load and open-ledger
//! escalation scale it.
//!
//! | Transaction | Base cost |
//! |---|---|
//! | Most | one base fee, plus one per multi-signer (`Signers`) and per signer of a multi-signed `SponsorSignature` |
//! | `AccountDelete`, `AMMCreate`, `LedgerStateFix`, `QuantumRecover` (AlphaNet `c755b98`) | one owner reserve (signers add nothing) |
//! | `EscrowCreate` with a `Bytecode` of *n* bytes | as most, plus 9 base fees and 5 × *n* drops |
//! | `EscrowFinish` with a `Fulfillment` of *n* bytes | as most, plus 32 + *n* / 16 base fees |
//! | `EscrowFinish` with `Gas` | as most, plus the `Gas` allowance at the ledger's gas price, rounded up to a whole drop |
//! | `ConfidentialMPTConvert`, `…ConvertBack`, `…Send`, `…Clawback`, `…MergeInbox`, `…HolderKeyUpdate`, `…MirrorUpdate` | as most, plus 9 base fees |
//! | `ConfidentialMPTMigrate` (AlphaNet `c755b98`; only under `ConfidentialTransferLattice`) | as most, plus 34 base fees |
//! | `LoanSet` | as most, plus one base fee per signature in `CounterpartySignature` |
//! | `Batch` | two base fees, one per outer multi-signer, each inner transaction's own cost, one per `BatchSigners` signature |
//! | `PQKeySet` that publishes a key (`xrplf/quantum`) | as most, plus ⌊base fee × the bytes of its `PQPublicKey` / 10⌋ **drops**: not a whole number of base fees, so [`transaction_cost`] leaves it out and [`transaction_fee_drops`] adds it |
//!
//! `Bytecode` and `Gas` belong to the `SmartEscrow` amendment, which
//! `rippled` 3.5.0 knows but does not support (it cannot be enabled with
//! 3.5.0). The gas price is the ledger's `FeeSettings.GasPrice`, in
//! millionths of a drop per unit of gas; servers report it as
//! `validated_ledger.gas_price` once `SmartEscrow` is enabled.
//!
//! Two costs depend on the ledger and are not computed here:
//! `SetRegularKey` signed with the master key is free once (until the
//! account's `lsfPasswordSpent` flag is set; paying the usual fee is still
//! accepted), and `LoanPay` costs one more base fee for every five loan
//! payments beyond the first five that the payment covers.
//!
//! On mainnet in October 2026 a base fee is 10 drops and an owner reserve
//! 200,000 drops (0.2 XRP); read the current values from `server_state`
//! (`validated_ledger.base_fee` and `reserve_inc`) or the `FeeSettings`
//! ledger entry.

use crate::codec::definitions::Profile;
use crate::CoreError;
use serde_json::Value;

/// A transaction's base cost: so many base fees, owner reserves and drops,
/// and so much gas.
///
/// ```
/// use xrpl_core::transaction::cost::{transaction_cost, TransactionCost};
///
/// let delete = serde_json::json!({"TransactionType": "AccountDelete", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh"});
/// let cost = transaction_cost(&delete, 0)?;
/// assert_eq!(cost, TransactionCost::new(0, 1));
/// // At 10 drops per base fee and 200,000 per owner reserve:
/// assert_eq!(cost.drops(10, 200_000), 200_000);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct TransactionCost {
    /// Base fees (`FeeSettings.BaseFeeDrops`; the reference transaction costs one).
    pub base_fees: u64,
    /// Owner reserves (`FeeSettings.ReserveIncrementDrops`).
    pub owner_reserves: u64,
    /// Drops on top: 5 per byte of an `EscrowCreate`'s `Bytecode`.
    pub extra_drops: u64,
    /// Units of gas (an `EscrowFinish`'s `Gas` allowance), charged at the
    /// ledger's gas price: see [`Self::gas_drops`].
    pub gas: u64,
    /// How many transactions carry that gas: `rippled` rounds each one's
    /// charge up to a whole drop.
    gas_charges: u64,
}

impl TransactionCost {
    /// A cost of `base_fees` base fees and `owner_reserves` owner reserves,
    /// with no drops or gas on top.
    ///
    /// ```
    /// use xrpl_core::transaction::cost::TransactionCost;
    ///
    /// let cost = TransactionCost::new(1, 0);
    /// assert_eq!((cost.base_fees, cost.owner_reserves, cost.extra_drops, cost.gas), (1, 0, 0, 0));
    /// ```
    #[must_use]
    pub const fn new(base_fees: u64, owner_reserves: u64) -> Self {
        Self {
            base_fees,
            owner_reserves,
            extra_drops: 0,
            gas: 0,
            gas_charges: 0,
        }
    }

    /// With `extra_drops` drops on top.
    ///
    /// ```
    /// use xrpl_core::transaction::cost::TransactionCost;
    ///
    /// // An EscrowCreate with 1,000 bytes of Bytecode: 10 base fees and 5,000 drops.
    /// let cost = TransactionCost::new(10, 0).with_extra_drops(5_000);
    /// assert_eq!(cost.drops(10, 200_000), 5_100);
    /// ```
    #[must_use]
    pub const fn with_extra_drops(mut self, extra_drops: u64) -> Self {
        self.extra_drops = extra_drops;
        self
    }

    /// With `gas` units of gas, charged as one transaction's allowance.
    ///
    /// ```
    /// use xrpl_core::transaction::cost::TransactionCost;
    ///
    /// let cost = TransactionCost::new(1, 0).with_gas(1_000);
    /// assert_eq!(cost.gas_drops(1_500), 2); // 1,000 × 1,500 millionths = 1.5 drops, rounded up
    /// ```
    #[must_use]
    pub const fn with_gas(mut self, gas: u64) -> Self {
        self.gas = gas;
        self.gas_charges = if gas == 0 { 0 } else { 1 };
        self
    }

    /// The cost in drops, at `base_fee` drops per base fee and
    /// `owner_reserve` drops per owner reserve, plus [`Self::extra_drops`].
    /// Gas is not included: add [`Self::gas_drops`] when [`Self::gas`] is
    /// not 0. Saturates instead of overflowing.
    ///
    /// ```
    /// use xrpl_core::transaction::cost::TransactionCost;
    ///
    /// let delete = TransactionCost::new(0, 1);
    /// assert_eq!(delete.drops(10, 200_000), 200_000);
    /// ```
    #[must_use]
    pub fn drops(&self, base_fee: u64, owner_reserve: u64) -> u64 {
        self.base_fees
            .saturating_mul(base_fee)
            .saturating_add(self.owner_reserves.saturating_mul(owner_reserve))
            .saturating_add(self.extra_drops)
    }

    /// What the gas costs in drops at `gas_price` (the ledger's
    /// `FeeSettings.GasPrice`: millionths of a drop per unit of gas),
    /// rounded up to a whole drop as `rippled` rounds it. Exact for one
    /// transaction; for a `Batch` whose inner transactions carry gas,
    /// `rippled` rounds each one up separately, and this is at most one
    /// drop per such inner transaction (after the first) more.
    ///
    /// ```
    /// use xrpl_core::transaction::cost::TransactionCost;
    ///
    /// let cost = TransactionCost::new(1, 0).with_gas(2_000_000);
    /// assert_eq!(cost.gas_drops(10), 20);
    /// assert_eq!(TransactionCost::new(1, 0).gas_drops(10), 0);
    /// ```
    #[must_use]
    pub fn gas_drops(&self, gas_price: u64) -> u64 {
        let drops = (u128::from(self.gas) * u128::from(gas_price)).div_ceil(1_000_000);
        u64::try_from(drops)
            .unwrap_or(u64::MAX)
            .saturating_add(self.gas_charges.saturating_sub(1))
    }
}

/// The transaction types whose base cost is one owner reserve
/// (`calculateOwnerReserveFee`): `QuantumRecover`'s too, "the check of a
/// proof costs far more than the check of a signature"
/// (`QuantumRecover.cpp`, `xrplf/quantum-sunset` @`49dc7caf65`).
const OWNER_RESERVE_TYPES: [&str; 4] = [
    "AccountDelete",
    "AMMCreate",
    "LedgerStateFix",
    "QuantumRecover",
];

/// The base fees beyond one that a `ConfidentialMPTMigrate` costs
/// (`kLatticeFeeMultiplier`, `ConfidentialMPTMigrate::calculateBaseFee` at
/// `xrplf/confidential-balance-move` @`fb83da2288`): it exists only under
/// `ConfidentialTransferLattice`, so always 34.
const MIGRATE_FEE_MULTIPLIER: u64 = 34;

/// The Confidential MPT types, which cost 9 base fees more
/// (`kConfidentialFeeMultiplier`).
const CONFIDENTIAL_TYPES: [&str; 7] = [
    "ConfidentialMPTConvert",
    "ConfidentialMPTConvertBack",
    "ConfidentialMPTSend",
    "ConfidentialMPTClawback",
    "ConfidentialMPTMergeInbox",
    "ConfidentialMPTHolderKeyUpdate",
    "ConfidentialMPTMirrorUpdate",
];

/// The base cost of `tx` (JSON) as `rippled` 3.5.0 computes it, for the
/// transaction as it will be submitted. The multi-signers are counted from
/// its `Signers`; when they are not on it yet, pass how many there will be
/// as `signers` (0 for a single-signed transaction). The larger count is
/// used.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::transaction::cost::{transaction_cost, TransactionCost};
///
/// let payment = json!({"TransactionType": "Payment", "Account": "rA"});
/// assert_eq!(transaction_cost(&payment, 0)?, TransactionCost::new(1, 0));
/// assert_eq!(transaction_cost(&payment, 3)?.base_fees, 4);
///
/// let delete = json!({"TransactionType": "AccountDelete", "Account": "rA"});
/// assert_eq!(transaction_cost(&delete, 3)?, TransactionCost::new(0, 1));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::ValidationError`] if `tx` has no `TransactionType`, or a
/// `Batch` has no `RawTransactions`, or `Gas` is not a whole number;
/// [`CoreError::InvalidHex`] for a `Fulfillment` or `Bytecode` that is not
/// hex.
pub fn transaction_cost(tx: &Value, signers: usize) -> Result<TransactionCost, CoreError> {
    cost_with(tx, signers, false)
}

/// [`transaction_cost`] under `ConfidentialTransferLattice` (`lattice`) or
/// not.
fn cost_with(tx: &Value, signers: usize, lattice: bool) -> Result<TransactionCost, CoreError> {
    let invalid = |m: &str| CoreError::ValidationError(m.to_string());
    let kind = tx
        .get("TransactionType")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("the transaction has no TransactionType"))?;
    if OWNER_RESERVE_TYPES.contains(&kind) {
        return Ok(TransactionCost::new(0, 1));
    }
    let own_signers = count(
        tx.get("Signers")
            .and_then(Value::as_array)
            .map_or(0, Vec::len),
    );
    let sponsor_signers = count(
        tx.get("SponsorSignature")
            .and_then(|s| s.get("Signers"))
            .and_then(Value::as_array)
            .map_or(0, Vec::len),
    );
    // Transactor::calculateBaseFee: one, plus one per signer and sponsor signer.
    let mut cost = TransactionCost::new(
        1u64.saturating_add(own_signers.max(count(signers)))
            .saturating_add(sponsor_signers),
        0,
    );
    let add =
        |cost: &mut TransactionCost, n: u64| cost.base_fees = cost.base_fees.saturating_add(n);
    match kind {
        "EscrowCreate" => {
            // EscrowCreate::calculateBaseFee: ten base fees in all, and 5 drops a byte.
            if let Some(bytes) = hex_len(tx, "Bytecode")? {
                add(&mut cost, 9);
                cost.extra_drops = cost.extra_drops.saturating_add(bytes.saturating_mul(5));
            }
        }
        "EscrowFinish" => {
            if let Some(bytes) = hex_len(tx, "Fulfillment")? {
                add(&mut cost, 32u64.saturating_add(bytes / 16));
            }
            if let Some(gas) = tx.get("Gas") {
                // As the encoder (and rippled) reads a UInt32: a number or a decimal string.
                let gas = crate::codec::encode::read_uint32(gas)
                    .ok_or_else(|| invalid("Gas is a whole number of at most 32 bits"))?;
                cost = cost.with_gas(u64::from(gas));
            }
        }
        k if CONFIDENTIAL_TYPES.contains(&k) => {
            add(&mut cost, confidential_multiplier(k, tx, lattice));
        }
        "ConfidentialMPTMigrate" => add(&mut cost, MIGRATE_FEE_MULTIPLIER),
        // Under the lattice amendment, an issuer key's register proof costs
        // what a first Convert's does.
        "MPTokenIssuanceSet" if lattice && tx.get("ZKProof").is_some() => {
            add(&mut cost, CONFIDENTIAL_FEE_MULTIPLIER);
        }
        "LoanSet" => {
            if let Some(signature) = tx.get("CounterpartySignature") {
                let n = match signature.get("Signers").and_then(Value::as_array) {
                    Some(list) => count(list.len()),
                    None => u64::from(signature.get("TxnSignature").is_some()),
                };
                add(&mut cost, n);
            }
        }
        "Batch" => {
            // Batch::calculateBaseFee: one more base fee for the batch, each
            // inner transaction's own cost, one per BatchSigners signature.
            add(&mut cost, 1);
            let raw = tx
                .get("RawTransactions")
                .and_then(Value::as_array)
                .ok_or_else(|| invalid("a Batch has RawTransactions"))?;
            for wrapped in raw {
                let inner = wrapped.get("RawTransaction").unwrap_or(wrapped);
                let inner_cost = cost_with(inner, 0, lattice)?;
                add(&mut cost, inner_cost.base_fees);
                cost.owner_reserves = cost
                    .owner_reserves
                    .saturating_add(inner_cost.owner_reserves);
                cost.extra_drops = cost.extra_drops.saturating_add(inner_cost.extra_drops);
                cost.gas = cost.gas.saturating_add(inner_cost.gas);
                cost.gas_charges = cost.gas_charges.saturating_add(inner_cost.gas_charges);
            }
            for signer in tx
                .get("BatchSigners")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let signer = signer.get("BatchSigner").unwrap_or(signer);
                let n = if signer.get("TxnSignature").is_some() {
                    1
                } else {
                    count(
                        signer
                            .get("Signers")
                            .and_then(Value::as_array)
                            .map_or(0, Vec::len),
                    )
                };
                add(&mut cost, n);
            }
        }
        _ => {}
    }
    Ok(cost)
}

/// The name of XRPLF's lattice amendment, whose ID
/// ([`amendment_id`](crate::hashes::amendment_id)) [`FeeRules`] looks for.
#[cfg(feature = "lattice")]
#[cfg_attr(docsrs, doc(cfg(feature = "lattice")))]
pub const CONFIDENTIAL_TRANSFER_LATTICE: &str = "ConfidentialTransferLattice";

/// The base fees beyond one that a lattice proof of the send, convertback,
/// clawback and refresh relations costs (`kLatticeFeeMultiplier`, xrpld
/// `5f17c29`).
#[cfg(feature = "lattice")]
const LATTICE_FEE_MULTIPLIER: u64 = 34;

/// The base fees beyond one of the other confidential transactions
/// (`kConfidentialFeeMultiplier`).
const CONFIDENTIAL_FEE_MULTIPLIER: u64 = 9;

/// The fee rules of a network that the transaction's JSON does not show:
/// whether XRPLF's `ConfidentialTransferLattice` amendment is enabled (the
/// `lattice` feature). AlphaNet enables it; a private network of AlphaNet's
/// build may not, so the profile alone does not say.
///
/// Under the amendment (`calculateBaseFee` of each transactor at xrpld
/// `5f17c29`), with signers counted as ever:
///
/// | Transaction | Off | On |
/// |---|---|---|
/// | `ConfidentialMPTSend`, `ConfidentialMPTConvertBack`, `ConfidentialMPTClawback` | 1 + 9 | 1 + 34 |
/// | `ConfidentialMPTMergeInbox` with `ZKProof` (a refresh) | 1 + 9 | 1 + 34 |
/// | `ConfidentialMPTMergeInbox` without, `ConfidentialMPTConvert`, `…HolderKeyUpdate`, `…MirrorUpdate` | 1 + 9 | 1 + 9 |
/// | `MPTokenIssuanceSet` with `ZKProof` (an issuer key) | 1 | 1 + 9 |
///
/// ```
/// use serde_json::json;
/// use xrpl_core::hashes::amendment_id;
/// use xrpl_core::transaction::cost::{transaction_cost_with_rules, FeeRules, CONFIDENTIAL_TRANSFER_LATTICE};
///
/// // From the ledger's Amendments entry (Client::confidential_fee_rules in xrpl-client).
/// let on = FeeRules::from_enabled_amendments(&[amendment_id(CONFIDENTIAL_TRANSFER_LATTICE)]);
/// let send = json!({"TransactionType": "ConfidentialMPTSend", "Account": "rA"});
/// assert_eq!(transaction_cost_with_rules(&send, 0, on)?.base_fees, 35);
/// assert_eq!(transaction_cost_with_rules(&send, 0, FeeRules::default())?.base_fees, 10);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[cfg(feature = "lattice")]
#[cfg_attr(docsrs, doc(cfg(feature = "lattice")))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct FeeRules {
    /// Whether `ConfidentialTransferLattice` is enabled.
    pub confidential_transfer_lattice: bool,
}

#[cfg(feature = "lattice")]
impl FeeRules {
    /// The rules of a network whose enabled amendments are `enabled` (the
    /// `Amendments` list of its Amendments ledger entry).
    pub fn from_enabled_amendments<'a>(
        enabled: impl IntoIterator<Item = &'a crate::types::Hash256>,
    ) -> Self {
        let lattice = crate::hashes::amendment_id(CONFIDENTIAL_TRANSFER_LATTICE);
        FeeRules {
            confidential_transfer_lattice: enabled.into_iter().any(|id| *id == lattice),
        }
    }

    /// Whether `tx`'s cost depends on the rules: a Send, ConvertBack,
    /// Clawback, a MergeInbox or IssuanceSet with `ZKProof`, or a Batch
    /// holding one. For any other transaction, any rules give
    /// [`transaction_cost`]'s answer, and there is nothing to look up.
    ///
    /// ```
    /// use serde_json::json;
    /// use xrpl_core::transaction::cost::FeeRules;
    ///
    /// assert!(FeeRules::matter_for(&json!({"TransactionType": "ConfidentialMPTSend"})));
    /// assert!(!FeeRules::matter_for(&json!({"TransactionType": "ConfidentialMPTConvert"})));
    /// assert!(!FeeRules::matter_for(&json!({"TransactionType": "Payment"})));
    /// ```
    #[must_use]
    pub fn matter_for(tx: &Value) -> bool {
        let with_proof = tx.get("ZKProof").is_some();
        match tx.get("TransactionType").and_then(Value::as_str) {
            Some(
                "ConfidentialMPTSend" | "ConfidentialMPTConvertBack" | "ConfidentialMPTClawback",
            ) => true,
            Some("ConfidentialMPTMergeInbox" | "MPTokenIssuanceSet") => with_proof,
            Some("Batch") => tx
                .get("RawTransactions")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .any(|w| Self::matter_for(w.get("RawTransaction").unwrap_or(w))),
            _ => false,
        }
    }
}

/// The base cost of `tx` (JSON) under `rules`: [`transaction_cost`], with
/// the confidential transactions priced as a network with (or without)
/// `ConfidentialTransferLattice` prices them ([`FeeRules`]). With the
/// amendment off it is `transaction_cost`'s answer.
///
/// # Errors
///
/// As [`transaction_cost`].
#[cfg(feature = "lattice")]
#[cfg_attr(docsrs, doc(cfg(feature = "lattice")))]
pub fn transaction_cost_with_rules(
    tx: &Value,
    signers: usize,
    rules: FeeRules,
) -> Result<TransactionCost, CoreError> {
    cost_with(tx, signers, rules.confidential_transfer_lattice)
}

/// ⌊`base_fee` × `key_form_len` / 10⌋, saturating: what a publishing
/// `PQKeySet` pays beyond its base cost on `xrplf/quantum`
/// (`PQKeySet::calculateBaseFee`, `PQKeySet.cpp:46-61` at `683bd971f0`).
#[cfg(any(feature = "pq", test))]
pub(crate) fn pq_key_set_publication_drops(base_fee: u64, key_form_len: usize) -> u64 {
    Profile::Quantum.publication_fee_drops(base_fee, key_form_len)
}

/// The active profile and the bytes of `tx`'s key form, if `tx` is that
/// profile's key-publishing transaction with a key form (a publishing
/// `PQKeySet`, or `PublicKeySet` on `xrplf/uov`).
fn published_key_len(tx: &Value) -> Result<Option<(Profile, usize)>, CoreError> {
    let Some(profile) = Profile::active() else {
        return Ok(None);
    };
    let names = profile.key_publishing();
    if tx.get("TransactionType").and_then(Value::as_str) != Some(names.transaction) {
        return Ok(None);
    }
    match tx.get(names.key_field).and_then(Value::as_str) {
        None => Ok(None),
        Some(key) if key.len() % 2 == 0 && key.bytes().all(|b| b.is_ascii_hexdigit()) => {
            Ok(Some((profile, key.len() / 2)))
        }
        Some(_) => Err(CoreError::InvalidHex(format!(
            "{} is not an even number of hex digits",
            names.key_field
        ))),
    }
}

/// What `rippled` charges for `tx`, in drops, at `base_fee` drops per base
/// fee and `owner_reserve` drops per owner reserve: [`transaction_cost`]'s
/// [`TransactionCost::drops`], plus, for a `PQKeySet` that publishes a key
/// (XRPLF's `xrplf/quantum` branch, `PQKeySet.cpp:46-61`), ⌊`base_fee` × the
/// bytes of its `PQPublicKey` / 10⌋ drops, which are not a whole number of
/// base fees. For every other transaction it is `transaction_cost(tx,
/// signers)?.drops(base_fee, owner_reserve)`. Saturates instead of
/// overflowing.
///
/// The publication fee follows the active definitions' profile
/// ([`Profile::publication_fee_drops`]): on AlphaNet
/// ([`Definitions::scope`](crate::codec::Definitions::scope) with
/// [`Definitions::alphanet`](crate::codec::Definitions::alphanet)) a
/// publishing `PQKeySet` pays one drop per byte of its key form instead,
/// and on `xrplf/uov` the transaction is `PublicKeySet` with `KeyForm`.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::transaction::cost::transaction_fee_drops;
///
/// // Publishing an ML-DSA-44 key (a 1314-byte key form) at a 10-drop base fee.
/// let publish = json!({"TransactionType": "PQKeySet", "PQPublicKey": format!("F002{}", "00".repeat(1312))});
/// assert_eq!(transaction_fee_drops(&publish, 0, 10, 200_000)?, 10 + 1314);
/// // Deleting one pays the base fee.
/// let delete = json!({"TransactionType": "PQKeySet", "PQKeyID": "AB".repeat(20)});
/// assert_eq!(transaction_fee_drops(&delete, 0, 10, 200_000)?, 10);
/// assert_eq!(transaction_fee_drops(&json!({"TransactionType": "Payment"}), 2, 10, 200_000)?, 30);
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// Those of [`transaction_cost`], and [`CoreError::InvalidHex`] for a
/// `PQPublicKey` that is not hex.
pub fn transaction_fee_drops(
    tx: &Value,
    signers: usize,
    base_fee: u64,
    owner_reserve: u64,
) -> Result<u64, CoreError> {
    let drops = transaction_cost(tx, signers)?.drops(base_fee, owner_reserve);
    Ok(match published_key_len(tx)? {
        Some((profile, len)) => drops.saturating_add(profile.publication_fee_drops(base_fee, len)),
        None => drops,
    })
}

/// The base fees beyond one of the confidential type `kind`: 9, or under
/// the lattice amendment 34 for the relations with a heavy proof.
fn confidential_multiplier(kind: &str, tx: &Value, lattice: bool) -> u64 {
    #[cfg(feature = "lattice")]
    {
        let heavy = match kind {
            "ConfidentialMPTSend" | "ConfidentialMPTConvertBack" | "ConfidentialMPTClawback" => {
                true
            }
            "ConfidentialMPTMergeInbox" => tx.get("ZKProof").is_some(),
            _ => false,
        };
        if lattice && heavy {
            return LATTICE_FEE_MULTIPLIER;
        }
    }
    let _ = (kind, tx, lattice);
    CONFIDENTIAL_FEE_MULTIPLIER
}

fn count(n: usize) -> u64 {
    u64::try_from(n).unwrap_or(u64::MAX)
}

/// The length in bytes of hex field `name`, if `tx` has it.
fn hex_len(tx: &Value, name: &str) -> Result<Option<u64>, CoreError> {
    let Some(hex) = tx.get(name).and_then(Value::as_str) else {
        return Ok(None);
    };
    if hex.len() % 2 != 0 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(CoreError::InvalidHex(format!(
            "{name} is not an even number of hex digits"
        )));
    }
    Ok(Some(count(hex.len() / 2)))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cost(tx: Value) -> (u64, u64) {
        let c = transaction_cost(&tx, 0).unwrap();
        (c.base_fees, c.owner_reserves)
    }

    #[test]
    fn the_rules_of_rippled_3_5_0() {
        assert_eq!(cost(json!({"TransactionType": "Payment"})), (1, 0));
        assert_eq!(
            cost(json!({"TransactionType": "Payment", "Signers": [{}, {}, {}]})),
            (4, 0)
        );
        assert_eq!(
            cost(json!({"TransactionType": "Payment", "SponsorSignature": {"Signers": [{}, {}]}})),
            (3, 0)
        );
        for kind in ["AccountDelete", "AMMCreate", "LedgerStateFix"] {
            assert_eq!(
                cost(json!({"TransactionType": kind, "Signers": [{}, {}]})),
                (0, 1),
                "{kind}"
            );
        }
        // 100 bytes of fulfillment: 1 + 32 + 100/16 = 39.
        let fulfillment = "A0".repeat(100);
        assert_eq!(
            cost(json!({"TransactionType": "EscrowFinish", "Fulfillment": fulfillment})),
            (39, 0)
        );
        assert_eq!(cost(json!({"TransactionType": "EscrowFinish"})), (1, 0));
        assert!(transaction_cost(
            &json!({"TransactionType": "EscrowFinish", "Fulfillment": "A0Z"}),
            0
        )
        .is_err());
        for kind in CONFIDENTIAL_TYPES {
            assert_eq!(cost(json!({"TransactionType": kind})), (10, 0), "{kind}");
        }
        // 3.5.0's SmartEscrow: 1,000 bytes of Bytecode = 10 base fees and 5,000 drops.
        let create = json!({"TransactionType": "EscrowCreate", "Bytecode": "00".repeat(1000)});
        let c = transaction_cost(&create, 0).unwrap();
        assert_eq!(
            (c.base_fees, c.extra_drops, c.drops(10, 0)),
            (10, 5_000, 5_100)
        );
        assert_eq!(cost(json!({"TransactionType": "EscrowCreate"})), (1, 0));
        assert!(transaction_cost(
            &json!({"TransactionType": "EscrowCreate", "Bytecode": "0"}),
            0
        )
        .is_err());
        // Gas: allowance × price / 1,000,000, rounded up (EscrowFinish::calculateBaseFee).
        let finish = json!({"TransactionType": "EscrowFinish", "Gas": 1_000_001});
        let c = transaction_cost(&finish, 0).unwrap();
        assert_eq!(
            (c.base_fees, c.gas, c.gas_drops(1), c.gas_drops(0)),
            (1, 1_000_001, 2, 0)
        );
        assert_eq!(c.drops(10, 0), 10, "drops() leaves the gas out");
        let as_text = json!({"TransactionType": "EscrowFinish", "Gas": "1000001"});
        assert_eq!(transaction_cost(&as_text, 0).unwrap().gas, 1_000_001);
        for bad in [
            json!(-1),
            json!(1.5),
            json!("ten"),
            json!(u64::from(u32::MAX) + 1),
        ] {
            let tx = json!({"TransactionType": "EscrowFinish", "Gas": bad});
            assert!(transaction_cost(&tx, 0).is_err(), "{tx}");
        }
        assert_eq!(
            cost(
                json!({"TransactionType": "LoanSet", "CounterpartySignature": {"Signers": [{}, {}]}})
            ),
            (3, 0)
        );
        assert_eq!(
            cost(
                json!({"TransactionType": "LoanSet", "CounterpartySignature": {"TxnSignature": "AB"}})
            ),
            (2, 0)
        );
        assert_eq!(cost(json!({"TransactionType": "LoanSet"})), (1, 0));
        assert!(transaction_cost(&json!({"Account": "rA"}), 0).is_err());
    }

    #[test]
    fn expected_signers_count_when_not_on_the_transaction_yet() {
        let tx = json!({"TransactionType": "Payment"});
        assert_eq!(transaction_cost(&tx, 2).unwrap().base_fees, 3);
        let signed = json!({"TransactionType": "Payment", "Signers": [{}, {}, {}]});
        assert_eq!(transaction_cost(&signed, 2).unwrap().base_fees, 4);
    }

    #[test]
    fn a_batch_counts_its_inner_transactions_and_signers() {
        let batch = json!({
            "TransactionType": "Batch",
            "RawTransactions": [
                {"RawTransaction": {"TransactionType": "Payment"}},
                {"RawTransaction": {"TransactionType": "AccountDelete"}},
                {"RawTransaction": {"TransactionType": "EscrowFinish", "Fulfillment": "A0".repeat(32)}},
            ],
            "BatchSigners": [
                {"BatchSigner": {"TxnSignature": "AB"}},
                {"BatchSigner": {"Signers": [{}, {}, {}]}},
            ],
        });
        // 2 + Payment 1 + EscrowFinish (1 + 32 + 2) + signatures 1 + 3; one reserve.
        assert_eq!(cost(batch), (42, 1));
        assert!(transaction_cost(&json!({"TransactionType": "Batch"}), 0).is_err());
    }

    /// `PQKeySet::calculateBaseFee` (`xrplf/quantum` @`683bd971f0`): the base
    /// cost, plus ⌊base × key form bytes / 10⌋ drops when publishing.
    #[test]
    fn a_pq_key_set_pays_for_the_bytes_it_publishes() {
        let form = format!("F002{}", "AB".repeat(1312));
        let publish = json!({"TransactionType": "PQKeySet", "PQPublicKey": form});
        assert_eq!(cost(publish.clone()), (1, 0));
        assert_eq!(transaction_fee_drops(&publish, 0, 10, 0).unwrap(), 1324);
        // ⌊12 × 1314 / 10⌋ = 1576, so 1588 with the base fee.
        assert_eq!(transaction_fee_drops(&publish, 0, 12, 0).unwrap(), 1588);
        // Signed by two multi-signers: two base fees more.
        assert_eq!(transaction_fee_drops(&publish, 2, 10, 0).unwrap(), 1344);
        let delete = json!({"TransactionType": "PQKeySet", "PQKeyID": "AB".repeat(20)});
        assert_eq!(transaction_fee_drops(&delete, 0, 10, 0).unwrap(), 10);
        assert_eq!(pq_key_set_publication_drops(u64::MAX, 1314), u64::MAX);
        let odd = json!({"TransactionType": "PQKeySet", "PQPublicKey": "F00"});
        assert!(transaction_fee_drops(&odd, 0, 10, 0).is_err());
    }

    #[test]
    fn a_batch_adds_up_its_inner_drops_and_gas() {
        let batch = json!({
            "TransactionType": "Batch",
            "RawTransactions": [
                {"RawTransaction": {"TransactionType": "EscrowCreate", "Bytecode": "00".repeat(10)}},
                {"RawTransaction": {"TransactionType": "EscrowFinish", "Gas": 500_000}},
                {"RawTransaction": {"TransactionType": "EscrowFinish", "Gas": 500_000}},
            ],
        });
        let c = transaction_cost(&batch, 0).unwrap();
        // 2 + EscrowCreate 10 + two EscrowFinish 1 each; 50 drops of bytecode.
        assert_eq!((c.base_fees, c.extra_drops, c.gas), (14, 50, 1_000_000));
        // rippled: ceil(0.5 × 3) + ceil(0.5 × 3) = 2 + 2 = 4 drops; the bound is ceil(3) + 1.
        assert_eq!(c.gas_drops(3), 4);
        // At 2 millionths: 1 + 1 = 2 drops, and the bound is 2 + 1.
        assert_eq!(c.gas_drops(2), 3);
    }

    #[test]
    fn drops() {
        let c = TransactionCost::new(3, 1);
        assert_eq!(c.drops(10, 200_000), 200_030);
        assert_eq!(c.drops(u64::MAX, 1), u64::MAX);
        assert_eq!(c.with_extra_drops(7).drops(10, 200_000), 200_037);
        let gas = TransactionCost::new(0, 0).with_gas(u64::MAX);
        assert_eq!(gas.gas_drops(u64::MAX), u64::MAX);
    }
}
