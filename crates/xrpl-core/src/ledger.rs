//! Ledger hashes, as `rippled` computes them: the hash of a ledger header,
//! and the roots of its transaction and state trees (SHAMaps).
//!
//! A ledger's hash covers its header, and the header holds the root hash of
//! the tree of its transactions (`transaction_hash`) and of its state
//! (`account_hash`). Rebuilding the transaction tree from a ledger's
//! transactions and comparing it with the header, then hashing the header
//! and comparing it with the ledger's hash, shows that the transactions are
//! exactly the ones that ledger holds: none added, removed or changed.
//! Whether the ledger hash itself is the network's is a separate question,
//! answered by comparing it with one from a source you trust (another
//! server, or the validations of trusted validators).
//!
//! ```text
//! ledger hash  = SHA-512Half("LWR\0" ‖ header, 118 bytes)
//! tx leaf      = SHA-512Half("SND\0" ‖ VL(tx) ‖ VL(meta) ‖ tx ID)
//! state leaf   = SHA-512Half("MLN\0" ‖ entry ‖ entry ID)
//! inner node   = SHA-512Half("MIN\0" ‖ 16 child hashes, zero for an empty branch)
//! ```
//!
//! A tree's root is always an inner node; below it, a branch that holds one
//! item is that item's leaf. An empty tree hashes to zero.
//!
//! # WitnessSeparation
//!
//! XRPLF's `xrplf/quantum` branch of `xrpld` (at `683bd971f0`) adds the
//! [`WITNESS_SEPARATION`] amendment. In a ledger whose **parent's** rules
//! enable it, each transaction-tree leaf holds the transaction **without its
//! top-level non-signing fields** (its "witnesses": `TxnSignature`, `Signers`,
//! `SponsorSignature`, `CounterpartySignature`, `BatchSigners`,
//! `PQKeySignature`, a `PaymentChannelClaim`'s `Signature`), while the leaf's
//! key stays the ID of the **full** transaction (`Ledger.cpp:582-593`,
//! `Ledger::rawTxInsert`):
//!
//! ```text
//! tx leaf      = SHA-512Half("SND\0" ‖ VL(tx without its signatures) ‖ VL(meta) ‖ full tx ID)
//! ```
//!
//! So a stored transaction no longer hashes to its ID: `xrpld` writes the ID
//! beside each `tx_blob` in a binary `ledger` answer (`hash`,
//! `LedgerToJson.cpp:148-151`), and [`verify_ledger_response`] keys such a
//! leaf by that `hash`. The rebuilt tree still proves it, because the key is
//! inside every leaf hash (`SHAMapTxPlusMetaLeafNode.h:54`) and the root is in
//! the header the ledger hash covers. Transaction IDs, `account_hash` and
//! metadata do not change; the leaves, `transaction_hash` and the ledger hash
//! do. [`witness_separated_blob`] gives the bytes such a ledger stores for a
//! transaction, and [`transaction_tree_hash_with_ids`] builds a tree from
//! leaves keyed by known IDs.

use crate::codec::field::encode_vl;
use crate::crypto::sha512_half;
use crate::types::Hash256;
use crate::CoreError;

/// A ledger header: what the ledger's hash covers.
///
/// ```
/// use xrpl_core::ledger::LedgerHeader;
///
/// // Mainnet ledger 107852951, as rippled's `ledger` method returns it.
/// let header = LedgerHeader::from_json(&serde_json::json!({
///     "ledger_index": "107852951",
///     "total_coins": "99985585808150845",
///     "parent_hash": "711923FB0F74D50DB0413DBD0B53CB555C8013F899A4B0D3F0293E005969C17C",
///     "transaction_hash": "6AEA36387F6EC51B3885D9CA6BD34017A7DC69B2EA1FFC3CD486ABE8D27D019D",
///     "account_hash": "8A981B51E1282D88C0D0E5EADDA02B4A3683F655F6C5464A5178F8104631BA39",
///     "parent_close_time": 846088132,
///     "close_time": 846088140,
///     "close_time_resolution": 10,
///     "close_flags": 0
/// }))?;
/// assert_eq!(
///     header.hash().to_string(),
///     "76768FFFD98D55385887C1018EB1074A9F8745512E84AB09250EE76B54BEDC93"
/// );
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LedgerHeader {
    /// The ledger's sequence number (`ledger_index`).
    pub ledger_index: u32,
    /// The XRP in existence, in drops (`total_coins`).
    pub total_coins: u64,
    /// The previous ledger's hash (`parent_hash`).
    pub parent_hash: Hash256,
    /// The root of the transaction tree (`transaction_hash`).
    pub transaction_hash: Hash256,
    /// The root of the state tree (`account_hash`).
    pub account_hash: Hash256,
    /// The previous ledger's close time, in seconds since 2000-01-01 UTC
    /// (`parent_close_time`).
    pub parent_close_time: u32,
    /// The close time, in seconds since 2000-01-01 UTC (`close_time`).
    pub close_time: u32,
    /// How finely the close time was rounded, in seconds
    /// (`close_time_resolution`).
    pub close_time_resolution: u8,
    /// Close flags (`close_flags`; 1 = the validators did not agree on a
    /// close time).
    pub close_flags: u8,
}

impl LedgerHeader {
    /// A header's length when serialized.
    pub const SIZE: usize = 118;

    /// The header's bytes, as `rippled` serializes it (and as its `ledger`
    /// method returns it in `ledger_data` with `binary: true`).
    ///
    /// ```
    /// use xrpl_core::ledger::LedgerHeader;
    ///
    /// # let header = LedgerHeader::from_json(&serde_json::json!({
    /// #     "ledger_index": 107852951, "total_coins": "99985585808150845",
    /// #     "parent_hash": "711923FB0F74D50DB0413DBD0B53CB555C8013F899A4B0D3F0293E005969C17C",
    /// #     "transaction_hash": "6AEA36387F6EC51B3885D9CA6BD34017A7DC69B2EA1FFC3CD486ABE8D27D019D",
    /// #     "account_hash": "8A981B51E1282D88C0D0E5EADDA02B4A3683F655F6C5464A5178F8104631BA39",
    /// #     "parent_close_time": 846088132, "close_time": 846088140,
    /// #     "close_time_resolution": 10, "close_flags": 0
    /// # }))?;
    /// // `header`: mainnet ledger 107852951's (see `LedgerHeader`).
    /// let bytes = header.to_bytes();
    /// assert_eq!(bytes.len(), LedgerHeader::SIZE);
    /// assert_eq!(bytes[..4], 107_852_951u32.to_be_bytes());
    /// assert_eq!(LedgerHeader::from_bytes(&bytes)?, header);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    #[must_use]
    pub fn to_bytes(&self) -> [u8; Self::SIZE] {
        let mut out = [0u8; Self::SIZE];
        let parts: [&[u8]; 9] = [
            &self.ledger_index.to_be_bytes(),
            &self.total_coins.to_be_bytes(),
            &self.parent_hash.0,
            &self.transaction_hash.0,
            &self.account_hash.0,
            &self.parent_close_time.to_be_bytes(),
            &self.close_time.to_be_bytes(),
            &[self.close_time_resolution],
            &[self.close_flags],
        ];
        let mut rest: &mut [u8] = &mut out;
        for part in parts {
            let (head, tail) = rest.split_at_mut(part.len());
            head.copy_from_slice(part);
            rest = tail;
        }
        out
    }

    /// A header from its 118 bytes (`ledger_data` of a binary `ledger`).
    ///
    /// ```
    /// use xrpl_core::ledger::LedgerHeader;
    ///
    /// # let header = LedgerHeader::from_json(&serde_json::json!({
    /// #     "ledger_index": 107852951, "total_coins": "99985585808150845",
    /// #     "parent_hash": "711923FB0F74D50DB0413DBD0B53CB555C8013F899A4B0D3F0293E005969C17C",
    /// #     "transaction_hash": "6AEA36387F6EC51B3885D9CA6BD34017A7DC69B2EA1FFC3CD486ABE8D27D019D",
    /// #     "account_hash": "8A981B51E1282D88C0D0E5EADDA02B4A3683F655F6C5464A5178F8104631BA39",
    /// #     "parent_close_time": 846088132, "close_time": 846088140,
    /// #     "close_time_resolution": 10, "close_flags": 0
    /// # }))?;
    /// // `header`: mainnet ledger 107852951's (see `LedgerHeader`).
    /// let bytes = header.to_bytes();
    /// assert_eq!(LedgerHeader::from_bytes(&bytes)?, header);
    /// assert!(LedgerHeader::from_bytes(&bytes[..117]).is_err());
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::ValidationError`] for any other length.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CoreError> {
        let bytes: &[u8; Self::SIZE] = bytes.try_into().map_err(|_| {
            CoreError::ValidationError(format!(
                "a ledger header is {} bytes, not {}",
                Self::SIZE,
                bytes.len()
            ))
        })?;
        let (ledger_index, rest) = take::<4>(bytes);
        let (total_coins, rest) = take::<8>(rest);
        let (parent_hash, rest) = take::<32>(rest);
        let (transaction_hash, rest) = take::<32>(rest);
        let (account_hash, rest) = take::<32>(rest);
        let (parent_close_time, rest) = take::<4>(rest);
        let (close_time, rest) = take::<4>(rest);
        let ([close_time_resolution], rest) = take::<1>(rest);
        let ([close_flags], _) = take::<1>(rest);
        Ok(Self {
            ledger_index: u32::from_be_bytes(ledger_index),
            total_coins: u64::from_be_bytes(total_coins),
            parent_hash: Hash256(parent_hash),
            transaction_hash: Hash256(transaction_hash),
            account_hash: Hash256(account_hash),
            parent_close_time: u32::from_be_bytes(parent_close_time),
            close_time: u32::from_be_bytes(close_time),
            close_time_resolution,
            close_flags,
        })
    }

    /// A header from `rippled`'s JSON for it (the `ledger` object of its
    /// `ledger` method): `ledger_index` and `total_coins` may be strings (API
    /// version 1) or numbers.
    ///
    /// ```
    /// use xrpl_core::ledger::LedgerHeader;
    ///
    /// // Mainnet ledger 107852951, as rippled's `ledger` method (API version 2) returns it.
    /// let header = LedgerHeader::from_json(&serde_json::json!({
    ///     "ledger_index": 107852951, "total_coins": "99985585808150845",
    ///     "parent_hash": "711923FB0F74D50DB0413DBD0B53CB555C8013F899A4B0D3F0293E005969C17C",
    ///     "transaction_hash": "6AEA36387F6EC51B3885D9CA6BD34017A7DC69B2EA1FFC3CD486ABE8D27D019D",
    ///     "account_hash": "8A981B51E1282D88C0D0E5EADDA02B4A3683F655F6C5464A5178F8104631BA39",
    ///     "parent_close_time": 846088132, "close_time": 846088140,
    ///     "close_time_resolution": 10, "close_flags": 0
    /// }))?;
    /// assert_eq!((header.ledger_index, header.close_time), (107_852_951, 846_088_140));
    /// assert_eq!(header.total_coins, 99_985_585_808_150_845);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::ValidationError`] for a missing or malformed field.
    pub fn from_json(header: &serde_json::Value) -> Result<Self, CoreError> {
        let field = |name: &str| {
            header.get(name).ok_or_else(|| {
                CoreError::ValidationError(format!("the ledger header has no {name}"))
            })
        };
        let number = |name: &str| -> Result<u64, CoreError> {
            let value = field(name)?;
            value
                .as_u64()
                .or_else(|| value.as_str().and_then(|s| s.parse().ok()))
                .ok_or_else(|| CoreError::ValidationError(format!("{name} is not a whole number")))
        };
        let small = |name: &str| -> Result<u32, CoreError> {
            u32::try_from(number(name)?)
                .map_err(|_| CoreError::ValidationError(format!("{name} is above 2^32")))
        };
        let byte = |name: &str| -> Result<u8, CoreError> {
            u8::try_from(number(name)?)
                .map_err(|_| CoreError::ValidationError(format!("{name} is above 255")))
        };
        let hash = |name: &str| -> Result<Hash256, CoreError> {
            Hash256::from_hex(field(name)?.as_str().unwrap_or_default())
        };
        Ok(Self {
            ledger_index: small("ledger_index")?,
            total_coins: number("total_coins")?,
            parent_hash: hash("parent_hash")?,
            transaction_hash: hash("transaction_hash")?,
            account_hash: hash("account_hash")?,
            parent_close_time: small("parent_close_time")?,
            close_time: small("close_time")?,
            close_time_resolution: byte("close_time_resolution")?,
            close_flags: byte("close_flags")?,
        })
    }

    /// The ledger's hash: SHA-512Half(`"LWR\0"` ‖ the header's bytes).
    ///
    /// ```
    /// use xrpl_core::crypto::sha512_half;
    /// use xrpl_core::ledger::LedgerHeader;
    ///
    /// # let header = LedgerHeader::from_json(&serde_json::json!({
    /// #     "ledger_index": 107852951, "total_coins": "99985585808150845",
    /// #     "parent_hash": "711923FB0F74D50DB0413DBD0B53CB555C8013F899A4B0D3F0293E005969C17C",
    /// #     "transaction_hash": "6AEA36387F6EC51B3885D9CA6BD34017A7DC69B2EA1FFC3CD486ABE8D27D019D",
    /// #     "account_hash": "8A981B51E1282D88C0D0E5EADDA02B4A3683F655F6C5464A5178F8104631BA39",
    /// #     "parent_close_time": 846088132, "close_time": 846088140,
    /// #     "close_time_resolution": 10, "close_flags": 0
    /// # }))?;
    /// // `header`: mainnet ledger 107852951's (see `LedgerHeader`).
    /// assert_eq!(header.hash().to_string(),
    ///     "76768FFFD98D55385887C1018EB1074A9F8745512E84AB09250EE76B54BEDC93");
    /// let mut data = b"LWR\0".to_vec();
    /// data.extend_from_slice(&header.to_bytes());
    /// assert_eq!(header.hash().0, sha512_half(&data));
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    #[must_use]
    pub fn hash(&self) -> Hash256 {
        prefixed_hash(b"LWR\0", &[&self.to_bytes()])
    }
}

/// A ledger whose transactions were checked against its hash: see
/// [`verify_ledger_response`].
///
/// ```
/// use xrpl_core::ledger::verify_ledger_response;
///
/// # let fixture: serde_json::Value = serde_json::from_str(include_str!("../tests/fixtures/mainnet_ledger_107852951.json"))?;
/// # let answer = &fixture["binary"];
/// // `answer`: rippled's `ledger` result for mainnet ledger 107852951, asked
/// // with `binary`, `transactions` and `expand`.
/// let ledger = verify_ledger_response(answer)?;
/// assert_eq!(ledger.hash.to_string(), "76768FFFD98D55385887C1018EB1074A9F8745512E84AB09250EE76B54BEDC93");
/// assert_eq!(ledger.header.ledger_index, 107_852_951);
/// assert!(ledger.validated);
/// assert_eq!(ledger.transactions.len(), 34);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct VerifiedLedger {
    /// The ledger's hash, recomputed from its header.
    pub hash: Hash256,
    /// The header.
    pub header: LedgerHeader,
    /// Whether the server said the ledger is validated.
    pub validated: bool,
    /// Its transactions, in the order the server listed them.
    pub transactions: Vec<LedgerTransaction>,
}

/// One transaction of a [`VerifiedLedger`].
///
/// ```
/// use xrpl_core::hashes::transaction_id;
/// use xrpl_core::ledger::verify_ledger_response;
///
/// # let fixture: serde_json::Value = serde_json::from_str(include_str!("../tests/fixtures/mainnet_ledger_107852951.json"))?;
/// # let answer = &fixture["binary"];
/// // `answer`: rippled's `ledger` result for mainnet ledger 107852951, asked
/// // with `binary`, `transactions` and `expand`.
/// let tx = &verify_ledger_response(answer)?.transactions[0];
/// assert_eq!(tx.id.to_string(), "07C8AB7158FA9A7E6DA120FD6591D2C9396215AAC28E4C484E95CF94BEBC3E9C");
/// assert_eq!(tx.id, transaction_id(&tx.tx_blob));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct LedgerTransaction {
    /// The transaction's ID (its hash). Recomputed from its bytes, unless
    /// [`signatures_omitted`](Self::signatures_omitted): then it is the
    /// `hash` the server wrote beside it, which the rebuilt transaction tree
    /// proves (each leaf hash covers its key).
    pub id: Hash256,
    /// The transaction as the ledger stores it: the signed transaction, or,
    /// when [`signatures_omitted`](Self::signatures_omitted), the transaction
    /// without its top-level non-signing fields.
    pub tx_blob: Vec<u8>,
    /// Its metadata (what it did).
    pub meta: Vec<u8>,
    /// Whether the ledger stores this transaction without its signatures, as
    /// a ledger whose parent has the [`WITNESS_SEPARATION`] amendment does
    /// (`xrpld` `xrplf/quantum` @`683bd971f0`, `Ledger.cpp:582-593`):
    /// `tx_blob` is [`witness_separated_blob`] of the full transaction and does
    /// not hash to [`id`](Self::id). Never `true` on a network without that
    /// amendment.
    pub signatures_omitted: bool,
}

impl LedgerTransaction {
    /// The transaction as `rippled`'s JSON.
    ///
    /// ```
    /// use xrpl_core::ledger::verify_ledger_response;
    ///
    /// # let fixture: serde_json::Value = serde_json::from_str(include_str!("../tests/fixtures/mainnet_ledger_107852951.json"))?;
    /// # let answer = &fixture["binary"];
    /// // `answer`: rippled's `ledger` result for mainnet ledger 107852951, asked
    /// // with `binary`, `transactions` and `expand`.
    /// let tx = &verify_ledger_response(answer)?.transactions[0];
    /// let json = tx.tx_json()?;
    /// assert_eq!(json["TransactionType"], "OfferCreate");
    /// assert_eq!(json["Fee"], "12");
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// A codec error if it does not decode.
    pub fn tx_json(&self) -> Result<serde_json::Value, CoreError> {
        crate::codec::decode_transaction_binary(&self.tx_blob)
    }

    /// The metadata as JSON, decoded from its bytes, as `rippled` writes it
    /// (`TransactionResult` by name). It reads as a
    /// [`TransactionMetadata`](crate::transaction::TransactionMetadata).
    ///
    /// ```
    /// use xrpl_core::ledger::verify_ledger_response;
    ///
    /// # let fixture: serde_json::Value = serde_json::from_str(include_str!("../tests/fixtures/mainnet_ledger_107852951.json"))?;
    /// # let answer = &fixture["binary"];
    /// // `answer`: rippled's `ledger` result for mainnet ledger 107852951, asked
    /// // with `binary`, `transactions` and `expand`.
    /// let tx = &verify_ledger_response(answer)?.transactions[0];
    /// let meta = tx.meta_json()?;
    /// assert_eq!(meta["TransactionIndex"], 16);
    /// assert_eq!(meta["TransactionResult"], "tesSUCCESS");
    /// assert_eq!(meta["AffectedNodes"].as_array().map(Vec::len), Some(5));
    /// let typed: xrpl_core::transaction::TransactionMetadata = serde_json::from_value(meta)?;
    /// assert!(typed.is_success());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// A codec error if it does not decode.
    pub fn meta_json(&self) -> Result<serde_json::Value, CoreError> {
        crate::codec::decode_transaction_binary(&self.meta)
    }
}

/// Check the answer of `rippled`'s `ledger` method, asked with `binary`,
/// `transactions` and `expand` all `true`: the header (`ledger_data`)
/// hashes to the `ledger_hash` the server named, each transaction
/// (`tx_blob`) to the `hash` beside it, and the transactions with their
/// metadata rebuild the header's `transaction_hash`. Then the transactions
/// are exactly the ledger's. Compare [`VerifiedLedger::hash`] with a hash
/// from a source you trust to know the ledger is the network's.
///
/// Both API versions are read: version 2 names each transaction's binary
/// metadata `meta_blob`, version 1 `meta` (as a hex string, where its JSON
/// form is an object), and `rippled` 3.4.1 writes `hash` beside each
/// `tx_blob` only in version 2 (`LedgerToJson.cpp:147-156` at
/// `683bd971f0`, which writes it in both).
///
/// A ledger whose parent has the [`WITNESS_SEPARATION`] amendment stores
/// each transaction without its signatures (see the
/// [module documentation](self)), so its `tx_blob` does not hash to the
/// `hash` beside it. Such a transaction is accepted when its blob is in that
/// stored form (it has no top-level non-signing field: stripping it again
/// changes nothing); its leaf is then keyed by the `hash` the server named,
/// and the rebuilt `transaction_hash` proves that ID. It is marked
/// [`LedgerTransaction::signatures_omitted`]. A blob that is neither the
/// transaction the `hash` names nor a stored form of one is refused, as
/// before. On a network without the amendment nothing changes.
///
/// ```
/// use xrpl_core::ledger::verify_ledger_response;
///
/// # let fixture: serde_json::Value = serde_json::from_str(include_str!("../tests/fixtures/mainnet_ledger_107852951.json"))?;
/// # let answer = &fixture["binary"];
/// // `answer`: rippled's `ledger` result for mainnet ledger 107852951, asked
/// // with `binary`, `transactions` and `expand`.
/// let ledger = verify_ledger_response(answer)?;
/// assert_eq!(ledger.hash.to_string(), "76768FFFD98D55385887C1018EB1074A9F8745512E84AB09250EE76B54BEDC93");
/// // One transaction left out: the rest do not rebuild the header's transaction_hash.
/// let mut changed = answer.clone();
/// changed["ledger"]["transactions"].as_array_mut().unwrap().pop();
/// assert!(verify_ledger_response(&changed).is_err());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// [`CoreError::ValidationError`] when the answer is not that shape (a
/// transaction with neither `meta_blob` nor a hex `meta` says so: the
/// ledger was asked for without `binary`), the header does not hash to
/// `ledger_hash`, a transaction neither hashes to the `hash` beside it nor
/// is stored without its signatures, or the transactions do not rebuild
/// `transaction_hash` (one is missing, added or changed); a codec error
/// when a blob that does not hash to its `hash` does not decode.
pub fn verify_ledger_response(result: &serde_json::Value) -> Result<VerifiedLedger, CoreError> {
    let invalid = |m: &str| CoreError::ValidationError(format!("ledger: {m}"));
    let hex_field = |value: Option<&serde_json::Value>, name: &str| -> Result<Vec<u8>, CoreError> {
        let text = value.and_then(serde_json::Value::as_str).ok_or_else(|| {
            invalid(&format!(
                "no {name} (ask with binary, transactions and expand)"
            ))
        })?;
        hex::decode(text).map_err(|e| CoreError::InvalidHex(format!("{name}: {e}")))
    };
    let ledger = result.get("ledger").ok_or_else(|| invalid("no ledger"))?;
    let header = LedgerHeader::from_bytes(&hex_field(ledger.get("ledger_data"), "ledger_data")?)?;
    let hash = header.hash();
    let named = Hash256::from_hex(
        result
            .get("ledger_hash")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| invalid("no ledger_hash"))?,
    )?;
    if hash != named {
        return Err(invalid(&format!(
            "the header hashes to {hash}, not the ledger_hash {named} the server named"
        )));
    }
    let mut transactions = Vec::new();
    for entry in ledger
        .get("transactions")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| invalid("no transactions (ask with transactions and expand)"))?
    {
        let tx_blob = hex_field(entry.get("tx_blob"), "tx_blob")?;
        // API v2: `meta_blob`; API v1: `meta`, hex (its JSON form is an object).
        let meta = match (entry.get("meta_blob"), entry.get("meta")) {
            (Some(blob), _) => hex_field(Some(blob), "meta_blob")?,
            (None, Some(meta)) if meta.is_string() => hex_field(Some(meta), "meta")?,
            _ => {
                return Err(invalid(
                    "a transaction has no binary metadata: neither meta_blob (API version 2) \
                     nor meta as hex (API version 1); ask with binary, transactions and expand",
                ))
            }
        };
        let own = crate::hashes::transaction_id(&tx_blob);
        let named = entry
            .get("hash")
            .and_then(serde_json::Value::as_str)
            .map(Hash256::from_hex)
            .transpose()?;
        let (id, signatures_omitted) = match named {
            // The blob is the transaction the server named (the only case
            // without WitnessSeparation), or no ID was named.
            None => (own, false),
            Some(named) if named == own => (own, false),
            // WitnessSeparation: the ledger stores the transaction without
            // its signatures, and the tree commits to the full one's ID.
            Some(named) if witness_separated_blob(&tx_blob)? == tx_blob => (named, true),
            Some(named) => {
                return Err(invalid(&format!(
                    "a transaction hashes to {own}, not the hash {named} written beside it, \
                     and it is not stored without its signatures either"
                )))
            }
        };
        transactions.push(LedgerTransaction {
            id,
            tx_blob,
            meta,
            signatures_omitted,
        });
    }
    let root = transaction_tree_hash_with_ids(
        transactions
            .iter()
            .map(|t| (t.id, t.tx_blob.as_slice(), t.meta.as_slice())),
    )?;
    if root != header.transaction_hash {
        let unnamed = ledger
            .get("transactions")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|txs| txs.iter().any(|t| t.get("hash").is_none()));
        let hint = if unnamed {
            " (some transactions have no `hash` beside them: a ledger with WitnessSeparation \
             stores transactions without their signatures, and their IDs must be named)"
        } else {
            ""
        };
        return Err(invalid(&format!(
            "the transactions rebuild {root}, not the header's transaction_hash {}{hint}",
            header.transaction_hash
        )));
    }
    Ok(VerifiedLedger {
        hash,
        header,
        validated: result
            .get("validated")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
        transactions,
    })
}

/// The first `N` bytes of `bytes` and the rest; `bytes` is a header of the
/// right length, so it always has them.
fn take<const N: usize>(bytes: &[u8]) -> ([u8; N], &[u8]) {
    let (head, rest) = bytes.split_at(N.min(bytes.len()));
    let mut out = [0u8; N];
    out.copy_from_slice(head);
    (out, rest)
}

/// The root of a ledger's transaction tree (its header's
/// `transaction_hash`) from each transaction and its metadata, as bytes
/// (`tx_blob` and `meta` of a binary `ledger` with expanded transactions).
/// The order of the transactions does not matter.
///
/// ```
/// use xrpl_core::ledger::{transaction_tree_hash, verify_ledger_response};
/// use xrpl_core::types::Hash256;
///
/// # let fixture: serde_json::Value = serde_json::from_str(include_str!("../tests/fixtures/mainnet_ledger_107852951.json"))?;
/// # let answer = &fixture["binary"];
/// // `answer`: rippled's `ledger` result for mainnet ledger 107852951, asked
/// // with `binary`, `transactions` and `expand`.
/// let ledger = verify_ledger_response(answer)?;
/// let txs = ledger.transactions.iter().rev().map(|t| (&t.tx_blob[..], &t.meta[..]));
/// assert_eq!(transaction_tree_hash(txs)?.to_string(),
///     "6AEA36387F6EC51B3885D9CA6BD34017A7DC69B2EA1FFC3CD486ABE8D27D019D");
/// assert_eq!(transaction_tree_hash([])?, Hash256::ZERO); // no transactions
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// [`CoreError::ValidationError`] when two transactions have the same ID
/// (no ledger holds a transaction twice), and a codec error for a blob too
/// long for a length prefix.
pub fn transaction_tree_hash<'a>(
    transactions: impl IntoIterator<Item = (&'a [u8], &'a [u8])>,
) -> Result<Hash256, CoreError> {
    transaction_tree_hash_with_ids(
        transactions
            .into_iter()
            .map(|(tx, meta)| (crate::hashes::transaction_id(tx), tx, meta)),
    )
}

/// The root of a ledger's transaction tree from each transaction's ID, its
/// bytes as the ledger stores them, and its metadata: each leaf is
/// SHA-512Half(`"SND\0"` ‖ VL(tx) ‖ VL(meta) ‖ ID), keyed by the ID
/// (`SHAMapTxPlusMetaLeafNode.h:54`). The order does not matter.
///
/// [`transaction_tree_hash`] is this with each ID computed from the bytes,
/// which is right for every ledger without [`WITNESS_SEPARATION`]. A ledger
/// whose parent has that amendment stores each transaction without its
/// signatures ([`witness_separated_blob`]) under the **full** transaction's
/// ID (`xrpld` `xrplf/quantum` @`683bd971f0`, `Ledger.cpp:582-593`), so its
/// tree needs the IDs given.
///
/// ```
/// use xrpl_core::ledger::{transaction_tree_hash, transaction_tree_hash_with_ids};
/// use xrpl_core::hashes::transaction_id;
/// use xrpl_core::types::Hash256;
///
/// let (tx, meta) = (&b"a transaction"[..], &b"its metadata"[..]);
/// // Keyed by its own hash, as without WitnessSeparation: the same tree.
/// assert_eq!(
///     transaction_tree_hash_with_ids([(transaction_id(tx), tx, meta)])?,
///     transaction_tree_hash([(tx, meta)])?,
/// );
/// // Another key, another tree: the key is inside each leaf hash.
/// assert_ne!(
///     transaction_tree_hash_with_ids([(Hash256([7; 32]), tx, meta)])?,
///     transaction_tree_hash([(tx, meta)])?,
/// );
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::ValidationError`] when two transactions have the same ID,
/// and a codec error for a blob too long for a length prefix.
pub fn transaction_tree_hash_with_ids<'a>(
    transactions: impl IntoIterator<Item = (Hash256, &'a [u8], &'a [u8])>,
) -> Result<Hash256, CoreError> {
    let mut leaves = Vec::new();
    for (id, tx, meta) in transactions {
        let leaf = prefixed_hash(
            b"SND\0",
            &[
                &encode_vl(tx.len())?,
                tx,
                &encode_vl(meta.len())?,
                meta,
                &id.0,
            ],
        );
        leaves.push((id.0, leaf.0));
    }
    tree_hash(leaves)
}

/// The name of the amendment under which a ledger stores its transactions
/// without their signatures (XRPLF's `xrplf/quantum` branch of `xrpld`,
/// `features.macro:18` at `683bd971f0`; `DefaultNo`). It takes effect in a
/// ledger whose **parent's** rules enable it: a new ledger copies its
/// parent's rules (`Ledger.cpp:272`). Its ID
/// ([`amendment_id`](crate::hashes::amendment_id)) is what a ledger's
/// `Amendments` entry lists once it is enabled.
///
/// ```
/// use xrpl_core::hashes::amendment_id;
/// use xrpl_core::ledger::WITNESS_SEPARATION;
///
/// assert_eq!(amendment_id(WITNESS_SEPARATION).to_string(),
///     "83902CE3DEB63188704CA216B1B9FE5B1BE8399C472D5B529BA81EF89532BE28");
/// ```
pub const WITNESS_SEPARATION: &str = "WitnessSeparation";

/// The bytes a ledger with [`WITNESS_SEPARATION`] stores for a transaction:
/// the transaction without its **top-level** non-signing fields
/// (`STObject::addWithoutSigningFields`, `Ledger.cpp:582-593`). Those are
/// `TxnSignature`, `Signers`, `SponsorSignature`, `CounterpartySignature`,
/// `BatchSigners`, `PQKeySignature` and a `PaymentChannelClaim`'s
/// `Signature`; `SigningPubKey` stays, and so does everything inside an inner
/// object (a `SetManifest`'s `Manifest` keeps its signatures). These are
/// exactly the bytes a single signature covers, without the `"STX\0"`
/// prefix. A transaction with no such field (a pseudo-transaction, a `Batch`
/// inner transaction) is stored as it is.
///
/// ```
/// use xrpl_core::codec::{decode_transaction_binary, encode_for_signing};
/// use xrpl_core::hashes::transaction_id;
/// use xrpl_core::ledger::witness_separated_blob;
///
/// // A payment rippled 3.4.1 signed (secp256k1).
/// let blob = hex::decode(
///     "120000220000000024000000016140000000000F424068400000000000000C7321030D58EB48B4420B1F7B9DF55087E0E29FEF0E8468F9A6825B01CA2C361042D43574473045022100BC95504DC72DDBDAA0F5EAA973EC07E057FD9A3E7500AC3CF07454C68219985E02200B0992C47857A867F5664BB6F74E62F086A59A0C31848E0FB3819127E8EC0A1281148049717CC948789F32F267ADC2582484E3DFA6988314B5F762798A53D543A014CAF8B297CFF8F2F937E8",
/// )?;
/// let stored = witness_separated_blob(&blob)?;
/// let tx = decode_transaction_binary(&stored)?;
/// assert!(tx.get("TxnSignature").is_none());
/// assert!(tx.get("SigningPubKey").is_some());
/// // What the signature covers, without "STX\0".
/// assert_eq!(stored, encode_for_signing(&decode_transaction_binary(&blob)?)?[4..]);
/// // It no longer hashes to the transaction's ID; stripping again changes nothing.
/// assert_ne!(transaction_id(&stored), transaction_id(&blob));
/// assert_eq!(witness_separated_blob(&stored)?, stored);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// A codec error for bytes that do not decode as a transaction.
pub fn witness_separated_blob(tx_blob: &[u8]) -> Result<Vec<u8>, CoreError> {
    let tx = crate::codec::decode_transaction_binary(tx_blob)?;
    let signing = crate::codec::encode_for_signing(&tx)?;
    // encode_for_signing writes "STX\0" and then the fields.
    Ok(signing.get(4..).unwrap_or_default().to_vec())
}

/// Whether a transaction's JSON says its signatures were omitted, by
/// `xrpld`'s rule (`signaturesOmitted`, `STTx.cpp:1047-1051` at
/// `683bd971f0`): it has neither `TxnSignature` nor `Signers`, and it is
/// neither a pseudo-transaction (`EnableAmendment`, `SetFee`, `UNLModify`)
/// nor a `Batch` inner transaction (`tfInnerBatchTxn`). Every other
/// transaction in a ledger is signed one of those two ways, so this is
/// `true` only for one read from a ledger with [`WITNESS_SEPARATION`], where
/// `xrpld` also writes `"signatures_omitted": true` beside it
/// (`LedgerToJson.cpp:205-206`, `Tx.cpp:245-246`, `AccountTx.cpp:395-396`).
/// Such a transaction's signatures cannot be checked; fetch the full one
/// (`xrpld` keeps it while it is cached, `TransactionMaster.cpp:31-51`).
///
/// ```
/// use serde_json::json;
/// use xrpl_core::ledger::signatures_omitted;
///
/// let stored = json!({"TransactionType": "Payment", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "SigningPubKey": "030D58EB48B4420B1F7B9DF55087E0E29FEF0E8468F9A6825B01CA2C361042D435"});
/// assert!(signatures_omitted(&stored));
/// let mut signed = stored.clone();
/// signed["TxnSignature"] = json!("3045022100BC");
/// assert!(!signatures_omitted(&signed));
/// // A pseudo-transaction and a Batch inner transaction are never signed.
/// assert!(!signatures_omitted(&json!({"TransactionType": "SetFee"})));
/// assert!(!signatures_omitted(&json!({"TransactionType": "Payment", "Flags": 0x4000_0000})));
/// ```
#[must_use]
pub fn signatures_omitted(tx: &serde_json::Value) -> bool {
    const PSEUDO: [&str; 3] = ["EnableAmendment", "SetFee", "UNLModify"];
    const TF_INNER_BATCH_TXN: u64 = 0x4000_0000;
    let kind = tx
        .get("TransactionType")
        .and_then(serde_json::Value::as_str);
    let flags = tx
        .get("Flags")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    tx.get("TxnSignature").is_none()
        && tx.get("Signers").is_none()
        && !kind.is_some_and(|k| PSEUDO.contains(&k))
        && flags & TF_INNER_BATCH_TXN == 0
}

/// The root of a ledger's state tree (its header's `account_hash`) from
/// each ledger entry's ID and bytes. A whole ledger's state is large (tens
/// of millions of entries on mainnet); this is for a state you hold.
///
/// ```
/// use xrpl_core::ledger::state_tree_hash;
/// use xrpl_core::types::Hash256;
///
/// assert_eq!(state_tree_hash([])?, Hash256::ZERO); // an empty state
/// let a = (Hash256([0x10; 32]), &b"entry a"[..]);
/// let b = (Hash256([0x1F; 32]), &b"entry b"[..]);
/// assert_eq!(state_tree_hash([a, b])?, state_tree_hash([b, a])?); // any order
/// assert!(state_tree_hash([a, a]).is_err()); // an ID twice
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::ValidationError`] when two entries have the same ID.
pub fn state_tree_hash<'a>(
    entries: impl IntoIterator<Item = (Hash256, &'a [u8])>,
) -> Result<Hash256, CoreError> {
    let leaves = entries
        .into_iter()
        .map(|(id, data)| (id.0, prefixed_hash(b"MLN\0", &[data, &id.0]).0))
        .collect();
    tree_hash(leaves)
}

/// The root over `(key, leaf hash)` pairs.
fn tree_hash(mut leaves: Vec<([u8; 32], [u8; 32])>) -> Result<Hash256, CoreError> {
    if leaves.is_empty() {
        return Ok(Hash256::ZERO);
    }
    leaves.sort_unstable_by_key(|leaf| leaf.0);
    if leaves.windows(2).any(|w| matches!(w, [a, b] if a.0 == b.0)) {
        return Err(CoreError::ValidationError(
            "two items of the tree have the same ID".into(),
        ));
    }
    Ok(Hash256(inner_hash(&leaves, 0)))
}

/// An inner node over `leaves` (sorted, distinct keys that share their first
/// `depth` nibbles): each of its 16 branches holds the leaves whose next
/// nibble is the branch's number.
fn inner_hash(leaves: &[([u8; 32], [u8; 32])], depth: usize) -> [u8; 32] {
    let mut children = [[0u8; 32]; 16];
    let mut rest = leaves;
    while let Some(first) = rest.first() {
        let branch = nibble(&first.0, depth);
        let count = rest
            .iter()
            .take_while(|leaf| nibble(&leaf.0, depth) == branch)
            .count();
        let (group, tail) = rest.split_at(count);
        if let Some(child) = children.get_mut(usize::from(branch)) {
            *child = match group {
                [only] => only.1,
                _ => inner_hash(group, depth + 1),
            };
        }
        rest = tail;
    }
    let flat: Vec<u8> = children.iter().flatten().copied().collect();
    prefixed_hash(b"MIN\0", &[&flat]).0
}

/// Nibble `depth` of `key`: the high half of byte `depth / 2` when `depth`
/// is even, the low half when odd (`rippled`'s `SHAMapNodeID::selectBranch`).
fn nibble(key: &[u8; 32], depth: usize) -> u8 {
    let byte = key.get(depth / 2).copied().unwrap_or_default();
    if depth.is_multiple_of(2) {
        byte >> 4
    } else {
        byte & 0x0F
    }
}

/// SHA-512Half of `prefix` and `parts`, concatenated.
fn prefixed_hash(prefix: &[u8; 4], parts: &[&[u8]]) -> Hash256 {
    let mut data = Vec::with_capacity(4 + parts.iter().map(|p| p.len()).sum::<usize>());
    data.extend_from_slice(prefix);
    for part in parts {
        data.extend_from_slice(part);
    }
    Hash256(sha512_half(&data))
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn header_bytes_round_trip() {
        let header = LedgerHeader {
            ledger_index: 7,
            total_coins: 99_985_585_808_150_845,
            parent_hash: Hash256([0xAA; 32]),
            transaction_hash: Hash256([0xBB; 32]),
            account_hash: Hash256([0xCC; 32]),
            parent_close_time: 1,
            close_time: 2,
            close_time_resolution: 10,
            close_flags: 1,
        };
        let bytes = header.to_bytes();
        assert_eq!(LedgerHeader::from_bytes(&bytes).unwrap(), header);
        assert!(LedgerHeader::from_bytes(&bytes[..117]).is_err());
    }

    #[test]
    fn trees() {
        assert_eq!(state_tree_hash([]).unwrap(), Hash256::ZERO);
        // One item: the root is still an inner node over it.
        let one = state_tree_hash([(Hash256([0x11; 32]), &b"x"[..])]).unwrap();
        assert_ne!(one, Hash256::ZERO);
        // Order does not matter; a repeated ID is refused.
        let (a, b) = (
            (Hash256([0x10; 32]), &b"a"[..]),
            (Hash256([0x1F; 32]), &b"b"[..]),
        );
        assert_eq!(
            state_tree_hash([a, b]).unwrap(),
            state_tree_hash([b, a]).unwrap()
        );
        assert!(state_tree_hash([a, a]).is_err());
    }
}
