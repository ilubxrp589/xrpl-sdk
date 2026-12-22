//! One interface over the HTTP and WebSocket clients. A transport implements
//! [`Client::raw_request`]; every rippled method here is written once.

use crate::error::ClientError;
use crate::requests::*;
use crate::types::*;
use serde_json::{json, Value};
use std::future::Future;
use xrpl_core::types::LedgerObject;

/// The most pages [`Client::request_all`] follows before it gives up.
///
/// ```
/// # use serde_json::{json, Value};
/// # use xrpl_client::{Transport, TransportFuture};
/// # struct Endless;
/// # impl Transport for Endless {
/// #     fn send_raw<'a>(&'a self, _: &'a str, _: Value) -> TransportFuture<'a> {
/// #         Box::pin(async { Ok(json!({"lines": [], "marker": "more"})) })
/// #     }
/// # }
/// # async fn run() -> Result<(), xrpl_client::ClientError> {
/// use xrpl_client::client::MAX_PAGES;
/// use xrpl_client::requests::AccountLinesRequest;
/// use xrpl_client::{Client, ClientError};
///
/// // `Endless` answers every page with a marker for one more.
/// let all = Endless.request_all(AccountLinesRequest::new("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe")).await;
/// assert!(matches!(all, Err(ClientError::PaginationLimitReached(MAX_PAGES))));
/// # Ok(())
/// # }
/// # futures::executor::block_on(run()).unwrap();
/// ```
pub const MAX_PAGES: usize = 50;

/// The `rippled` API version every request asks for, unless its parameters
/// name one (`"api_version"`). The response types follow version 2: a
/// transaction in `tx_json` with its `hash` and `meta` beside it (`tx`,
/// `account_tx`, `ledger`, streams), a Payment's `DeliverMax`, numeric
/// ledger indexes. Clio answers version 2 too.
///
/// ```
/// # use serde_json::{json, Value};
/// # use xrpl_client::{Transport, TransportFuture};
/// # struct Echo;
/// # impl Transport for Echo {
/// #     fn send_raw<'a>(&'a self, _: &'a str, params: Value) -> TransportFuture<'a> {
/// #         Box::pin(async move { Ok(params) })
/// #     }
/// # }
/// # async fn run() -> Result<(), xrpl_client::ClientError> {
/// use xrpl_client::{Client, API_VERSION};
///
/// // `Echo` answers with the parameters it was sent.
/// let sent = Echo.raw_request("server_info", json!({})).await?;
/// assert_eq!(sent["api_version"], API_VERSION);
/// // A request that names a version keeps it.
/// let sent = Echo.raw_request("server_info", json!({"api_version": 1})).await?;
/// assert_eq!(sent["api_version"], 1);
/// # Ok(())
/// # }
/// # futures::executor::block_on(run()).unwrap();
/// ```
pub const API_VERSION: u32 = 2;

/// `params` with [`API_VERSION`] added, unless it names a version (or is not
/// an object).
pub(crate) fn with_api_version(mut params: Value) -> Value {
    if let Some(obj) = params.as_object_mut() {
        obj.entry("api_version")
            .or_insert_with(|| Value::Number(API_VERSION.into()));
    }
    params
}

/// The fee cap a client starts with: 2 XRP (xrpl.js's default `maxFeeXRP`).
/// A normal fee is 10-20 drops; fees near the cap mean the network is
/// heavily loaded, or the server is lying.
///
/// ```
/// # #[cfg(feature = "http")] {
/// use xrpl_client::client::DEFAULT_MAX_FEE_DROPS;
/// use xrpl_client::{Transport, XrplHttpClient};
///
/// let client = XrplHttpClient::new("https://s.altnet.rippletest.net:51234")?;
/// assert_eq!(client.max_fee_drops(), DEFAULT_MAX_FEE_DROPS);
/// assert_eq!(DEFAULT_MAX_FEE_DROPS, 2_000_000); // 2 XRP
/// assert_eq!(client.with_max_fee_drops(10_000).max_fee_drops(), 10_000);
/// # }
/// # Ok::<(), xrpl_client::ClientError>(())
/// ```
pub const DEFAULT_MAX_FEE_DROPS: u64 = 2_000_000;

/// How many ledgers past the current one [`Client::autofill`] gives a
/// transaction (`LastLedgerSequence`): about a minute and a half.
///
/// ```
/// # async fn run() -> Result<(), xrpl_client::ClientError> {
/// # use serde_json::{json, Value};
/// # use xrpl_client::{Transport, TransportFuture};
/// # struct Node;
/// # impl Transport for Node {
/// #     fn send_raw<'a>(&'a self, method: &'a str, _: Value) -> TransportFuture<'a> {
/// #         let answer = match method {
/// #             "account_info" => json!({"account_data": {"Account": "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD",
/// #                 "Balance": "100000000", "Flags": 0, "OwnerCount": 0, "Sequence": 5}}),
/// #             "fee" => json!({"drops": {"base_fee": "10", "median_fee": "5000",
/// #                 "minimum_fee": "10", "open_ledger_fee": "12"}}),
/// #             "ledger_current" => json!({"ledger_current_index": 7}),
/// #             _ => json!({"info": {"network_id": 1}}),
/// #         };
/// #         Box::pin(async move { Ok(answer) })
/// #     }
/// # }
/// # let client = Node;
/// use xrpl_client::client::LAST_LEDGER_OFFSET;
/// use xrpl_client::Client;
///
/// // `client` answers as a server whose open ledger is 7.
/// let mut tx = json!({"TransactionType": "AccountSet", "Account": "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD"});
/// client.autofill(&mut tx).await?;
/// assert_eq!(tx["LastLedgerSequence"], 7 + LAST_LEDGER_OFFSET);
/// # Ok(())
/// # }
/// # futures::executor::block_on(run()).unwrap();
/// ```
pub const LAST_LEDGER_OFFSET: u32 = 20;

/// An X-address says whether it is for a test network (XLS-5d): one for
/// the other kind of network than the server's (mainnet is 0; Testnet 1 and
/// Devnet 2 are test networks) is refused, so a Testnet address cannot
/// receive a mainnet payment by mistake.
fn check_x_address_networks(tx: &Value, network_id: u32) -> Result<(), ClientError> {
    let mainnet = match network_id {
        0 => true,
        1 | 2 => false,
        _ => return Ok(()),
    };
    for (name, value) in tx.as_object().into_iter().flatten() {
        let Some(text) = value.as_str().filter(|s| s.starts_with(['X', 'T'])) else {
            continue;
        };
        let Ok(decoded) = xrpl_core::address::decode_x_address(text) else {
            continue;
        };
        let test = decoded.test_network;
        if test == mainnet {
            return Err(ClientError::Core(xrpl_core::CoreError::ValidationError(
                format!(
                    "{name} is an X-address for {}, but the server is on {}",
                    if test { "a test network" } else { "mainnet" },
                    if mainnet { "mainnet" } else { "a test network" }
                ),
            )));
        }
    }
    Ok(())
}

/// [`Client::autofill_batch`] with the prices already known.
async fn fill_batch<C: Client + ?Sized>(
    client: &C,
    out: &mut Value,
    outer: &str,
    prices: Option<Prices>,
    outer_signers: u32,
) -> Result<(), ClientError> {
    // Fill a copy, and change `out` only once everything is known: an error
    // (a missing gas price, an account lookup) leaves the batch as it was.
    let mut work = out.clone();
    let tx = &mut work;
    let bad = |m: &str| ClientError::InvalidRequest(format!("Batch: {m}"));
    let outer_seq = tx
        .get("Sequence")
        .and_then(Value::as_u64)
        .and_then(|s| u32::try_from(s).ok())
        .ok_or_else(|| bad("no Sequence that fits 32 bits"))?;
    // `xrpld` preflights every inner transaction as a transaction of its own
    // (`Batch.cpp:454-463` at `xrplf/quantum` @`ab285170bf`), so `preflight0`'s
    // network rule applies to each (`Transactor.cpp:77-99`): on a network
    // whose ID is above 1024 an inner transaction without that `NetworkID` is
    // `telREQUIRES_NETWORK_ID` and one with another is `telWRONG_NETWORK`, on
    // one of 1024 or less any `NetworkID` is
    // `telNETWORK_ID_MAKES_TX_NON_CANONICAL`, and the batch is refused
    // (`temINVALID_INNER_BATCH`). The outer transaction is filled already, so
    // an inner one without a `NetworkID` gets the outer one's when that is
    // above 1024, and none otherwise.
    let network_id = tx
        .get("NetworkID")
        .filter(|v| {
            v.as_u64()
                .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
                .is_some_and(|id| id > 1024)
        })
        .cloned();
    let raw = tx
        .get_mut("RawTransactions")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| bad("no RawTransactions"))?;
    let mut next: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    // A Batch sent with a Ticket (Sequence 0) does not use the account's
    // sequence: its inner transactions start at the account's next one, as
    // any other account's do.
    if outer_seq != 0 {
        next.insert(outer.to_string(), outer_seq.saturating_add(1));
    }
    for wrapped in raw.iter_mut() {
        let inner = wrapped
            .get_mut("RawTransaction")
            .ok_or_else(|| bad("expected {\"RawTransaction\": …}"))?;
        *inner = xrpl_core::transaction::batch::inner_transaction(inner)?;
        if let (Some(id), Some(obj)) = (&network_id, inner.as_object_mut()) {
            if obj.get("NetworkID").is_none_or(Value::is_null) {
                obj.insert("NetworkID".into(), id.clone());
            }
        }
        let account = inner
            .get("Account")
            .and_then(Value::as_str)
            .ok_or_else(|| bad("an inner transaction has no Account"))?
            .to_string();
        if inner.get("Sequence").is_some() || inner.get("TicketSequence").is_some() {
            continue;
        }
        let seq = match next.get(&account) {
            Some(s) => *s,
            None => {
                client
                    .account_info(&account, LedgerIndex::Current)
                    .await?
                    .account_data
                    .sequence
            }
        };
        next.insert(account, seq.saturating_add(1));
        if let Some(obj) = inner.as_object_mut() {
            obj.insert("Sequence".into(), json!(seq));
        }
    }
    if let Some(prices) = prices {
        let mut cost = xrpl_core::transaction::cost::transaction_cost(
            tx,
            usize::try_from(outer_signers).unwrap_or(usize::MAX),
        )?;
        if tx.get("BatchSigners").is_none() {
            let accounts = xrpl_core::transaction::batch::required_batch_signers(tx)?.len();
            cost.base_fees = cost
                .base_fees
                .saturating_add(u64::try_from(accounts).unwrap_or(u64::MAX));
        }
        let total = capped_fee(prices.of(cost)?, client.max_fee_drops())?;
        if let Some(obj) = tx.as_object_mut() {
            obj.insert("Fee".into(), json!(total.to_string()));
        }
    }
    *out = work;
    Ok(())
}

/// What autofill charges now, in drops: one base fee at the open-ledger fee,
/// one owner reserve and any drops on top scaled the same way, the gas
/// price, and the extra base fees a `LoanSet`'s counterparty will add.
#[derive(Debug, Clone, Copy)]
struct Prices {
    base_fee: u64,
    /// The unescalated base fee (`base_fee` of the `fee` answer), when read:
    /// drops on top (bytecode, gas) and AlphaNet's publication fee (one drop
    /// per byte) are scaled by `base_fee / base`, the load.
    base: Option<u64>,
    owner_reserve: u64,
    gas_price: Option<u64>,
    extra_base_fees: u64,
}

impl Prices {
    /// From the `fee` answer, the validated ledger's fees (when `cost` needs
    /// them) and the counterparty's signatures.
    fn new(
        fee: &FeeResult,
        cost: &xrpl_core::transaction::cost::TransactionCost,
        ledger: LedgerFees,
        extra_base_fees: u64,
    ) -> Result<Self, ClientError> {
        let open = parse_drops("open_ledger_fee", &fee.drops.open_ledger_fee)?;
        let base = if ledger.reserve.is_some() || cost.extra_drops > 0 || cost.gas > 0 {
            Some(parse_drops("base_fee", &fee.drops.base_fee)?)
        } else {
            // Needed only to scale AlphaNet's publication fee.
            parse_drops("base_fee", &fee.drops.base_fee).ok()
        };
        Self::from_parts(open, base, ledger, extra_base_fees)
    }

    /// The open ledger's fee for a reference transaction prices one base
    /// fee; an owner reserve is scaled by the same ratio to the unescalated
    /// `base` fee, rounded up.
    fn from_parts(
        open: u64,
        base: Option<u64>,
        ledger: LedgerFees,
        extra_base_fees: u64,
    ) -> Result<Self, ClientError> {
        let reserve = ledger.reserve;
        let owner_reserve = match (reserve, base) {
            (Some(_), Some(0)) => {
                return Err(ClientError::UnexpectedResponse(
                    "base_fee is 0, so the open-ledger fee cannot be scaled".into(),
                ))
            }
            (Some(reserve), Some(base)) => {
                let scaled = (u128::from(reserve) * u128::from(open)).div_ceil(u128::from(base));
                u64::try_from(scaled).unwrap_or(u64::MAX)
            }
            _ => 0,
        };
        Ok(Self {
            base_fee: open,
            base,
            owner_reserve,
            gas_price: ledger.gas_price,
            extra_base_fees,
        })
    }

    /// The fee for a transaction of this cost: drops on top (bytecode, and
    /// gas at the ledger's gas price) are scaled as one base fee is.
    fn of(&self, cost: xrpl_core::transaction::cost::TransactionCost) -> Result<u64, ClientError> {
        let fixed = cost
            .base_fees
            .saturating_add(self.extra_base_fees)
            .saturating_mul(self.base_fee)
            .saturating_add(cost.owner_reserves.saturating_mul(self.owner_reserve));
        let mut drops = cost.extra_drops;
        if cost.gas > 0 {
            let price = self.gas_price.ok_or_else(|| {
                ClientError::UnexpectedResponse(
                    "server_state reports no gas price (SmartEscrow is not enabled), so this \
                     transaction's Gas cannot be priced: set its Fee yourself"
                        .into(),
                )
            })?;
            drops = drops.saturating_add(cost.gas_drops(price));
        }
        if drops == 0 {
            return Ok(fixed);
        }
        let base = self.base.filter(|b| *b > 0).ok_or_else(|| {
            ClientError::UnexpectedResponse(
                "base_fee is 0, so the open-ledger fee cannot be scaled".into(),
            )
        })?;
        let scaled = (u128::from(drops) * u128::from(self.base_fee)).div_ceil(u128::from(base));
        Ok(fixed.saturating_add(u64::try_from(scaled).unwrap_or(u64::MAX)))
    }

    /// What a key-publishing transaction pays beyond its base cost, by the
    /// rule of `profile` (the definitions active when autofill was called):
    ///
    /// - `xrplf/quantum` @`683bd971f0` (`PQKeySet.cpp:46-61`) and `xrplf/uov`
    ///   @`666fc1d9d2` (`PublicKeySet.cpp:48-60`): base fee × the bytes of the
    ///   key form / 10, here at the open-ledger fee and rounded up, so it is
    ///   never short (`xrpld` rounds down at the unescalated base fee);
    /// - AlphaNet (`PQKeySet.cpp:51-60` at `8b755aec22`): one drop per byte
    ///   of the key form, scaled by the load (open-ledger fee / base fee) and
    ///   rounded up, as `xrpld` scales the whole fee.
    ///
    /// Zero for any other transaction, and for a deleting one.
    fn pq_key_set_publication(
        &self,
        tx: &Value,
        profile: Option<xrpl_core::codec::definitions::Profile>,
    ) -> Result<u64, ClientError> {
        use xrpl_core::codec::definitions::Profile;
        let Some(profile) = profile else {
            return Ok(0);
        };
        let names = profile.key_publishing();
        if tx.get("TransactionType").and_then(Value::as_str) != Some(names.transaction) {
            return Ok(0);
        }
        let Some(key) = tx.get(names.key_field).and_then(Value::as_str) else {
            return Ok(0); // deleting: the normal fee
        };
        let bytes = hex::decode(key)
            .map_err(|e| {
                ClientError::InvalidRequest(format!("{} is not hex: {e}", names.key_field))
            })?
            .len();
        let bytes = u128::try_from(bytes).unwrap_or(u128::MAX);
        let open = u128::from(self.base_fee);
        let extra = match profile {
            Profile::AlphaNet => {
                let reference =
                    u128::from(self.base.filter(|b| *b > 0).unwrap_or(self.base_fee).max(1));
                bytes.saturating_mul(open).div_ceil(reference)
            }
            _ => open.saturating_mul(bytes).div_ceil(10),
        };
        Ok(u64::try_from(extra).unwrap_or(u64::MAX))
    }
}

/// The validated ledger's fees autofill may need: the owner reserve and
/// the gas price, in drops and millionths of a drop.
#[derive(Debug, Clone, Copy, Default)]
struct LedgerFees {
    reserve: Option<u64>,
    gas_price: Option<u64>,
}

/// `value` (a field of the `fee` answer) as a whole number of drops.
fn parse_drops(name: &str, value: &str) -> Result<u64, ClientError> {
    value.parse::<u64>().map_err(|_| {
        ClientError::UnexpectedResponse(format!("{name} {value:?} is not a whole number of drops"))
    })
}

/// The fees of the server's validated ledger (`server_state`'s
/// `validated_ledger`) that `cost` needs: its owner reserve (`reserve_inc`,
/// drops) and its gas price (`gas_price`, reported once `SmartEscrow` is
/// enabled). Asks nothing when `cost` needs neither.
async fn ledger_fees<C: Client + ?Sized>(
    client: &C,
    cost: &xrpl_core::transaction::cost::TransactionCost,
) -> Result<LedgerFees, ClientError> {
    if cost.owner_reserves == 0 && cost.gas == 0 {
        return Ok(LedgerFees::default());
    }
    let ledger = client
        .request(&ServerStateRequest {})
        .await?
        .state
        .validated_ledger;
    let reserve = if cost.owner_reserves > 0 {
        Some(ledger.as_ref().and_then(|l| l.reserve_inc).ok_or_else(|| {
            ClientError::UnexpectedResponse(
                "server_state has no validated ledger, so the owner reserve this \
                 transaction costs is unknown: set its Fee yourself"
                    .into(),
            )
        })?)
    } else {
        None
    };
    Ok(LedgerFees {
        reserve,
        gas_price: ledger.and_then(|l| l.gas_price).map(u64::from),
    })
}

/// How many signatures a `LoanSet`'s counterparty will add: the size of its
/// signer list, or one. The counterparty is `Counterparty`, or else the owner
/// of the `LoanBrokerID` broker (as xrpl.js reads it).
async fn loan_counterparty_signers<C: Client + ?Sized>(
    client: &C,
    tx: &Value,
) -> Result<u64, ClientError> {
    let invalid = |m: &str| {
        ClientError::Core(xrpl_core::CoreError::ValidationError(format!(
            "LoanSet: {m}"
        )))
    };
    let counterparty = match tx.get("Counterparty").and_then(Value::as_str) {
        Some(account) => account.to_string(),
        None => {
            let broker = tx
                .get("LoanBrokerID")
                .and_then(Value::as_str)
                .ok_or_else(|| invalid("it needs a Counterparty or a LoanBrokerID"))?;
            let entry = client
                .raw_request(
                    "ledger_entry",
                    json!({"index": broker, "ledger_index": "validated"}),
                )
                .await?;
            entry
                .get("node")
                .and_then(|n| n.get("Owner"))
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    ClientError::UnexpectedResponse("the loan broker entry has no Owner".into())
                })?
                .to_string()
        }
    };
    let info = client
        .raw_request(
            "account_info",
            json!({"account": counterparty, "ledger_index": "validated", "signer_lists": true}),
        )
        .await?;
    // API version 2 puts signer_lists beside account_data; version 1 inside it.
    let entries = info
        .get("signer_lists")
        .or_else(|| info.get("account_data").and_then(|a| a.get("signer_lists")))
        .and_then(|lists| lists.get(0))
        .and_then(|list| list.get("SignerEntries"))
        .and_then(Value::as_array)
        .map_or(1, Vec::len);
    Ok(u64::try_from(entries).unwrap_or(u64::MAX))
}

fn capped_fee(fee: u64, max: u64) -> Result<u64, ClientError> {
    if fee > max {
        return Err(ClientError::FeeTooHigh {
            fee_drops: fee,
            max_fee_drops: max,
        });
    }
    Ok(fee)
}

/// The part of [`Client::autofill`] for a `SetManifest`, whose envelope has
/// one canonical form (`SetManifest::preflight`, `SetManifest.cpp:191-238`
/// at XRPLF's `xrplf/quantum` `683bd971f0`): the canonical `Fee` at the
/// voted base fee (`fee`'s `base_fee`, never the open-ledger fee:
/// `canonicalSetManifestFee`, `SetManifest.cpp:159-189`), the master
/// account's `Sequence` in the open ledger (0 when it has none; always 0 on
/// AlphaNet, `SetManifest.cpp:64-81` at `8b755aec22`), `NetworkID` above
/// 1024, empty `SigningPubKey` and `TxnSignature`, and no
/// `LastLedgerSequence`, which would make it another transaction.
async fn fill_set_manifest<C: Client + ?Sized>(
    client: &C,
    tx: &mut Value,
    account: &str,
    profile: Option<xrpl_core::codec::definitions::Profile>,
    definitions: &xrpl_core::codec::Definitions,
) -> Result<(), ClientError> {
    use xrpl_core::codec::definitions::Profile;
    let missing = |tx: &Value, field: &str| tx.get(field).is_none_or(Value::is_null);
    let manifest = tx
        .get("Manifest")
        .ok_or_else(|| ClientError::InvalidRequest("a SetManifest carries its Manifest".into()))?;
    let manifest_len = definitions.encode(manifest)?.len();
    let (need_fee, need_seq, need_network) = (
        missing(tx, "Fee"),
        missing(tx, "Sequence"),
        missing(tx, "NetworkID"),
    );
    let fee_fut = async {
        if need_fee {
            client.fee().await.map(Some)
        } else {
            Ok(None)
        }
    };
    let seq_fut = async {
        if !need_seq || profile == Some(Profile::AlphaNet) {
            return Ok(0);
        }
        match client.account_info(account, LedgerIndex::Current).await {
            Ok(info) => Ok(info.account_data.sequence),
            Err(ClientError::RpcError { code, .. }) if code == "actNotFound" => Ok(0),
            Err(e) => Err(e),
        }
    };
    let network_fut = async {
        if need_network {
            client.server_info().await.map(|r| r.info.network_id)
        } else {
            Ok(None)
        }
    };
    let (fee, sequence, network_id) =
        futures::future::try_join3(fee_fut, seq_fut, network_fut).await?;
    let fee = match fee {
        Some(fee) => {
            let base = parse_drops("base_fee", &fee.drops.base_fee)?;
            let drops = xrpl_core::manifest::set_manifest_fee_drops(base, manifest_len)
                .ok_or_else(|| {
                    ClientError::UnexpectedResponse(format!(
                        "no canonical SetManifest fee for a {manifest_len}-byte manifest at a \
                         base fee of {base} drops"
                    ))
                })?;
            Some(capped_fee(drops, client.max_fee_drops())?)
        }
        None => None,
    };
    let need_signing_key = missing(tx, "SigningPubKey");
    let need_signature = missing(tx, "TxnSignature");
    let obj = tx.as_object_mut().ok_or_else(|| {
        ClientError::InvalidRequest("the transaction is not a JSON object".into())
    })?;
    if need_seq {
        obj.insert("Sequence".into(), json!(sequence));
    }
    if let Some(id) = network_id.filter(|id| *id > 1024) {
        obj.insert("NetworkID".into(), json!(id));
    }
    if let Some(fee) = fee {
        obj.insert("Fee".into(), json!(fee.to_string()));
    }
    if need_signing_key {
        obj.insert("SigningPubKey".into(), json!(""));
    }
    if need_signature {
        obj.insert("TxnSignature".into(), json!(""));
    }
    Ok(())
}

/// `Send` on native targets, nothing on `wasm32` (re-exported from
/// `halcyon-xrpl-core`, where signing keys use it too).
pub use xrpl_core::{MaybeSend, MaybeSync};

/// The future [`Transport::send_raw`] returns: boxed, and `Send` on
/// native targets.
///
/// ```
/// # use serde_json::json;
/// # struct Canned(Value);
/// # impl Transport for Canned {
/// #     fn send_raw<'a>(&'a self, _: &'a str, _: Value) -> TransportFuture<'a> {
/// #         let answer = self.0.clone();
/// #         Box::pin(async move { Ok(answer) })
/// #     }
/// # }
/// use serde_json::Value;
/// use xrpl_client::{Client, Transport, TransportFuture};
///
/// /// Logs each request, then sends it with another transport.
/// struct Logged<T>(T);
/// impl<T: Transport> Transport for Logged<T> {
///     fn send_raw<'a>(&'a self, method: &'a str, params: Value) -> TransportFuture<'a> {
///         println!("-> {method}");
///         self.0.send_raw(method, params)
///     }
///     fn max_fee_drops(&self) -> u64 { self.0.max_fee_drops() } // keep its fee cap
/// }
/// # async fn run() -> Result<(), xrpl_client::ClientError> {
/// let client = Logged(Canned(json!({"ledger_current_index": 7})));
/// assert_eq!(client.ledger_current().await?, 7);
/// # Ok(())
/// # }
/// # futures::executor::block_on(run()).unwrap();
/// ```
#[cfg(not(target_arch = "wasm32"))]
pub type TransportFuture<'a> =
    std::pin::Pin<Box<dyn Future<Output = Result<Value, ClientError>> + Send + 'a>>;
/// The future [`Transport::send_raw`] returns: boxed, and `Send` on
/// native targets.
#[cfg(target_arch = "wasm32")]
pub type TransportFuture<'a> =
    std::pin::Pin<Box<dyn Future<Output = Result<Value, ClientError>> + 'a>>;

/// How requests reach a `rippled` server: one method, and the fee cap. The
/// HTTP and WebSocket clients implement it; implement it for your own
/// transport (a proxy, a mock in tests) and you have every [`Client`]
/// method. It is object safe, so `Arc<dyn Transport>` and
/// `Box<dyn Transport>` are clients too. [`Client`] adds `api_version`
/// ([`API_VERSION`]) to the parameters before they reach
/// [`Transport::send_raw`], which sends them as given.
///
/// ```
/// use std::sync::Arc;
/// use serde_json::{json, Value};
/// use xrpl_client::{Client, ClientError, Transport, TransportFuture};
///
/// /// A transport that answers every request with a fixed result.
/// struct Canned(Value);
///
/// impl Transport for Canned {
///     fn send_raw<'a>(&'a self, _method: &'a str, _params: Value) -> TransportFuture<'a> {
///         let answer = self.0.clone();
///         Box::pin(async move { Ok::<Value, ClientError>(answer) })
///     }
/// }
///
/// # async fn run() -> Result<(), ClientError> {
/// let client: Arc<dyn Transport> = Arc::new(Canned(json!({"ledger_current_index": 7})));
/// assert_eq!(client.ledger_current().await?, 7);
/// # Ok(())
/// # }
/// # futures::executor::block_on(run()).unwrap();
/// ```
pub trait Transport: MaybeSend + MaybeSync {
    /// Send `method` with `params` and return the response's `result`.
    /// A rippled error (`"status": "error"`) is [`ClientError::RpcError`].
    ///
    /// ```
    /// # use serde_json::{json, Value};
    /// # use xrpl_client::{Transport, TransportFuture};
    /// # struct Echo;
    /// # impl Transport for Echo {
    /// #     fn send_raw<'a>(&'a self, _: &'a str, params: Value) -> TransportFuture<'a> {
    /// #         Box::pin(async move { Ok(params) })
    /// #     }
    /// # }
    /// # async fn run() -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::{Client, Transport};
    ///
    /// // `Echo` answers with the parameters it receives.
    /// assert_eq!(Echo.send_raw("fee", json!({})).await?, json!({}));
    /// // `Client::raw_request` adds the API version first.
    /// assert_eq!(Echo.raw_request("fee", json!({})).await?, json!({"api_version": 2}));
    /// # Ok(())
    /// # }
    /// # futures::executor::block_on(run()).unwrap();
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] when `rippled` answers with an error (`code`
    /// is its token, such as `actNotFound`), and
    /// [`ClientError::UnexpectedResponse`] for an answer with no `result` (or,
    /// over HTTP, a body too large or not UTF-8), and [`ClientError::Timeout`]
    /// when no answer comes in time. Over HTTP a request also fails with
    /// [`ClientError::Transport`] (no connection, a broken exchange),
    /// [`ClientError::HttpStatus`] or [`ClientError::Json`]; over WebSocket
    /// with [`ClientError::Disconnected`].
    fn send_raw<'a>(&'a self, method: &'a str, params: Value) -> TransportFuture<'a>;

    /// The most [`Client::autofill`] sets as a `Fee`, in drops:
    /// [`DEFAULT_MAX_FEE_DROPS`] (2 XRP) unless the client was built with
    /// another (`with_max_fee_drops`).
    ///
    /// ```
    /// # #[cfg(feature = "http")] {
    /// use xrpl_client::{Transport, XrplHttpClient};
    ///
    /// let client = XrplHttpClient::builder("https://s.altnet.rippletest.net:51234")
    ///     .max_fee_drops(50_000)
    ///     .build()?;
    /// assert_eq!(client.max_fee_drops(), 50_000);
    /// # }
    /// # Ok::<(), xrpl_client::ClientError>(())
    /// ```
    fn max_fee_drops(&self) -> u64 {
        DEFAULT_MAX_FEE_DROPS
    }
}

impl<T: Transport + ?Sized> Transport for &T {
    fn send_raw<'a>(&'a self, method: &'a str, params: Value) -> TransportFuture<'a> {
        (**self).send_raw(method, params)
    }
    fn max_fee_drops(&self) -> u64 {
        (**self).max_fee_drops()
    }
}

impl<T: Transport + ?Sized> Transport for Box<T> {
    fn send_raw<'a>(&'a self, method: &'a str, params: Value) -> TransportFuture<'a> {
        (**self).send_raw(method, params)
    }
    fn max_fee_drops(&self) -> u64 {
        (**self).max_fee_drops()
    }
}

impl<T: Transport + ?Sized> Transport for std::sync::Arc<T> {
    fn send_raw<'a>(&'a self, method: &'a str, params: Value) -> TransportFuture<'a> {
        (**self).send_raw(method, params)
    }
    fn max_fee_drops(&self) -> u64 {
        (**self).max_fee_drops()
    }
}

/// Every typed `rippled` method, on any [`Transport`]: the HTTP and
/// WebSocket clients, `Arc<dyn Transport>`, or your own. Bring it into scope
/// (`use xrpl_client::Client;`) to call the methods. On native targets every
/// future it returns is `Send`, so generic code can spawn it.
///
/// Every request asks for [`API_VERSION`], unless its parameters name a
/// version. The methods that wait ([`Client::submit_and_wait`] and those
/// built on it) wait with Tokio's timer on native targets, so run them in a
/// Tokio runtime with its timer enabled (`#[tokio::main]` has it); in
/// `wasm32` they wait with JavaScript's `setTimeout`.
///
/// ```no_run
/// # #[cfg(all(feature = "http", feature = "ws"))] {
/// use xrpl_client::types::LedgerIndex;
/// use xrpl_client::{Client, ClientError, XrplHttpClient, XrplWsClient};
///
/// /// An account's XRP, in drops, over any transport.
/// async fn drops(client: &impl Client, account: &str) -> Result<Option<u64>, ClientError> {
///     let info = client.account_info(account, LedgerIndex::Validated).await?;
///     Ok(info.account_data.balance_drops())
/// }
///
/// # async fn run() -> Result<(), ClientError> {
/// let http = XrplHttpClient::new("https://s.altnet.rippletest.net:51234")?;
/// let ws = XrplWsClient::connect("wss://s.altnet.rippletest.net:51233").await?;
/// println!("{:?}", drops(&http, "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe").await?);
/// println!("{:?}", drops(&ws, "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe").await?);
/// # Ok(())
/// # }
/// # }
/// ```
pub trait Client: Transport {
    /// Send `method` with `params` (and `api_version`, [`API_VERSION`],
    /// unless `params` names one) and return the response's `result`, as the
    /// transport sends it ([`Transport::send_raw`]).
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use serde_json::json;
    ///
    /// let closed = client.raw_request("ledger_closed", json!({})).await?;
    /// println!("ledger {} closed", closed["ledger_index"]);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Transport::send_raw`].
    fn raw_request<'a>(
        &'a self,
        method: &'a str,
        params: Value,
    ) -> impl Future<Output = Result<Value, ClientError>> + MaybeSend + 'a {
        self.send_raw(method, with_api_version(params))
    }

    /// Send a typed request and decode its `result`.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::requests::NoRippleCheckRequest;
    ///
    /// let check = client
    ///     .request(&NoRippleCheckRequest::new("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", "user"))
    ///     .await?;
    /// for problem in &check.problems {
    ///     println!("{problem}");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of [`Client::raw_request`], and [`ClientError::Json`] when
    /// the answer does not decode as `R::Response`.
    fn request<R: Request>(
        &self,
        req: &R,
    ) -> impl Future<Output = Result<R::Response, ClientError>> + MaybeSend {
        async move {
            let result = self
                .raw_request(R::METHOD, serde_json::to_value(req)?)
                .await?;
            Ok(serde_json::from_value(result)?)
        }
    }

    /// The pages of a paginated request, one at a time: follow its `marker`
    /// with no page limit, and stop reading when you have enough (for an
    /// account's whole history, or a list longer than [`MAX_PAGES`] pages).
    /// Every page after the first asks for the ledger the first came from.
    /// The stream ends after the last page, or after an error.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use futures::{pin_mut, StreamExt};
    /// use xrpl_client::requests::AccountTxRequest;
    ///
    /// let pages = client.pages(AccountTxRequest::new("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe"));
    /// pin_mut!(pages);
    /// let mut seen = 0;
    /// while let Some(page) = pages.next().await {
    ///     seen += page?.len();
    ///     if seen >= 10_000 {
    ///         break;
    ///     }
    /// }
    /// # Ok(())
    /// # }
    /// ```
    fn pages<R: Paginated>(
        &self,
        req: R,
    ) -> impl futures::Stream<Item = Result<Vec<R::Item>, ClientError>> + MaybeSend {
        futures::stream::unfold(Some(req), move |state| async move {
            let req = state?;
            match self.request(&req).await {
                Err(e) => Some((Err(e), None)),
                Ok(response) => {
                    let ledger = R::ledger_of(&response);
                    let (items, marker) = R::page(response);
                    // A marker is only good for the ledger it came from.
                    let next = marker.map(|marker| {
                        let next = req.with_marker(marker);
                        match ledger {
                            Some(index) => next.at_ledger(index),
                            None => next,
                        }
                    });
                    Some((Ok(items), next))
                }
            }
        })
    }

    /// Send a paginated request and follow its `marker` to the last page
    /// (at most [`MAX_PAGES`] pages, else [`ClientError::PaginationLimitReached`];
    /// for more, read them with [`Client::pages`]).
    /// Every page after the first asks for the ledger the first came from,
    /// so the result is one ledger's state, never a mix of two.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::requests::AccountObjectsRequest;
    ///
    /// let objects = client
    ///     .request_all(AccountObjectsRequest::new("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe"))
    ///     .await?;
    /// println!("{} ledger entries", objects.len());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::PaginationLimitReached`] when there are still more
    /// pages after [`MAX_PAGES`], and the errors of [`Client::request`] for
    /// any page.
    fn request_all<R: Paginated>(
        &self,
        req: R,
    ) -> impl Future<Output = Result<Vec<R::Item>, ClientError>> + MaybeSend {
        async move {
            let mut all = Vec::new();
            let mut req = req;
            for _ in 0..MAX_PAGES {
                let response = self.request(&req).await?;
                let ledger = R::ledger_of(&response);
                let (items, marker) = R::page(response);
                all.extend(items);
                match marker {
                    Some(marker) => {
                        req = req.with_marker(marker);
                        // A marker is only good for the ledger it came from.
                        if let Some(index) = ledger {
                            req = req.at_ledger(index);
                        }
                    }
                    None => return Ok(all),
                }
            }
            Err(ClientError::PaginationLimitReached(MAX_PAGES))
        }
    }

    /// Get account information.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    ///
    /// let info = client.account_info("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", LedgerIndex::Validated).await?;
    /// println!("{}, next sequence {}", info.account_data.balance, info.account_data.sequence);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] (`actNotFound`) for an account that does
    /// not exist in that ledger, and the errors of [`Client::request`].
    fn account_info(
        &self,
        account: &str,
        ledger: LedgerIndex,
    ) -> impl Future<Output = Result<AccountInfo, ClientError>> + MaybeSend {
        async move {
            self.request(&AccountInfoRequest {
                ledger_index: ledger,
                ..AccountInfoRequest::new(account)
            })
            .await
        }
    }

    /// Get current fee information.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// let fee = client.fee().await?;
    /// println!("open ledger fee: {} drops", fee.drops.open_ledger_fee);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of [`Client::request`].
    fn fee(&self) -> impl Future<Output = Result<FeeResult, ClientError>> + MaybeSend {
        async move { self.request(&FeeRequest {}).await }
    }

    /// Get the current (open) ledger index.
    ///
    /// ```
    /// # use serde_json::{json, Value};
    /// # use xrpl_client::{Transport, TransportFuture};
    /// # struct Canned(Value);
    /// # impl Transport for Canned {
    /// #     fn send_raw<'a>(&'a self, _: &'a str, _: Value) -> TransportFuture<'a> {
    /// #         let answer = self.0.clone();
    /// #         Box::pin(async move { Ok(answer) })
    /// #     }
    /// # }
    /// # async fn run() -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::Client;
    ///
    /// // A transport that answers as a server whose open ledger is 7.
    /// let client = Canned(json!({"ledger_current_index": 7}));
    /// assert_eq!(client.ledger_current().await?, 7);
    /// # Ok(())
    /// # }
    /// # futures::executor::block_on(run()).unwrap();
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of [`Client::request`].
    fn ledger_current(&self) -> impl Future<Output = Result<u32, ClientError>> + MaybeSend {
        async move {
            Ok(self
                .request(&LedgerCurrentRequest {})
                .await?
                .ledger_current_index)
        }
    }

    /// Get ledger information.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    ///
    /// let ledger = client.ledger(LedgerIndex::Validated).await?;
    /// println!("ledger {:?}: {:?}", ledger.ledger_index, ledger.ledger_hash);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] (`lgrNotFound`) for a ledger the server does
    /// not have, and the errors of [`Client::request`].
    fn ledger(
        &self,
        ledger: LedgerIndex,
    ) -> impl Future<Output = Result<LedgerResult, ClientError>> + MaybeSend {
        async move { self.request(&LedgerRequest::new(ledger)).await }
    }

    /// Submit a signed transaction blob (hex) once and sort the server's
    /// **preliminary** result: `tem`/`tef` and most `tel` results are
    /// [`ClientError::TransactionFailed`]; `ter` and the load/queue `tel`s
    /// (`telINSUF_FEE_P`, `telCAN_NOT_QUEUE*`) are
    /// [`ClientError::TransactionRetry`]; `tec` is
    /// [`ClientError::TransactionClaimed`].
    ///
    /// None of these is final except a `tem`: a transaction that got `tec`
    /// or `terQUEUED` here can still succeed, and one that got `tesSUCCESS`
    /// can still fail. For the outcome, use [`Client::submit_and_wait`];
    /// never sign a replacement on the strength of this result alone.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client, tx_blob: &str) -> Result<(), xrpl_client::ClientError> {
    /// // `tx_blob`: a signed transaction, in hex.
    /// let preliminary = client.submit(tx_blob).await?;
    /// println!("sent {:?}; not final until a validated ledger holds it", preliminary.hash());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::TransactionFailed`], [`ClientError::TransactionRetry`]
    /// or [`ClientError::TransactionClaimed`] for an engine result other than
    /// `tesSUCCESS`, sorted as above ([`ClientError::UnexpectedResponse`] for
    /// one of no known class), and the errors of [`Client::request`].
    fn submit(
        &self,
        tx_blob: &str,
    ) -> impl Future<Output = Result<SubmitResult, ClientError>> + MaybeSend {
        async move { classify_submit(self.request(&SubmitRequest::new(tx_blob)).await?) }
    }

    /// Submit a multi-signed transaction (JSON with `Signers` and an empty
    /// `SigningPubKey`); the engine result is sorted as for [`Client::submit`].
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client, tx_json: serde_json::Value) -> Result<(), xrpl_client::ClientError> {
    /// // `tx_json`: the transaction with its `Signers` and an empty `SigningPubKey`.
    /// let preliminary = client.submit_multisigned(&tx_json).await?;
    /// println!("sent {:?}", preliminary.hash());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// The same as [`Client::submit`].
    fn submit_multisigned(
        &self,
        tx_json: &Value,
    ) -> impl Future<Output = Result<SubmitResult, ClientError>> + MaybeSend {
        async move {
            classify_submit(
                self.request(&SubmitMultisignedRequest::new(tx_json.clone()))
                    .await?,
            )
        }
    }

    /// What a transaction would do in the open ledger, without signing or
    /// submitting it (rippled 2.4+). Leave out `SigningPubKey` and
    /// `TxnSignature`; `Fee`, `Sequence` and the like are filled in.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use serde_json::json;
    ///
    /// let payment = json!({
    ///     "TransactionType": "Payment",
    ///     "Account": "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD",
    ///     "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
    ///     "Amount": "1000000",
    /// });
    /// let outcome = client.simulate(&payment).await?;
    /// println!("{} (applied: {})", outcome.engine_result, outcome.applied);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] when the server refuses the transaction
    /// (`unknownCmd` from a server older than 2.4), and the errors of
    /// [`Client::request`]. A transaction that would fail is not an error:
    /// its engine result is in the answer.
    fn simulate(
        &self,
        tx_json: &Value,
    ) -> impl Future<Output = Result<SimulateResult, ClientError>> + MaybeSend {
        async move { self.request(&SimulateRequest::new(tx_json.clone())).await }
    }

    /// Look up a transaction by hash.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// let tx = client.tx("E17E9EB903392000BC727251524391893D147E280B64F02EE0B5B9CFE7968CDA").await?;
    /// println!("{:?} in ledger {:?}", tx.transaction_result(), tx.ledger_index);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] (`txnNotFound`) for a transaction the server
    /// does not find, and the errors of [`Client::request`].
    fn tx(&self, hash: &str) -> impl Future<Output = Result<TxResult, ClientError>> + MaybeSend {
        async move { self.request(&TxRequest::new(hash)).await }
    }

    /// Get trust lines for an account (one page of up to 400).
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    ///
    /// let page = client.account_lines("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", LedgerIndex::Validated).await?;
    /// for line in &page.lines {
    ///     println!("{} {} with {}", line.balance, line.currency, line.account);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] (`actNotFound`) for an account that does
    /// not exist in that ledger, and the errors of [`Client::request`].
    fn account_lines(
        &self,
        account: &str,
        ledger: LedgerIndex,
    ) -> impl Future<Output = Result<AccountLinesResult, ClientError>> + MaybeSend {
        async move { self.request(&account_lines_request(account, ledger)).await }
    }

    /// Get open offers for an account (one page of up to 400).
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    ///
    /// let page = client.account_offers("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", LedgerIndex::Validated).await?;
    /// for offer in &page.offers {
    ///     println!("#{}: {:?} for {:?}", offer.seq, offer.taker_gets, offer.taker_pays);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] (`actNotFound`) for an account that does
    /// not exist in that ledger, and the errors of [`Client::request`].
    fn account_offers(
        &self,
        account: &str,
        ledger: LedgerIndex,
    ) -> impl Future<Output = Result<AccountOffersResult, ClientError>> + MaybeSend {
        async move { self.request(&account_offers_request(account, ledger)).await }
    }

    /// Get NFTs owned by an account (one page of up to 400).
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    ///
    /// let page = client.account_nfts("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", LedgerIndex::Validated).await?;
    /// for nft in &page.account_nfts {
    ///     println!("{} (taxon {})", nft.nf_token_id, nft.nf_token_taxon);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] (`actNotFound`) for an account that does
    /// not exist in that ledger, and the errors of [`Client::request`].
    fn account_nfts(
        &self,
        account: &str,
        ledger: LedgerIndex,
    ) -> impl Future<Output = Result<AccountNftsResult, ClientError>> + MaybeSend {
        async move { self.request(&account_nfts_request(account, ledger)).await }
    }

    /// The best offers (up to 20) that give `taker_gets` for `taker_pays`:
    /// the same order as [`BookOffersRequest::new`] and `rippled`'s
    /// `book_offers` (what the offer gives, then what it wants).
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_core::types::Asset;
    ///
    /// // Offers that give XRP for USD issued by rHb9CJAW….
    /// let usd = Asset::token("USD", "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh")?;
    /// let book = client.book_offers(&Asset::xrp(), &usd).await?;
    /// println!("{} offers", book.offers.len());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] when the server refuses the request, and the
    /// errors of [`Client::request`].
    fn book_offers(
        &self,
        taker_gets: &xrpl_core::types::Asset,
        taker_pays: &xrpl_core::types::Asset,
    ) -> impl Future<Output = Result<BookOffersResult, ClientError>> + MaybeSend {
        async move {
            self.request(
                &BookOffersRequest::new(taker_gets.clone(), taker_pays.clone()).with_limit(20u32),
            )
            .await
        }
    }

    /// Both sides of the order book for `base` priced in `quote`, from one
    /// validated ledger: the asks (offers selling `base` for `quote`) and
    /// the bids (offers buying `base` with `quote`), best first, up to
    /// `limit` offers a side. See [`OrderBook`] for prices and the spread.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_core::types::Asset;
    ///
    /// let usd = Asset::token("USD", "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh")?;
    /// let book = client.order_book(&Asset::xrp(), &usd, 10).await?;
    /// println!("ledger {}: spread {:?}", book.ledger_index, book.spread());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] when the server refuses the request, and the
    /// errors of [`Client::request`]; [`ClientError::UnexpectedResponse`]
    /// when the server names no ledger for the first side.
    fn order_book<'a>(
        &'a self,
        base: &'a xrpl_core::types::Asset,
        quote: &'a xrpl_core::types::Asset,
        limit: u32,
    ) -> impl Future<Output = Result<OrderBook, ClientError>> + MaybeSend + 'a {
        async move {
            let asks = self
                .request(
                    &BookOffersRequest::new(base.clone(), quote.clone())
                        .with_limit(limit)
                        .with_ledger_index(LedgerIndex::Validated),
                )
                .await?;
            let ledger_index = asks.ledger_index.ok_or_else(|| {
                ClientError::UnexpectedResponse("book_offers named no validated ledger".into())
            })?;
            // The other side from the same ledger.
            let bids = self
                .request(
                    &BookOffersRequest::new(quote.clone(), base.clone())
                        .with_limit(limit)
                        .with_ledger_index(LedgerIndex::Index(ledger_index)),
                )
                .await?;
            Ok(OrderBook {
                base: base.clone(),
                quote: quote.clone(),
                asks: asks.offers,
                bids: bids.offers,
                ledger_index,
                validated: asks.validated.unwrap_or(false) && bids.validated.unwrap_or(false),
            })
        }
    }

    /// Get AMM pool information.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_core::types::Asset;
    ///
    /// let usd = Asset::token("USD", "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh")?;
    /// let pool = client.amm_info(&Asset::xrp(), &usd).await?.amm;
    /// println!("{:?} and {:?}, fee {:?}", pool.amount, pool.amount2, pool.trading_fee);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] (`actNotFound`) when no AMM holds that pair
    /// of assets, and the errors of [`Client::request`].
    fn amm_info(
        &self,
        asset: &xrpl_core::types::Asset,
        asset2: &xrpl_core::types::Asset,
    ) -> impl Future<Output = Result<AmmInfoResult, ClientError>> + MaybeSend {
        async move {
            self.request(&AmmInfoRequest::new(asset.clone(), asset2.clone()))
                .await
        }
    }

    /// An account's latest transactions: one page of up to 200, newest
    /// first, from every validated ledger. For other bounds, order or page
    /// size, send an [`AccountTxRequest`] (with [`Client::request`], or
    /// [`Client::pages`] to read on page by page):
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::requests::AccountTxRequest;
    ///
    /// let oldest = client
    ///     .request(&AccountTxRequest::new("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe")
    ///         .with_forward(true)
    ///         .with_limit(10u32))
    ///     .await?;
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] when the server refuses the request
    /// (`actMalformed` for an address that is not valid), and the errors of
    /// [`Client::request`].
    fn account_tx(
        &self,
        account: &str,
    ) -> impl Future<Output = Result<AccountTxResult, ClientError>> + MaybeSend {
        async move {
            self.request(&AccountTxRequest::new(account).with_limit(200u32))
                .await
        }
    }

    /// Get objects owned by an account (limit defaults to 200).
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    ///
    /// // The account's escrows: the first page, of up to 200.
    /// let account = "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe";
    /// let page = client.account_objects(account, Some("escrow"), LedgerIndex::Validated, None, None).await?;
    /// println!("{} escrows; more: {}", page.account_objects.len(), page.marker.is_some());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] (`actNotFound`) for an account that does
    /// not exist in that ledger, and the errors of [`Client::request`].
    fn account_objects(
        &self,
        account: &str,
        object_type: Option<&str>,
        ledger: LedgerIndex,
        limit: Option<u32>,
        marker: Option<Value>,
    ) -> impl Future<Output = Result<AccountObjectsResult, ClientError>> + MaybeSend {
        async move {
            self.request(&AccountObjectsRequest {
                limit: Some(limit.unwrap_or(200)),
                marker,
                ..account_objects_request(account, object_type, ledger)
            })
            .await
        }
    }

    /// Get currencies an account can send or receive: every page, merged.
    ///
    /// `rippled` 3.5.0 pages `account_currencies` (at most 10,000 owner
    /// directory entries a page); this follows `marker` on the ledger of the
    /// first answer and merges the pages' currencies, sorted and without
    /// repeats, as one answer (with no `marker`). Older servers answer in one
    /// page.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    ///
    /// let currencies = client.account_currencies("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", LedgerIndex::Validated).await?;
    /// println!("receives {:?}, sends {:?}", currencies.receive_currencies, currencies.send_currencies);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] (`actNotFound`) for an account that does
    /// not exist in that ledger; [`ClientError::PaginationLimitReached`]
    /// after [`MAX_PAGES`] pages; and the errors of [`Client::request`].
    fn account_currencies(
        &self,
        account: &str,
        ledger: LedgerIndex,
    ) -> impl Future<Output = Result<AccountCurrenciesResult, ClientError>> + MaybeSend {
        async move {
            let mut req = AccountCurrenciesRequest::new(account).with_ledger_index(ledger);
            let mut result = self.request(&req).await?;
            if result.marker.is_none() {
                return Ok(result);
            }
            if let Some(index) = result.ledger_index.or(result.ledger_current_index) {
                req.ledger_index = LedgerIndex::Index(index);
            }
            let mut receive: std::collections::BTreeSet<String> =
                std::mem::take(&mut result.receive_currencies)
                    .into_iter()
                    .collect();
            let mut send: std::collections::BTreeSet<String> =
                std::mem::take(&mut result.send_currencies)
                    .into_iter()
                    .collect();
            let mut pages = 1;
            while let Some(marker) = result.marker.take() {
                if pages >= MAX_PAGES {
                    return Err(ClientError::PaginationLimitReached(MAX_PAGES));
                }
                req.marker = Some(marker);
                let page = self.request(&req).await?;
                receive.extend(page.receive_currencies);
                send.extend(page.send_currencies);
                result.marker = page.marker;
                pages += 1;
            }
            result.receive_currencies = receive.into_iter().collect();
            result.send_currencies = send.into_iter().collect();
            result.limit = None;
            Ok(result)
        }
    }

    /// Get payment channels for an account.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    ///
    /// let (source, destination) = ("rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD", "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe");
    /// let page = client.account_channels(source, Some(destination), LedgerIndex::Validated).await?;
    /// for channel in &page.channels {
    ///     println!("{}: {} of {} drops paid out", channel.channel_id, channel.balance, channel.amount);
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] (`actNotFound`) for an account that does
    /// not exist in that ledger, and the errors of [`Client::request`].
    fn account_channels(
        &self,
        account: &str,
        destination_account: Option<&str>,
        ledger: LedgerIndex,
    ) -> impl Future<Output = Result<AccountChannelsResult, ClientError>> + MaybeSend {
        async move {
            self.request(&AccountChannelsRequest {
                destination_account: destination_account.map(Into::into),
                ledger_index: ledger,
                ..AccountChannelsRequest::new(account)
            })
            .await
        }
    }

    /// Get a single ledger entry by its object ID.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    /// use xrpl_core::hashes::keylet;
    ///
    /// // An account's AccountRoot entry, by its ID.
    /// let id = keylet::account("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe")?;
    /// let entry = client.ledger_entry(&id.to_string(), LedgerIndex::Validated).await?;
    /// println!("{:?}", entry.node);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] (`entryNotFound`) when that ledger holds no
    /// object with this ID, and the errors of [`Client::request`].
    fn ledger_entry(
        &self,
        index: &str,
        ledger: LedgerIndex,
    ) -> impl Future<Output = Result<LedgerEntryResult, ClientError>> + MaybeSend {
        async move {
            self.request(&LedgerEntryRequest {
                ledger_index: ledger,
                ..LedgerEntryRequest::new(index)
            })
            .await
        }
    }

    /// The `PQPublicKey` entry of the post-quantum key whose key id is
    /// `key_id` (`ledger_entry` with `pq_public_key`; XRPLF's
    /// `xrplf/quantum` branch at `683bd971f0`), or `None` when that ledger
    /// holds none (`entryNotFound`). It is what a signature by account
    /// reference needs: pass it to
    /// `xrpl_core::crypto::verify_transaction_with_keys` through a lookup.
    /// `xrpld` itself reads the **open** ledger ([`LedgerIndex::Current`])
    /// when it checks a submitted or relayed transaction
    /// (`PeerImp.cpp:3196`). Needs the `pq` feature.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    ///
    /// // The key id of an ML-DSA-44 key is its account ID.
    /// let key_id = xrpl_core::address::decode_account_id("rajLbcNJhGJGb8BsGMaaGBzRMvhgja9oZB")?;
    /// if let Some(entry) = client.pq_public_key(&key_id, LedgerIndex::Current).await? {
    ///     assert_eq!(entry.key_for(&key_id).map(<[u8]>::len), Some(1312));
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of [`Client::request`] other than `entryNotFound`, and
    /// [`ClientError::UnexpectedResponse`] for an answer that is not a
    /// `PQPublicKey` entry.
    #[cfg(feature = "pq")]
    fn pq_public_key(
        &self,
        key_id: &[u8; 20],
        ledger: LedgerIndex,
    ) -> impl Future<Output = Result<Option<xrpl_core::crypto::pq_key::PqPublicKeyEntry>, ClientError>>
           + MaybeSend {
        let request = PqPublicKeyRequest::for_key_id(key_id).with_ledger_index(ledger);
        async move {
            let entry = match self.request(&request).await {
                Ok(entry) => entry,
                Err(ClientError::RpcError { code, .. }) if code == "entryNotFound" => {
                    return Ok(None)
                }
                Err(e) => return Err(e),
            };
            let node = entry
                .node
                .map(|n| n.to_value())
                .transpose()
                .map_err(|e| ClientError::UnexpectedResponse(format!("PQPublicKey entry: {e}")))?
                .ok_or_else(|| ClientError::UnexpectedResponse("ledger_entry: no node".into()))?;
            xrpl_core::crypto::pq_key::PqPublicKeyEntry::from_json(&node)
                .map(Some)
                .map_err(|e| ClientError::UnexpectedResponse(e.to_string()))
        }
    }

    /// The `Manifest` entry stored at `public_key` (a validator's master
    /// key, or its current signing key), with `ledger_entry`'s
    /// `manifest_entry` (the `OnChainManifests` amendment of XRPLF's
    /// `xrplf/quantum` branch at `683bd971f0`). The entry holds the
    /// manifest field by field: `Account`, `PublicKey`, `SigningPubKey`,
    /// `Sequence`, `Domain`, `MasterSignature`, `Signature`, `ManifestID` (the
    /// other copy) (`ledger_entries.macro:643-660`). Its ID is
    /// `xrpl_core::hashes::keylet::manifest(public_key)`.
    ///
    /// A UOV key is named by its 33-byte validator reference `F2` ‖
    /// SHA-512Half(key form) (`xrpl_core::manifest::manifest_key_name`):
    /// pass that, not the key form (`LedgerEntry.cpp:636-642` at the 12-05
    /// `xrplf/uov` pin). AlphaNet's entries hold the key forms;
    /// `xrpl_core::manifest::manifest_from_entry` rebuilds the manifest from
    /// either layout.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client, master: Vec<u8>) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    ///
    /// let entry = client.manifest_entry(&master, LedgerIndex::Validated).await?;
    /// println!("{:?}", entry.node);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] (`entryNotFound`) when that ledger holds no
    /// manifest at that key, and the errors of [`Client::request`].
    fn manifest_entry(
        &self,
        public_key: &[u8],
        ledger: LedgerIndex,
    ) -> impl Future<Output = Result<LedgerEntryResult, ClientError>> + MaybeSend {
        let request = ManifestEntryRequest::for_public_key(public_key).with_ledger_index(ledger);
        async move { self.request(&request).await }
    }

    /// Put a validator manifest on the ledger: `submit` with `manifest`
    /// (the `OnChainManifests` amendment of XRPLF's `xrplf/quantum` branch at
    /// `683bd971f0`; [`SubmitManifestRequest`]). The server builds the
    /// `SetManifest` itself, paid by the master key's account; the engine
    /// result is sorted as for [`Client::submit`]. Its `tx_json` is the
    /// envelope, with its `hash`.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client, manifest: Vec<u8>) -> Result<(), xrpl_client::ClientError> {
    /// let preliminary = client.submit_manifest(&manifest).await?;
    /// println!("SetManifest {:?}", preliminary.tx_json.as_ref().and_then(|t| t.get("hash")));
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// As [`Client::submit`]; `xrpld` answers `notEnabled` without the
    /// amendment and `invalidParams` for a manifest that does not parse or
    /// verify.
    fn submit_manifest(
        &self,
        manifest: &[u8],
    ) -> impl Future<Output = Result<SubmitResult, ClientError>> + MaybeSend {
        let request = SubmitManifestRequest::new(hex::encode_upper(manifest));
        async move { classify_submit(self.request(&request).await?) }
    }

    /// The rules a `LoanSet`'s counterparty signs under on this server's
    /// network
    /// ([`loan::SigningRules`](xrpl_core::transaction::loan::SigningRules)):
    /// [`Current`](xrpl_core::transaction::loan::SigningRules::Current) if
    /// the latest validated ledger has `fixCleanup3_4_0` enabled, else
    /// [`BeforeFixCleanup3_4_0`](xrpl_core::transaction::loan::SigningRules::BeforeFixCleanup3_4_0).
    ///
    /// It reads the ledger's `Amendments` entry
    /// ([`keylet::amendments`](xrpl_core::hashes::keylet::amendments)), which
    /// every server serves, rather than the `feature` method: Clio answers
    /// `feature` with `badFeature` for an amendment newer than its release,
    /// even an enabled one (`fixCleanup3_4_0` on Clio 2.8.0). A network with no enabled amendment at all
    /// has no such entry, and so follows the old rules.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_core::transaction::loan::SigningRules;
    ///
    /// // Mainnet, Testnet and Devnet: SigningRules::Current.
    /// let rules = client.counterparty_signing_rules().await?;
    /// assert_eq!(rules, SigningRules::Current);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of [`Client::raw_request`], and
    /// [`ClientError::UnexpectedResponse`] for an answer with no `node`, or
    /// an `Amendments` list that is not an array of strings.
    fn counterparty_signing_rules(
        &self,
    ) -> impl Future<Output = Result<xrpl_core::transaction::loan::SigningRules, ClientError>> + MaybeSend
    {
        use xrpl_core::transaction::loan::SigningRules;
        async move {
            let params = json!({
                "index": xrpl_core::hashes::keylet::amendments().to_string(),
                "ledger_index": "validated",
            });
            let reply = match self.raw_request("ledger_entry", params).await {
                Ok(reply) => reply,
                Err(ClientError::RpcError { code, .. }) if code == "entryNotFound" => {
                    return Ok(SigningRules::BeforeFixCleanup3_4_0)
                }
                Err(e) => return Err(e),
            };
            let node = reply.get("node").ok_or_else(|| {
                ClientError::UnexpectedResponse("ledger_entry returned no node".into())
            })?;
            // An entry that holds only majorities has no Amendments list yet.
            let enabled = match node.get("Amendments") {
                None => Vec::new(),
                Some(list) => list
                    .as_array()
                    .and_then(|ids| {
                        ids.iter()
                            .map(|id| id.as_str().and_then(|s| s.parse().ok()))
                            .collect::<Option<Vec<xrpl_core::types::Hash256>>>()
                    })
                    .ok_or_else(|| {
                        ClientError::UnexpectedResponse(
                            "the Amendments entry's list is not an array of IDs".into(),
                        )
                    })?,
            };
            Ok(SigningRules::from_enabled_amendments(&enabled))
        }
    }

    /// The fee rules of the confidential transactions on the server's
    /// network (the `lattice` feature): whether XRPLF's
    /// `ConfidentialTransferLattice` amendment is enabled in the validated
    /// ledger. [`autofill`](Client::autofill) asks this for a transaction
    /// whose cost depends on it
    /// ([`FeeRules::matter_for`](xrpl_core::transaction::cost::FeeRules::matter_for)).
    ///
    /// It reads the ledger's `Amendments` entry, as
    /// [`counterparty_signing_rules`](Client::counterparty_signing_rules)
    /// does (not `feature`, which Clio refuses for an amendment newer than
    /// its release). A network with no enabled amendment has no such entry:
    /// the amendment is off.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// // AlphaNet (2026-12-14): on.
    /// let rules = client.confidential_fee_rules().await?;
    /// assert!(rules.confidential_transfer_lattice);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of [`Client::raw_request`], and
    /// [`ClientError::UnexpectedResponse`] for an answer with no `node`, or
    /// an `Amendments` list that is not an array of strings.
    #[cfg(feature = "lattice")]
    #[cfg_attr(docsrs, doc(cfg(feature = "lattice")))]
    fn confidential_fee_rules(
        &self,
    ) -> impl Future<Output = Result<xrpl_core::transaction::cost::FeeRules, ClientError>> + MaybeSend
    {
        use xrpl_core::transaction::cost::FeeRules;
        async move {
            let params = json!({
                "index": xrpl_core::hashes::keylet::amendments().to_string(),
                "ledger_index": "validated",
            });
            let reply = match self.raw_request("ledger_entry", params).await {
                Ok(reply) => reply,
                Err(ClientError::RpcError { code, .. }) if code == "entryNotFound" => {
                    return Ok(FeeRules::default())
                }
                Err(e) => return Err(e),
            };
            let node = reply.get("node").ok_or_else(|| {
                ClientError::UnexpectedResponse("ledger_entry returned no node".into())
            })?;
            let enabled = match node.get("Amendments") {
                None => Vec::new(),
                Some(list) => list
                    .as_array()
                    .and_then(|ids| {
                        ids.iter()
                            .map(|id| id.as_str().and_then(|s| s.parse().ok()))
                            .collect::<Option<Vec<xrpl_core::types::Hash256>>>()
                    })
                    .ok_or_else(|| {
                        ClientError::UnexpectedResponse(
                            "the Amendments entry's list is not an array of IDs".into(),
                        )
                    })?,
            };
            Ok(FeeRules::from_enabled_amendments(&enabled))
        }
    }

    /// Get server information.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// let info = client.server_info().await?.info;
    /// println!("{:?} on network {:?}, ledgers {:?}", info.build_version, info.network_id, info.complete_ledgers);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of [`Client::request`].
    fn server_info(
        &self,
    ) -> impl Future<Output = Result<ServerInfoResult, ClientError>> + MaybeSend {
        async move { self.request(&ServerInfoRequest {}).await }
    }

    /// The server's codec definitions, from its `server_definitions` answer
    /// (as xrpl.js builds an `XrplDefinitions` from one), checked against the
    /// hash the answer carries
    /// (`xrpl_core::codec::Definitions::from_server_definitions`). Use them
    /// for a network whose numbers the SDK does not bundle, with
    /// `Definitions::scope` around the signing and encoding calls.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// let definitions = client.codec_definitions().await?;
    /// println!("{:?}: PQKeySet is {:?}", definitions.hash(),
    ///     definitions.transaction_type_code("PQKeySet").ok());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of [`Client::raw_request`], and
    /// [`ClientError::Core`] for an answer that does not hash to its hash or
    /// lacks a section the codec needs.
    fn codec_definitions(
        &self,
    ) -> impl Future<Output = Result<xrpl_core::codec::Definitions, ClientError>> + MaybeSend {
        async move {
            let answer = self.raw_request("server_definitions", json!({})).await?;
            Ok(xrpl_core::codec::Definitions::from_server_definitions(
                &answer,
            )?)
        }
    }

    /// Get gateway balances for an issuing account.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    ///
    /// // What an issuer owes, apart from its own hot wallet's balance.
    /// let issuer = "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh";
    /// let hot_wallet = "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe";
    /// let balances = client.gateway_balances(issuer, Some(vec![hot_wallet]), LedgerIndex::Validated).await?;
    /// println!("{:?}", balances.obligations);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] when the server refuses the request
    /// (`actMalformed` for an address that is not valid), and the errors of
    /// [`Client::request`].
    fn gateway_balances(
        &self,
        account: &str,
        hotwallet: Option<Vec<&str>>,
        ledger: LedgerIndex,
    ) -> impl Future<Output = Result<GatewayBalancesResult, ClientError>> + MaybeSend {
        async move {
            self.request(&GatewayBalancesRequest {
                hotwallet: hotwallet.map(|h| h.into_iter().map(Into::into).collect()),
                ledger_index: ledger,
                ..GatewayBalancesRequest::new(account)
            })
            .await
        }
    }

    /// Fill in what a transaction needs and does not have (a field that is
    /// missing or `null`), asking the server concurrently:
    ///
    /// - `Sequence`: the account's next sequence, or 0 when the transaction
    ///   uses a `TicketSequence`;
    /// - `Fee`: what the open ledger charges for it now: its base cost as
    ///   `rippled` prices its type
    ///   ([`transaction_cost`](xrpl_core::transaction::cost::transaction_cost):
    ///   one owner reserve for `AccountDelete` and `AMMCreate`, more for an
    ///   `EscrowFinish` with a fulfillment, …) at the open-ledger fee. A
    ///   `LoanSet` is priced for its counterparty's signatures too (the size
    ///   of its signer list, or one). The fee is refused with
    ///   [`ClientError::FeeTooHigh`] above [`Transport::max_fee_drops`] (a
    ///   busy network, or a server that names any fee it likes, cannot make
    ///   it spend more);
    /// - `LastLedgerSequence`: the current ledger + [`LAST_LEDGER_OFFSET`];
    /// - `NetworkID`: on a network whose ID is above 1024, which requires it.
    ///
    /// A `Batch` also gets its inner transactions filled in (see
    /// `autofill_batch`), each of them with the network's `NetworkID` above
    /// 1024 as well, and none at 1024 or below. For a multi-signed transaction use
    /// [`Client::autofill_for_multisigning`], whose fee counts the signers.
    ///
    /// A key-publishing `PQKeySet` (or `PublicKeySet`) is priced by the
    /// rule of the definitions active at the call
    /// (`xrpl_core::codec::Definitions::scope`): base fee × the key form's
    /// bytes / 10 more under the develop numbers, one drop per byte more on
    /// AlphaNet, each scaled by the load. A `SetManifest`, which carries no
    /// signature and has one canonical form, gets that form: the canonical
    /// `Fee` at the voted base fee (`fee`'s `base_fee`, base × (100 + 10 ×
    /// the manifest's bytes), not scaled by load), the master account's
    /// `Sequence` (0 if it has no account, and always 0 on AlphaNet), empty
    /// `SigningPubKey` and `TxnSignature`, and **no** `LastLedgerSequence`.
    ///
    /// ```
    /// # async fn run() -> Result<(), xrpl_client::ClientError> {
    /// # use serde_json::{json, Value};
    /// # use xrpl_client::{Transport, TransportFuture};
    /// # struct Node;
    /// # impl Transport for Node {
    /// #     fn send_raw<'a>(&'a self, method: &'a str, _: Value) -> TransportFuture<'a> {
    /// #         let answer = match method {
    /// #             "account_info" => json!({"account_data": {"Account": "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD",
    /// #                 "Balance": "100000000", "Flags": 0, "OwnerCount": 0, "Sequence": 5}}),
    /// #             "fee" => json!({"drops": {"base_fee": "10", "median_fee": "5000",
    /// #                 "minimum_fee": "10", "open_ledger_fee": "12"}}),
    /// #             "ledger_current" => json!({"ledger_current_index": 7}),
    /// #             _ => json!({"info": {"network_id": 1}}),
    /// #         };
    /// #         Box::pin(async move { Ok(answer) })
    /// #     }
    /// # }
    /// # let client = Node;
    /// use xrpl_client::Client;
    ///
    /// // `client` answers as a server would: the account's next sequence is 5, the
    /// // open-ledger fee 12 drops, the open ledger 7.
    /// let mut tx = json!({"TransactionType": "AccountSet", "Account": "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD"});
    /// client.autofill(&mut tx).await?;
    /// assert_eq!(tx["Sequence"], 5);
    /// assert_eq!(tx["Fee"], "12");
    /// assert_eq!(tx["LastLedgerSequence"], 27);
    /// # Ok(())
    /// # }
    /// # futures::executor::block_on(run()).unwrap();
    /// ```
    ///
    /// # Errors
    ///
    /// - [`ClientError::FeeTooHigh`] for a fee above [`Transport::max_fee_drops`].
    /// - [`ClientError::UnexpectedResponse`] for a transaction with no
    ///   `Account`, or a server answer the fee cannot be worked out from.
    /// - [`ClientError::Core`] for a transaction that cannot be priced (no
    ///   `TransactionType`; a `LoanSet` with neither `Counterparty` nor
    ///   `LoanBrokerID`) or has an X-address for the other kind of network.
    /// - A [`ClientError`] when a request fails (`actNotFound` when
    ///   `Sequence` is missing and `Account` does not exist).
    /// - For a `Batch`, the errors of [`Client::autofill_batch`].
    fn autofill(
        &self,
        tx: &mut Value,
    ) -> impl Future<Output = Result<(), ClientError>> + MaybeSend {
        // Made now, so the definitions active at this call price it.
        self.autofill_for_multisigning(tx, 0)
    }

    /// [`Client::autofill`] for a transaction that `signers` accounts will
    /// sign: the fee is the open ledger's × (1 + `signers`), as `rippled`
    /// charges a multi-signed transaction, and `SigningPubKey` is set empty.
    /// With `signers` 0 it is exactly [`Client::autofill`].
    ///
    /// ```
    /// # async fn run() -> Result<(), xrpl_client::ClientError> {
    /// # use serde_json::{json, Value};
    /// # use xrpl_client::{Transport, TransportFuture};
    /// # struct Node;
    /// # impl Transport for Node {
    /// #     fn send_raw<'a>(&'a self, method: &'a str, _: Value) -> TransportFuture<'a> {
    /// #         let answer = match method {
    /// #             "account_info" => json!({"account_data": {"Account": "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD",
    /// #                 "Balance": "100000000", "Flags": 0, "OwnerCount": 0, "Sequence": 5}}),
    /// #             "fee" => json!({"drops": {"base_fee": "10", "median_fee": "5000",
    /// #                 "minimum_fee": "10", "open_ledger_fee": "12"}}),
    /// #             "ledger_current" => json!({"ledger_current_index": 7}),
    /// #             _ => json!({"info": {"network_id": 1}}),
    /// #         };
    /// #         Box::pin(async move { Ok(answer) })
    /// #     }
    /// # }
    /// # let client = Node;
    /// use xrpl_client::Client;
    ///
    /// // `client` answers with an open-ledger fee of 12 drops. Two signers: three times that.
    /// let mut tx = json!({"TransactionType": "AccountSet", "Account": "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD"});
    /// client.autofill_for_multisigning(&mut tx, 2).await?;
    /// assert_eq!(tx["Fee"], "36");
    /// assert_eq!(tx["SigningPubKey"], "");
    /// # Ok(())
    /// # }
    /// # futures::executor::block_on(run()).unwrap();
    /// ```
    ///
    /// # Errors
    ///
    /// The same as [`Client::autofill`].
    fn autofill_for_multisigning(
        &self,
        tx: &mut Value,
        signers: u32,
    ) -> impl Future<Output = Result<(), ClientError>> + MaybeSend {
        // The definitions active at the call decide the publication fee.
        let definitions = xrpl_core::codec::Definitions::active();
        let profile = definitions.profile();
        async move {
            let account = tx
                .get("Account")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    ClientError::InvalidRequest("the transaction has no Account".into())
                })?
                .to_string();
            if tx.get("TransactionType").and_then(Value::as_str) == Some("SetManifest") {
                if signers > 0 {
                    return Err(ClientError::InvalidRequest(
                        "a SetManifest carries no signature, so no signers".into(),
                    ));
                }
                return fill_set_manifest(self, tx, &account, profile, &definitions).await;
            }
            let missing = |tx: &Value, field: &str| tx.get(field).is_none_or(Value::is_null);
            let uses_ticket = !missing(tx, "TicketSequence");
            let need_seq = missing(tx, "Sequence");
            let need_fee = missing(tx, "Fee");
            let need_lls = missing(tx, "LastLedgerSequence");
            let need_network = missing(tx, "NetworkID");
            let kind = tx.get("TransactionType").and_then(Value::as_str);
            let is_batch = kind == Some("Batch");
            // What rippled charges for this type, to know what to look up.
            let cost = if need_fee {
                Some(xrpl_core::transaction::cost::transaction_cost(
                    tx,
                    usize::try_from(signers).unwrap_or(usize::MAX),
                )?)
            } else {
                None
            };
            // Under XRPLF's lattice amendment some confidential transactions
            // cost more: ask the network's rules when the cost depends on them.
            #[cfg(feature = "lattice")]
            let cost = match cost {
                Some(_) if xrpl_core::transaction::cost::FeeRules::matter_for(tx) => {
                    let rules = self.confidential_fee_rules().await?;
                    Some(xrpl_core::transaction::cost::transaction_cost_with_rules(
                        tx,
                        usize::try_from(signers).unwrap_or(usize::MAX),
                        rules,
                    )?)
                }
                other => other,
            };
            let counterparty_signs =
                need_fee && kind == Some("LoanSet") && tx.get("CounterpartySignature").is_none();

            let seq_fut = async {
                if need_seq && !uses_ticket {
                    self.account_info(&account, LedgerIndex::Current)
                        .await
                        .map(Some)
                } else {
                    Ok(None)
                }
            };
            let fee_fut = async {
                if !need_fee {
                    return Ok(None);
                }
                let ledger = async {
                    match &cost {
                        Some(cost) => ledger_fees(self, cost).await,
                        None => Ok(LedgerFees::default()),
                    }
                };
                let counterparty = async {
                    if counterparty_signs {
                        loan_counterparty_signers(self, tx).await
                    } else {
                        Ok(0)
                    }
                };
                let (fee, ledger, counterparty) =
                    futures::future::try_join3(self.fee(), ledger, counterparty).await?;
                Ok(Some((fee, ledger, counterparty)))
            };
            let lls_fut = async {
                if need_lls {
                    self.ledger_current().await.map(Some)
                } else {
                    Ok(None)
                }
            };
            let network_fut = async {
                if need_network {
                    self.server_info().await.map(|r| r.info.network_id)
                } else {
                    Ok(None)
                }
            };
            let (acct_info, fee_result, ledger_idx, network_id) =
                futures::future::try_join4(seq_fut, fee_fut, lls_fut, network_fut).await?;
            if let Some(id) = network_id {
                check_x_address_networks(tx, id)?;
            }
            let prices = match (fee_result, &cost) {
                (Some((fee, ledger, counterparty)), Some(cost)) => {
                    Some(Prices::new(&fee, cost, ledger, counterparty)?)
                }
                _ => None,
            };
            // Refuse a fee above the cap before changing anything.
            let fee = match (prices, cost) {
                (Some(p), Some(c)) if !is_batch => Some(capped_fee(
                    p.of(c)?
                        .saturating_add(p.pq_key_set_publication(tx, profile)?),
                    self.max_fee_drops(),
                )?),
                _ => None,
            };

            // A Batch is filled in two steps; on an error in the second, put
            // it back as it was.
            let original = is_batch.then(|| tx.clone());
            let obj = tx.as_object_mut().ok_or_else(|| {
                ClientError::InvalidRequest("the transaction is not a JSON object".into())
            })?;
            if need_seq && uses_ticket {
                obj.insert("Sequence".into(), json!(0));
            }
            if let Some(info) = acct_info {
                obj.insert("Sequence".into(), json!(info.account_data.sequence));
            }
            if let Some(idx) = ledger_idx {
                obj.insert(
                    "LastLedgerSequence".into(),
                    json!(idx.saturating_add(LAST_LEDGER_OFFSET)),
                );
            }
            if let Some(id) = network_id.filter(|id| *id > 1024) {
                obj.insert("NetworkID".into(), json!(id));
            }
            if signers > 0 {
                obj.insert("SigningPubKey".into(), json!(""));
            }
            if is_batch {
                let filled = fill_batch(self, tx, &account, prices, signers).await;
                if let (Err(_), Some(original)) = (&filled, original) {
                    *tx = original;
                }
                return filled;
            }
            if let Some(fee) = fee {
                obj.insert("Fee".into(), json!(fee.to_string()));
            }
            Ok(())
        }
    }

    /// The inner-transaction part of [`Client::autofill`] for a `Batch`: mark
    /// each inner transaction (`tfInnerBatchTxn`, `Fee` "0", empty
    /// `SigningPubKey`), give the ones without a `NetworkID` the outer
    /// transaction's when it is above 1024, number the ones without a
    /// `Sequence` or `TicketSequence` (the outer account's continue after the
    /// outer `Sequence`; other accounts' from their next sequence), and when the fee
    /// was missing, charge the batch for all of it as `rippled` prices a
    /// batch (two base fees, the outer transaction's own signers, each inner
    /// transaction's own cost, and one per account that must sign the
    /// batch), refused above the fee cap. (A BatchSigner that signs through
    /// its signer list needs one base fee per signer: set the `Fee` yourself
    /// for those.)
    ///
    /// `xrpld` checks each inner transaction as a transaction of its own, so
    /// on a network whose ID is above 1024 each must carry that `NetworkID`,
    /// and on one of 1024 or less none may (`preflight0`, `Transactor.cpp:77-99`
    /// at `xrplf/quantum` @`ab285170bf` and `xrplf/alphanet-uov-falcon`
    /// @`8b755aec22`, run for each inner transaction by `Batch.cpp:454-463` and
    /// `:400-409`); a batch that breaks the rule is refused,
    /// `temINVALID_INNER_BATCH`. So the outer `NetworkID` must be set before
    /// this is called ([`Client::autofill`] sets it), and an inner
    /// transaction's own `NetworkID` is kept as it is.
    ///
    /// ```
    /// # async fn run() -> Result<(), xrpl_client::ClientError> {
    /// # use serde_json::{json, Value};
    /// # use xrpl_client::{Transport, TransportFuture};
    /// # struct Node;
    /// # impl Transport for Node {
    /// #     fn send_raw<'a>(&'a self, method: &'a str, _: Value) -> TransportFuture<'a> {
    /// #         let answer = match method {
    /// #             "account_info" => json!({"account_data": {"Account": "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD",
    /// #                 "Balance": "100000000", "Flags": 0, "OwnerCount": 0, "Sequence": 5}}),
    /// #             "fee" => json!({"drops": {"base_fee": "10", "median_fee": "5000",
    /// #                 "minimum_fee": "10", "open_ledger_fee": "12"}}),
    /// #             "ledger_current" => json!({"ledger_current_index": 7}),
    /// #             _ => json!({"info": {"network_id": 1}}),
    /// #         };
    /// #         Box::pin(async move { Ok(answer) })
    /// #     }
    /// # }
    /// # let client = Node;
    /// use xrpl_client::Client;
    ///
    /// let (alice, bob) = ("rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD", "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1");
    /// let mut batch = json!({"TransactionType": "Batch", "Account": alice, "Sequence": 10, "Flags": 0x0001_0000,
    ///     "RawTransactions": [
    ///         {"RawTransaction": {"TransactionType": "Payment", "Account": alice, "Destination": bob, "Amount": "5000000"}},
    ///         {"RawTransaction": {"TransactionType": "Payment", "Account": bob, "Destination": alice, "Amount": "1000000"}},
    ///     ]});
    /// // `client` answers that Bob's next sequence is 5; the fee is 12 drops a base fee.
    /// client.autofill_batch(&mut batch, alice, Some(12), 0).await?;
    /// assert_eq!(batch["RawTransactions"][0]["RawTransaction"]["Sequence"], 11);
    /// assert_eq!(batch["RawTransactions"][1]["RawTransaction"]["Sequence"], 5);
    /// assert_eq!(batch["Fee"], "60"); // 2 for the batch, 1 per payment, 1 for Bob's signature
    /// # Ok(())
    /// # }
    /// # futures::executor::block_on(run()).unwrap();
    /// ```
    ///
    /// # Errors
    ///
    /// - [`ClientError::UnexpectedResponse`] for a batch with no `Sequence`
    ///   or `RawTransactions`, or an inner transaction with no `Account`.
    /// - [`ClientError::Core`] for an inner transaction that is not a JSON
    ///   object or has bad `Flags`, or a batch that cannot be priced.
    /// - [`ClientError::FeeTooHigh`] for a fee above [`Transport::max_fee_drops`].
    /// - A [`ClientError`] when a request fails or its answer cannot be used
    ///   (`actNotFound` for an inner transaction's account that does not
    ///   exist).
    fn autofill_batch(
        &self,
        tx: &mut Value,
        outer: &str,
        open_ledger_fee: Option<u64>,
        outer_signers: u32,
    ) -> impl Future<Output = Result<(), ClientError>> + MaybeSend {
        async move {
            let prices = match open_ledger_fee {
                Some(open) => {
                    // An inner transaction that costs an owner reserve, drops
                    // or gas needs the unescalated base fee to scale them as
                    // the open-ledger fee is, and the reserve or gas price.
                    let cost = xrpl_core::transaction::cost::transaction_cost(tx, 0)?;
                    if cost.owner_reserves > 0 || cost.extra_drops > 0 || cost.gas > 0 {
                        let (fee, ledger) =
                            futures::future::try_join(self.fee(), ledger_fees(self, &cost)).await?;
                        let base = parse_drops("base_fee", &fee.drops.base_fee)?;
                        Some(Prices::from_parts(open, Some(base), ledger, 0)?)
                    } else {
                        Some(Prices::from_parts(open, None, LedgerFees::default(), 0)?)
                    }
                }
                None => None,
            };
            fill_batch(self, tx, outer, prices, outer_signers).await
        }
    }

    /// Submit a signed blob and wait for its final outcome: the result of the
    /// validated ledger that holds it, or proof that no ledger ever will.
    ///
    /// - `Ok`: validated with `tesSUCCESS`.
    /// - [`ClientError::TransactionClaimed`] (with the validated `result`):
    ///   validated with a `tec`; the fee was charged.
    /// - [`ClientError::TransactionFailed`]: malformed (`tem`), or refused
    ///   (`tef`, `tel`) and in no ledger.
    /// - [`ClientError::TransactionExpired`]: its `LastLedgerSequence` is
    ///   validated and the server, holding every ledger up to it, finds it in
    ///   none. Only now is it safe to sign a replacement.
    /// - [`ClientError::OutcomeUnknown`]: it may have been sent but the
    ///   outcome could not be learned; look it up by `hash` before replacing.
    ///
    /// The blob must carry a `LastLedgerSequence` (autofill sets one), except
    /// a `SetManifest` (the `OnChainManifests` amendment), whose canonical
    /// envelope has none: it is waited on for [`LAST_LEDGER_OFFSET`]
    /// validated ledgers, and if no ledger holds it by then the outcome is
    /// [`ClientError::OutcomeUnknown`], never `TransactionExpired`, since
    /// anyone may still relay the same envelope. The
    /// transaction is looked up by its ID computed here, never by the
    /// server's word; a preliminary result is never taken as final; and a
    /// transaction the server dropped (`telINSUF_FEE_P`,
    /// `telCAN_NOT_QUEUE…`, or a failed connection) is resubmitted, as the
    /// same blob, until it is found or expires.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client, tx_blob: &str) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::ClientError;
    ///
    /// match client.submit_and_wait(tx_blob).await {
    ///     Ok(result) => println!("validated in ledger {:?}", result.ledger_index),
    ///     Err(ClientError::TransactionClaimed { engine_result, .. }) => println!("failed, fee charged: {engine_result}"),
    ///     Err(ClientError::TransactionExpired(_)) => println!("in no ledger, ever: safe to sign again"),
    ///     Err(ClientError::OutcomeUnknown { hash, .. }) => println!("look {hash} up before sending again"),
    ///     Err(e) => return Err(e),
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// The outcomes above. Before anything is sent: [`ClientError::Core`] for
    /// a blob that is not hex, does not decode, is not signed or has no
    /// `LastLedgerSequence`, and a [`ClientError`] when the validated ledger
    /// index cannot be read. A [`ClientError::RpcError`] for the submit
    /// itself (the server refused the request) is returned as it is.
    fn submit_and_wait(
        &self,
        tx_blob: &str,
    ) -> impl Future<Output = Result<TxResult, ClientError>> + MaybeSend {
        // Read with the definitions active at the call.
        let definitions = xrpl_core::codec::Definitions::active();
        async move {
            let tx = definitions.decode(
                &hex::decode(tx_blob)
                    .map_err(|e| xrpl_core::CoreError::InvalidHex(e.to_string()))?,
            )?;
            let hash = definitions
                .scope(|| xrpl_core::hashes::hash_signed_tx(&tx))?
                .to_string();
            let last_ledger = tx
                .get("LastLedgerSequence")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok());
            // A SetManifest has one canonical form, without a LastLedgerSequence.
            let unsigned_manifest =
                tx.get("TransactionType").and_then(Value::as_str) == Some("SetManifest");
            if last_ledger.is_none() && !unsigned_manifest {
                return Err(ClientError::Core(xrpl_core::CoreError::ValidationError(
                    "submit_and_wait needs a LastLedgerSequence, or it could wait forever".into(),
                )));
            }
            // Ledgers before this one were validated before the blob was sent.
            let first_ledger = self.validated_ledger_index().await?;
            // Without a last ledger, wait LAST_LEDGER_OFFSET ledgers; a canonical
            // SetManifest never expires, so not finding it then proves nothing.
            let (last_ledger_sequence, can_expire) = match last_ledger {
                Some(n) => (n, true),
                None => (first_ledger.saturating_add(LAST_LEDGER_OFFSET), false),
            };
            let unknown = |reason: String| ClientError::OutcomeUnknown {
                hash: hash.clone(),
                last_ledger_sequence,
                reason,
            };

            let resubmit = match self.request(&SubmitRequest::new(tx_blob)).await {
                Ok(sr) => {
                    let r = sr.engine_result.as_str();
                    let failed = || ClientError::TransactionFailed {
                        engine_result: sr.engine_result.clone(),
                        message: sr.engine_result_message.clone(),
                    };
                    if r.starts_with("tem") {
                        return Err(failed());
                    }
                    let dropped = is_dropped(r);
                    if (r.starts_with("tef") || r.starts_with("tel")) && !dropped {
                        // Not applied and not relayed, unless an earlier submit of
                        // this same blob already put it in a ledger.
                        match self.tx(&hash).await {
                            Err(ClientError::RpcError { ref code, .. })
                                if code == "txnNotFound" =>
                            {
                                return Err(failed())
                            }
                            Err(e) => return Err(unknown(e.to_string())),
                            Ok(_) => {}
                        }
                    }
                    dropped
                }
                // The server read the request and refused it: nothing was sent on.
                Err(e @ ClientError::RpcError { .. }) => return Err(e),
                // It may or may not have reached the server.
                Err(e) => {
                    tracing::warn!(%hash, error = %e, "submit failed; looking the transaction up");
                    true
                }
            };

            let mut failures = 0;
            loop {
                sleep_secs(POLL_SECS).await;
                match poll_outcome(self, &hash, first_ledger, last_ledger_sequence).await {
                    Ok(Poll::Validated(result)) => {
                        let result = *result;
                        return match result.transaction_result() {
                            Some("tesSUCCESS") => Ok(result),
                            Some(code) => Err(ClientError::TransactionClaimed {
                                engine_result: code.to_string(),
                                result: Some(Box::new(result)),
                            }),
                            None => Err(unknown("the validated transaction has no result".into())),
                        };
                    }
                    Ok(Poll::Pending { found }) => {
                        failures = 0;
                        if resubmit && !found {
                            let _ = self.request(&SubmitRequest::new(tx_blob)).await;
                        }
                    }
                    Ok(Poll::Expired) if can_expire => {
                        return Err(ClientError::TransactionExpired(last_ledger_sequence))
                    }
                    Ok(Poll::Expired) => {
                        return Err(unknown(format!(
                            "the SetManifest is in no ledger up to {last_ledger_sequence}; it \
                             carries no LastLedgerSequence, so it may still be applied later"
                        )))
                    }
                    Ok(Poll::Unprovable) => {
                        return Err(unknown(format!(
                            "the server lacks some of ledgers {first_ledger}..={last_ledger_sequence}, \
                             so it cannot show the transaction is in none"
                        )))
                    }
                    Err(e) => {
                        failures += 1;
                        if failures >= MAX_POLL_FAILURES {
                            return Err(unknown(e.to_string()));
                        }
                    }
                }
            }
        }
    }

    /// The index of the latest validated ledger.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// let index = client.validated_ledger_index().await?;
    /// println!("ledger {index} is validated");
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// The errors of [`Client::ledger`], and
    /// [`ClientError::UnexpectedResponse`] for an answer with no
    /// `ledger_index`.
    fn validated_ledger_index(&self) -> impl Future<Output = Result<u32, ClientError>> + MaybeSend {
        async move {
            self.ledger(LedgerIndex::Validated)
                .await?
                .ledger_index
                .ok_or_else(|| ClientError::UnexpectedResponse("ledger has no ledger_index".into()))
        }
    }

    /// Everything `account` holds, as typed amounts read from one ledger:
    /// its XRP, the balance of each trust line (with the peer as the issuer;
    /// negative when the account owes it) and each MPT it holds. The first
    /// answer fixes the ledger the others are read from, so the list is
    /// consistent. Like xrpl.js's `getBalances`, plus MPTs.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::error::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    ///
    /// for amount in client.balances("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", LedgerIndex::Validated).await? {
    ///     println!("{amount}");
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] (`actNotFound`) for an account that does
    /// not exist, and a [`ClientError`] when a request fails or an answer
    /// holds an amount that does not parse.
    fn balances(
        &self,
        account: &str,
        ledger: LedgerIndex,
    ) -> impl Future<Output = Result<Vec<xrpl_core::types::Amount>, ClientError>> + MaybeSend {
        async move {
            use xrpl_core::types::Amount;
            let info = self.account_info(account, ledger).await?;
            let pinned = info
                .ledger_index
                .or(info.ledger_current_index)
                .map_or(ledger, LedgerIndex::Index);
            let drops = info.account_data.balance_drops().ok_or_else(|| {
                ClientError::UnexpectedResponse("an account balance that is not XRP".into())
            })?;
            let (lines, objects) = futures::future::try_join(
                self.account_lines_all(account, pinned),
                self.account_objects_all(account, Some("mptoken"), pinned),
            )
            .await?;
            let mut amounts = vec![Amount::xrp(drops)?];
            for line in lines {
                amounts.push(Amount::token(&line.balance, &line.currency, &line.account)?);
            }
            for object in objects {
                if let LedgerObject::MPToken(token) = object {
                    let raw = token.mpt_amount.as_deref().unwrap_or("0");
                    let value = raw.parse::<i64>().map_err(|_| {
                        ClientError::UnexpectedResponse(format!(
                            "MPTAmount {raw:?} is not a number"
                        ))
                    })?;
                    amounts.push(Amount::mpt(value, &token.mp_token_issuance_id.to_string())?);
                }
            }
            Ok(amounts)
        }
    }

    /// A ledger with its transactions, checked against its hash: the header
    /// hashes to the ledger hash the server names, and the transactions
    /// rebuild the header's transaction tree, so they are exactly that
    /// ledger's (see [`xrpl_core::ledger`]). Compare the returned `hash`
    /// with one from a source you trust (another server, or trusted
    /// validators) to know the ledger is the network's.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    ///
    /// let ledger = client.verified_ledger(LedgerIndex::Validated).await?;
    /// println!("ledger {} ({}): {} transactions", ledger.header.ledger_index, ledger.hash, ledger.transactions.len());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::Core`] with a `ValidationError` when the answer does
    /// not check out (a transaction missing, added or changed, or a header
    /// that does not hash to the named ledger hash), and a [`ClientError`]
    /// when the request fails.
    fn verified_ledger(
        &self,
        ledger: LedgerIndex,
    ) -> impl Future<Output = Result<xrpl_core::ledger::VerifiedLedger, ClientError>> + MaybeSend
    {
        async move {
            let result = self
                .raw_request(
                    "ledger",
                    json!({"ledger_index": ledger, "transactions": true, "expand": true, "binary": true}),
                )
                .await?;
            Ok(xrpl_core::ledger::verify_ledger_response(&result)?)
        }
    }

    /// All trust lines of an account, following the marker.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    ///
    /// let lines = client.account_lines_all("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", LedgerIndex::Validated).await?;
    /// println!("{} trust lines", lines.len());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] (`actNotFound`) for an account that does
    /// not exist in that ledger, and the errors of [`Client::request_all`].
    fn account_lines_all(
        &self,
        account: &str,
        ledger: LedgerIndex,
    ) -> impl Future<Output = Result<Vec<TrustLine>, ClientError>> + MaybeSend {
        async move {
            self.request_all(account_lines_request(account, ledger))
                .await
        }
    }

    /// All offers of an account, following the marker.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    ///
    /// let offers = client.account_offers_all("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", LedgerIndex::Validated).await?;
    /// println!("{} open offers", offers.len());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] (`actNotFound`) for an account that does
    /// not exist in that ledger, and the errors of [`Client::request_all`].
    fn account_offers_all(
        &self,
        account: &str,
        ledger: LedgerIndex,
    ) -> impl Future<Output = Result<Vec<AccountOffer>, ClientError>> + MaybeSend {
        async move {
            self.request_all(account_offers_request(account, ledger))
                .await
        }
    }

    /// All NFTs of an account, following the marker.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    ///
    /// let nfts = client.account_nfts_all("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", LedgerIndex::Validated).await?;
    /// println!("{} NFTs", nfts.len());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] (`actNotFound`) for an account that does
    /// not exist in that ledger, and the errors of [`Client::request_all`].
    fn account_nfts_all(
        &self,
        account: &str,
        ledger: LedgerIndex,
    ) -> impl Future<Output = Result<Vec<NFToken>, ClientError>> + MaybeSend {
        async move {
            self.request_all(account_nfts_request(account, ledger))
                .await
        }
    }

    /// All objects of an account, following the marker.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// use xrpl_client::types::LedgerIndex;
    ///
    /// let checks = client
    ///     .account_objects_all("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", Some("check"), LedgerIndex::Validated)
    ///     .await?;
    /// println!("{} checks", checks.len());
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] (`actNotFound`) for an account that does
    /// not exist in that ledger, and the errors of [`Client::request_all`].
    fn account_objects_all(
        &self,
        account: &str,
        object_type: Option<&str>,
        ledger: LedgerIndex,
    ) -> impl Future<Output = Result<Vec<LedgerObject>, ClientError>> + MaybeSend {
        async move {
            self.request_all(account_objects_request(account, object_type, ledger))
                .await
        }
    }

    /// All transactions of an account in every validated ledger, newest
    /// first, following the marker. For a range of ledgers, pass
    /// [`Client::request_all`] an [`AccountTxRequest`] with
    /// `with_ledger_index_min` / `with_ledger_index_max`; for a long history,
    /// [`Client::pages`] reads it page by page.
    ///
    /// ```no_run
    /// # async fn run(client: impl xrpl_client::Client) -> Result<(), xrpl_client::ClientError> {
    /// for tx in client.account_tx_all("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe").await? {
    ///     println!("{:?}: {:?}", tx.hash(), tx.transaction_result());
    /// }
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// # Errors
    ///
    /// [`ClientError::RpcError`] when the server refuses the request
    /// (`actMalformed` for an address that is not valid), and the errors of
    /// [`Client::request_all`].
    fn account_tx_all(
        &self,
        account: &str,
    ) -> impl Future<Output = Result<Vec<TxResult>, ClientError>> + MaybeSend {
        async move {
            self.request_all(AccountTxRequest::new(account).with_limit(200u32))
                .await
        }
    }
}

impl<T: Transport + ?Sized> Client for T {}

fn account_lines_request(account: &str, ledger: LedgerIndex) -> AccountLinesRequest {
    AccountLinesRequest {
        ledger_index: ledger,
        limit: Some(400),
        ..AccountLinesRequest::new(account)
    }
}

fn account_offers_request(account: &str, ledger: LedgerIndex) -> AccountOffersRequest {
    AccountOffersRequest {
        ledger_index: ledger,
        limit: Some(400),
        ..AccountOffersRequest::new(account)
    }
}

fn account_nfts_request(account: &str, ledger: LedgerIndex) -> AccountNftsRequest {
    AccountNftsRequest {
        ledger_index: ledger,
        limit: Some(400),
        ..AccountNftsRequest::new(account)
    }
}

fn account_objects_request(
    account: &str,
    object_type: Option<&str>,
    ledger: LedgerIndex,
) -> AccountObjectsRequest {
    AccountObjectsRequest {
        object_type: object_type.map(Into::into),
        ledger_index: ledger,
        limit: Some(200),
        ..AccountObjectsRequest::new(account)
    }
}

/// Seconds between looks at a submitted transaction.
const POLL_SECS: u64 = 2;

/// Failed looks in a row before [`Client::submit_and_wait`] gives up with
/// [`ClientError::OutcomeUnknown`].
const MAX_POLL_FAILURES: u32 = 15;

/// What one look at a submitted transaction found.
enum Poll {
    /// In a validated ledger.
    Validated(Box<TxResult>),
    /// Not final yet; `found` if it is in a ledger not yet validated.
    Pending {
        /// In a ledger not validated yet.
        found: bool,
    },
    /// Its last ledger is validated and no ledger up to it holds it.
    Expired,
    /// Its last ledger is validated, but the server lacks ledgers it could be in.
    Unprovable,
}

/// One look at a submitted transaction (see [`Client::submit_and_wait`]).
async fn poll_outcome<C: Client + ?Sized>(
    client: &C,
    hash: &str,
    first_ledger: u32,
    last_ledger_sequence: u32,
) -> Result<Poll, ClientError> {
    // Read the validated index first: if it has reached the last ledger,
    // a miss below covers every ledger the transaction could be in.
    let validated = client.validated_ledger_index().await?;
    let lookup = TxRequest {
        // rippled searches at most 1,000 ledgers for `searched_all`; a
        // transaction found by its hash is returned wherever it is.
        min_ledger: Some(
            first_ledger
                .min(last_ledger_sequence)
                .max(last_ledger_sequence.saturating_sub(1000)),
        ),
        max_ledger: Some(last_ledger_sequence),
        ..TxRequest::new(hash)
    };
    match client.request(&lookup).await {
        Ok(result) if result.validated == Some(true) => Ok(Poll::Validated(Box::new(result))),
        Ok(_) => Ok(Poll::Pending { found: true }),
        Err(ClientError::RpcError {
            ref code,
            ref response,
            ..
        }) if code == "txnNotFound" => {
            if validated < last_ledger_sequence {
                Ok(Poll::Pending { found: false })
            } else if response.get("searched_all").and_then(Value::as_bool) == Some(true) {
                Ok(Poll::Expired)
            } else {
                Ok(Poll::Unprovable)
            }
        }
        Err(e) => Err(e),
    }
}

/// A preliminary result for a transaction the server neither applied, kept
/// nor relayed, which the same blob may pass when resubmitted.
fn is_dropped(engine_result: &str) -> bool {
    engine_result == "telINSUF_FEE_P" || engine_result.starts_with("telCAN_NOT_QUEUE")
}

/// Sort a submit's preliminary engine result: `tes` is Ok; `tem`, `tef` and
/// `tel` are [`ClientError::TransactionFailed`] except the load and queue
/// `tel`s, which with `ter` are [`ClientError::TransactionRetry`]; `tec` is
/// [`ClientError::TransactionClaimed`] (preliminary, no `result`). A code
/// with none of these prefixes is an unexpected response.
fn classify_submit(sr: SubmitResult) -> Result<SubmitResult, ClientError> {
    let r = sr.engine_result.as_str();
    if r.starts_with("tes") {
        Ok(sr)
    } else if r.starts_with("ter") || is_dropped(r) {
        Err(ClientError::TransactionRetry {
            engine_result: sr.engine_result,
        })
    } else if r.starts_with("tem") || r.starts_with("tef") || r.starts_with("tel") {
        Err(ClientError::TransactionFailed {
            engine_result: sr.engine_result,
            message: sr.engine_result_message,
        })
    } else if r.starts_with("tec") {
        Err(ClientError::TransactionClaimed {
            engine_result: sr.engine_result,
            result: None,
        })
    } else {
        Err(ClientError::UnexpectedResponse(format!(
            "engine result {r:?} is none of tes/tec/tem/tef/tel/ter"
        )))
    }
}

/// rippled's error, from the object that carries it (an HTTP response's
/// `result`, or a WebSocket message), with the whole object kept.
#[cfg(any(feature = "http", feature = "ws", test))]
pub(crate) fn rpc_error(obj: &Value) -> ClientError {
    let text = |k: &str| obj.get(k).and_then(Value::as_str).map(str::to_string);
    ClientError::RpcError {
        code: text("error").unwrap_or_else(|| "unknown".to_string()),
        message: text("error_message").unwrap_or_default(),
        response: Box::new(obj.clone()),
    }
}

/// A WebSocket response's `result`, or the error it carries (`rippled` puts
/// a WebSocket error's fields at the top of the message).
#[cfg(feature = "ws")]
pub(crate) fn ws_response(message: &Value) -> Result<Value, ClientError> {
    if message.get("status").and_then(Value::as_str) == Some("error")
        || message.get("error").is_some()
    {
        return Err(rpc_error(message));
    }
    message.get("result").cloned().ok_or_else(|| {
        ClientError::UnexpectedResponse("a response with neither a result nor an error".into())
    })
}

/// Platform-aware async sleep.
pub(crate) async fn sleep_secs(secs: u64) {
    sleep_for(std::time::Duration::from_secs(secs)).await;
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) async fn sleep_for(duration: std::time::Duration) {
    tokio::time::sleep(duration).await;
}

/// Wait `duration` with the JavaScript global's `setTimeout`, which a
/// browser window, a Web Worker, a Service Worker, Node.js and Cloudflare
/// Workers all have (`web_sys::window()` exists only in a window: a worker
/// waited forever). In a runtime without `setTimeout` it returns at once.
#[cfg(target_arch = "wasm32")]
pub(crate) async fn sleep_for(duration: std::time::Duration) {
    use wasm_bindgen::{JsCast, JsValue};
    let millis = i32::try_from(duration.as_millis()).unwrap_or(i32::MAX);
    let promise = js_sys::Promise::new(&mut |resolve, reject| {
        let global = js_sys::global();
        let set_timeout = js_sys::Reflect::get(&global, &JsValue::from_str("setTimeout"))
            .ok()
            .and_then(|f| f.dyn_into::<js_sys::Function>().ok());
        let started = set_timeout
            .map(|f| f.call2(&global, &resolve, &JsValue::from(millis)).is_ok())
            .unwrap_or(false);
        if !started {
            let _ = reject.call1(&JsValue::NULL, &JsValue::from_str("no setTimeout"));
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

/// The timer works outside a browser window: these run in Node.js, which,
/// like a Web Worker, has `setTimeout` but no `window`.
#[cfg(all(test, target_arch = "wasm32"))]
mod wasm_tests {
    use wasm_bindgen_test::wasm_bindgen_test;

    #[wasm_bindgen_test]
    async fn sleep_returns_without_a_window() {
        let has_window = js_sys::Reflect::has(&js_sys::global(), &"window".into()).unwrap_or(true);
        assert!(!has_window, "this test must run outside a browser window");
        let started = js_sys::Date::now();
        super::sleep_secs(1).await;
        let waited = js_sys::Date::now() - started;
        assert!((900.0..5_000.0).contains(&waited), "waited {waited} ms");
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use std::collections::{HashMap, VecDeque};
    use std::sync::Mutex;

    /// A transport that answers each method from a queue and records the calls.
    #[derive(Default)]
    struct Mock {
        calls: Mutex<Vec<(String, Value)>>,
        replies: Mutex<HashMap<String, VecDeque<Value>>>,
    }

    impl Mock {
        fn reply(self, method: &str, result: Value) -> Self {
            self.replies
                .lock()
                .unwrap()
                .entry(method.into())
                .or_default()
                .push_back(result);
            self
        }
        fn calls(&self) -> Vec<(String, Value)> {
            self.calls.lock().unwrap().clone()
        }
        /// Replace the queued `server_state` answers with one whose owner
        /// reserve is `drops`.
        fn with_reserve(self, drops: u64) -> Self {
            self.replies.lock().unwrap().remove("server_state");
            self.reply(
                "server_state",
                json!({"state": {"validated_ledger": {"reserve_inc": drops}}}),
            )
        }
    }

    impl Transport for Mock {
        fn send_raw<'a>(&'a self, method: &'a str, params: Value) -> TransportFuture<'a> {
            Box::pin(async move {
                self.calls.lock().unwrap().push((method.into(), params));
                let reply = self
                    .replies
                    .lock()
                    .unwrap()
                    .get_mut(method)
                    .and_then(VecDeque::pop_front);
                let reply = reply.ok_or_else(|| {
                    ClientError::UnexpectedResponse(format!("no reply for {method}"))
                })?;
                // A rippled error, as the HTTP transport reads one.
                if reply.get("status").and_then(Value::as_str) == Some("error") {
                    return Err(rpc_error(&reply));
                }
                Ok(reply)
            })
        }
    }

    #[test]
    fn requests_carry_the_params_the_methods_always_sent() {
        let p = |r: &dyn erased::Params| r.params();
        assert_eq!(
            p(&account_lines_request("rA", LedgerIndex::Validated)),
            json!({"account": "rA", "ledger_index": "validated", "limit": 400})
        );
        assert_eq!(
            p(&account_objects_request(
                "rA",
                Some("offer"),
                LedgerIndex::Index(7)
            )),
            json!({"account": "rA", "type": "offer", "ledger_index": 7, "limit": 200})
        );
        assert_eq!(
            p(&TxRequest::new("AB")),
            json!({"transaction": "AB", "binary": false})
        );
        assert_eq!(p(&FeeRequest {}), json!({}));
        assert_eq!(
            p(&AccountChannelsRequest {
                ledger_index: LedgerIndex::Current,
                ..AccountChannelsRequest::new("rA")
            }),
            json!({"account": "rA", "ledger_index": "current"})
        );
    }

    mod erased {
        pub trait Params {
            fn params(&self) -> serde_json::Value;
        }
        impl<R: super::Request> Params for R {
            fn params(&self) -> serde_json::Value {
                serde_json::to_value(self).unwrap()
            }
        }
    }

    #[tokio::test]
    async fn request_all_follows_the_marker_to_the_last_page() {
        let line = |c: &str| json!({"account": "rB", "balance": "1", "currency": c, "limit": "0", "limit_peer": "0"});
        let mock = Mock::default()
            .reply(
                "account_lines",
                json!({"account": "rA", "lines": [line("USD")], "marker": "M1", "ledger_index": 100}),
            )
            .reply(
                "account_lines",
                json!({"account": "rA", "lines": [line("EUR")]}),
            );
        let lines = mock
            .account_lines_all("rA", LedgerIndex::Validated)
            .await
            .unwrap();
        assert_eq!(
            lines
                .iter()
                .map(|l| l.currency.as_str())
                .collect::<Vec<_>>(),
            ["USD", "EUR"]
        );
        let calls = mock.calls();
        assert_eq!(calls[0].1.get("marker"), None);
        assert_eq!(calls[0].1["ledger_index"], "validated");
        assert_eq!(calls[1].1["marker"], "M1");
        // The second page is from the first page's ledger.
        assert_eq!(calls[1].1["ledger_index"], 100);
    }

    /// `pages` reads past `MAX_PAGES`, each page from the first one's
    /// ledger, and ends after the last.
    #[tokio::test]
    async fn pages_have_no_limit_and_stay_on_one_ledger() {
        use futures::StreamExt;
        let mut mock = Mock::default();
        let total = MAX_PAGES + 10;
        for n in 0..total {
            let mut page = json!({"account": "rA", "offers": [], "ledger_index": 100});
            if n + 1 < total {
                page["marker"] = json!(format!("M{n}"));
            }
            mock = mock.reply("account_offers", page);
        }
        let pages: Vec<_> = mock.pages(AccountOffersRequest::new("rA")).collect().await;
        assert_eq!(pages.len(), total);
        assert!(pages.iter().all(Result::is_ok));
        let calls = mock.calls();
        assert!(calls.iter().skip(1).all(|(_, p)| p["ledger_index"] == 100));
        assert_eq!(calls[total - 1].1["marker"], format!("M{}", total - 2));
    }

    #[tokio::test]
    async fn account_currencies_merges_rippled_3_5_pages() {
        // rippled 3.5.0: the first page on the validated ledger 100, a second
        // from the marker; a currency can repeat across pages.
        let mock = Mock::default()
            .reply(
                "account_currencies",
                json!({"receive_currencies": ["USD", "EUR"], "send_currencies": ["USD"],
                       "ledger_index": 100, "validated": true, "limit": 2, "marker": "M1"}),
            )
            .reply(
                "account_currencies",
                json!({"receive_currencies": ["EUR", "BTC"], "send_currencies": [],
                       "ledger_index": 100, "validated": true, "limit": 2}),
            );
        let all = mock
            .account_currencies("rA", LedgerIndex::Validated)
            .await
            .unwrap();
        assert_eq!(all.receive_currencies, ["BTC", "EUR", "USD"]);
        assert_eq!(all.send_currencies, ["USD"]);
        assert_eq!((all.marker, all.limit), (None, None));
        let calls = mock.calls();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].1["ledger_index"], "validated");
        assert_eq!(
            (&calls[1].1["ledger_index"], &calls[1].1["marker"]),
            (&json!(100), &json!("M1"))
        );
        // An older server: one page, as it answered.
        let one = Mock::default().reply(
            "account_currencies",
            json!({"receive_currencies": ["USD"], "send_currencies": ["USD"], "ledger_index": 7}),
        );
        let page = one
            .account_currencies("rA", LedgerIndex::Validated)
            .await
            .unwrap();
        assert_eq!(page.receive_currencies, ["USD"]);
        assert_eq!(one.calls().len(), 1);
    }

    #[tokio::test]
    async fn request_all_stops_at_max_pages() {
        let mut mock = Mock::default();
        for _ in 0..MAX_PAGES {
            mock = mock.reply(
                "account_offers",
                json!({"account": "rA", "offers": [], "marker": "M"}),
            );
        }
        let err = mock
            .account_offers_all("rA", LedgerIndex::Validated)
            .await
            .unwrap_err();
        assert!(
            matches!(err, ClientError::PaginationLimitReached(MAX_PAGES)),
            "{err}"
        );
    }

    #[tokio::test]
    async fn submit_sorts_engine_results() {
        let reply = |r: &str| json!({"engine_result": r, "engine_result_code": 0, "engine_result_message": "m", "tx_blob": "00"});
        let mock = Mock::default()
            .reply("submit", reply("tesSUCCESS"))
            .reply("submit", reply("temMALFORMED"))
            .reply("submit", reply("terQUEUED"))
            .reply("submit", reply("tecNO_DST"))
            .reply("submit", reply("telINSUF_FEE_P"))
            .reply("submit", reply("telCAN_NOT_QUEUE_FULL"))
            .reply("submit", reply("telBAD_PUBLIC_KEY"))
            .reply("submit", reply("xyzUNKNOWN"));
        assert!(mock.submit("00").await.is_ok());
        assert!(matches!(
            mock.submit("00").await,
            Err(ClientError::TransactionFailed { .. })
        ));
        assert!(matches!(
            mock.submit("00").await,
            Err(ClientError::TransactionRetry { .. })
        ));
        assert!(matches!(
            mock.submit("00").await,
            Err(ClientError::TransactionClaimed { .. })
        ));
        // A tel never reaches a ledger: load/queue ones retry, the rest fail.
        assert!(matches!(
            mock.submit("00").await,
            Err(ClientError::TransactionRetry { .. })
        ));
        assert!(matches!(
            mock.submit("00").await,
            Err(ClientError::TransactionRetry { .. })
        ));
        assert!(matches!(
            mock.submit("00").await,
            Err(ClientError::TransactionFailed { .. })
        ));
        // A result with none of the known prefixes is not success.
        assert!(matches!(
            mock.submit("00").await,
            Err(ClientError::UnexpectedResponse(_))
        ));
    }

    #[tokio::test]
    async fn autofill_numbers_and_prices_a_batch() {
        let (ra, rb, rc) = (
            "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
            "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
            "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1",
        );
        let mock = Mock::default()
            .reply("account_info", json!({"account_data": {"Account": ra, "Balance": "1", "Flags": 0, "OwnerCount": 0, "Sequence": 5}}))
            .reply("fee", json!({"drops": {"base_fee": "10", "median_fee": "10", "minimum_fee": "10", "open_ledger_fee": "12"}}))
            .reply("ledger_current", json!({"ledger_current_index": 100}))
            .reply("server_info", json!({"info": {"network_id": 1}}))
            .reply("account_info", json!({"account_data": {"Account": rb, "Balance": "1", "Flags": 0, "OwnerCount": 0, "Sequence": 9}}));
        let pay = |from: &str| json!({"RawTransaction": {"TransactionType": "Payment", "Account": from, "Destination": rc, "Amount": "1"}});
        let mut tx = json!({"TransactionType": "Batch", "Account": ra, "Flags": 0x0001_0000, "RawTransactions": [pay(ra), pay(rb), pay(ra)]});
        mock.autofill(&mut tx).await.unwrap();
        assert_eq!(tx["Sequence"], 5);
        let inner: Vec<&Value> = tx["RawTransactions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| &w["RawTransaction"])
            .collect();
        assert_eq!(
            (
                inner[0]["Sequence"].clone(),
                inner[1]["Sequence"].clone(),
                inner[2]["Sequence"].clone()
            ),
            (json!(6), json!(9), json!(7))
        );
        assert!(inner
            .iter()
            .all(|t| t["Fee"] == "0" && t["SigningPubKey"] == "" && t["Flags"] == 0x4000_0000));
        // 12 × (2 + 3 inner + 1 other signer)
        assert_eq!(tx["Fee"], "72");
    }

    /// A Batch sent with a Ticket uses no sequence of its account: its inner
    /// transactions start at the account's next sequence, not at 1.
    #[tokio::test]
    async fn a_ticketed_batch_numbers_its_inner_transactions_from_the_account() {
        let (ra, rc) = (
            "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
            "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1",
        );
        let mock = Mock::default()
            .reply("fee", json!({"drops": {"base_fee": "10", "median_fee": "10", "minimum_fee": "10", "open_ledger_fee": "12"}}))
            .reply("ledger_current", json!({"ledger_current_index": 100}))
            .reply("server_info", json!({"info": {"network_id": 1}}))
            .reply("account_info", json!({"account_data": {"Account": ra, "Balance": "1", "Flags": 0, "OwnerCount": 0, "Sequence": 5}}));
        let pay = json!({"RawTransaction": {"TransactionType": "Payment", "Account": ra, "Destination": rc, "Amount": "1"}});
        let mut tx = json!({"TransactionType": "Batch", "Account": ra, "Flags": 0x0001_0000,
            "TicketSequence": 7, "RawTransactions": [pay.clone(), pay]});
        mock.autofill(&mut tx).await.unwrap();
        assert_eq!(tx["Sequence"], 0);
        assert_eq!(tx["RawTransactions"][0]["RawTransaction"]["Sequence"], 5);
        assert_eq!(tx["RawTransactions"][1]["RawTransaction"]["Sequence"], 6);
    }

    /// The counterparty's signing rules come from the validated ledger's
    /// Under `ConfidentialTransferLattice` a Send, ConvertBack, Clawback
    /// and a MergeInbox with a proof cost 35 base fees, an IssuanceSet with a
    /// proof 10: autofill reads the Amendments entry for those, and only
    /// those, and prices them as the network will.
    #[cfg(feature = "lattice")]
    #[tokio::test]
    async fn autofill_prices_lattice_transactions_by_the_amendment() {
        use xrpl_core::hashes::amendment_id;
        let lattice = amendment_id("ConfidentialTransferLattice").to_string();
        let other = amendment_id("MultiSign").to_string();
        let entry =
            |ids: Value| json!({"node": {"LedgerEntryType": "Amendments", "Amendments": ids}});
        let fee = || json!({"drops": {"base_fee": "10", "median_fee": "10", "minimum_fee": "10", "open_ledger_fee": "10"}});
        let tx = |kind: &str| json!({"TransactionType": kind, "Account": "rA", "Sequence": 5, "LastLedgerSequence": 9, "NetworkID": 1});
        let with_proof = |kind: &str| {
            let mut t = tx(kind);
            t["ZKProof"] = json!("00");
            t
        };
        let fee_of = |amendments: Option<Value>, mut t: Value| async move {
            let mut m = Mock::default().reply("fee", fee());
            if let Some(reply) = amendments {
                m = m.reply("ledger_entry", reply);
            }
            m.autofill(&mut t).await.unwrap();
            let looked_up = m.calls().iter().any(|(method, _)| method == "ledger_entry");
            (t["Fee"].as_str().unwrap().to_string(), looked_up)
        };
        let on = || Some(entry(json!([other, lattice])));
        let off = || Some(entry(json!([other])));
        let none = || Some(json!({"status": "error", "error": "entryNotFound"}));
        for kind in [
            "ConfidentialMPTSend",
            "ConfidentialMPTConvertBack",
            "ConfidentialMPTClawback",
        ] {
            assert_eq!(fee_of(on(), tx(kind)).await, ("350".into(), true), "{kind}");
            assert_eq!(
                fee_of(off(), tx(kind)).await,
                ("100".into(), true),
                "{kind}"
            );
            assert_eq!(
                fee_of(none(), tx(kind)).await,
                ("100".into(), true),
                "{kind}"
            );
        }
        assert_eq!(
            fee_of(on(), with_proof("ConfidentialMPTMergeInbox")).await,
            ("350".into(), true)
        );
        assert_eq!(
            fee_of(on(), with_proof("MPTokenIssuanceSet")).await,
            ("100".into(), true)
        );
        assert_eq!(
            fee_of(off(), with_proof("MPTokenIssuanceSet")).await,
            ("10".into(), true)
        );
        // The same under either rule: no lookup.
        assert_eq!(
            fee_of(None, tx("ConfidentialMPTMergeInbox")).await,
            ("100".into(), false)
        );
        assert_eq!(
            fee_of(None, with_proof("ConfidentialMPTConvert")).await,
            ("100".into(), false)
        );
        assert_eq!(
            fee_of(None, tx("MPTokenIssuanceSet")).await,
            ("10".into(), false)
        );
        assert_eq!(fee_of(None, tx("Payment")).await, ("10".into(), false));
    }

    /// Amendments entry: fixCleanup3_4_0 listed, not listed, or no entry.
    #[tokio::test]
    async fn counterparty_signing_rules_read_the_amendments_entry() {
        use xrpl_core::hashes::amendment_id;
        use xrpl_core::transaction::loan::{SigningRules, FIX_CLEANUP_3_4_0};
        let fix = amendment_id(FIX_CLEANUP_3_4_0).to_string();
        let other = amendment_id("MultiSign").to_string();
        let entry =
            |ids: Value| json!({"node": {"LedgerEntryType": "Amendments", "Amendments": ids}});
        let mock = Mock::default()
            .reply("ledger_entry", entry(json!([other, fix.to_lowercase()])))
            .reply("ledger_entry", entry(json!([other])))
            .reply(
                "ledger_entry",
                json!({"node": {"LedgerEntryType": "Amendments", "Majorities": []}}),
            )
            .reply(
                "ledger_entry",
                json!({"status": "error", "error": "entryNotFound"}),
            )
            .reply("ledger_entry", entry(json!([7])))
            .reply(
                "ledger_entry",
                json!({"status": "error", "error": "noNetwork"}),
            );
        assert_eq!(
            mock.counterparty_signing_rules().await.unwrap(),
            SigningRules::Current
        );
        for _ in 0..3 {
            assert_eq!(
                mock.counterparty_signing_rules().await.unwrap(),
                SigningRules::BeforeFixCleanup3_4_0
            );
        }
        assert!(matches!(
            mock.counterparty_signing_rules().await,
            Err(ClientError::UnexpectedResponse(_))
        ));
        assert!(matches!(
            mock.counterparty_signing_rules().await,
            Err(ClientError::RpcError { code, .. }) if code == "noNetwork"
        ));
        let (method, params) = &mock.calls()[0];
        assert_eq!(method, "ledger_entry");
        assert_eq!(
            params["index"],
            xrpl_core::hashes::keylet::amendments().to_string()
        );
        assert_eq!(params["ledger_index"], "validated");
    }

    #[tokio::test]
    async fn autofill_fills_only_what_is_missing() {
        let mock = Mock::default()
            .reply("fee", json!({"drops": {"base_fee": "10", "median_fee": "10", "minimum_fee": "10", "open_ledger_fee": "12"}}))
            .reply("ledger_current", json!({"ledger_current_index": 100}))
            .reply("server_info", json!({"info": {"network_id": 1}}));
        let mut tx =
            json!({"TransactionType": "Payment", "Account": "rA", "Sequence": 5, "Fee": null});
        mock.autofill(&mut tx).await.unwrap();
        assert_eq!(tx["Sequence"], 5);
        assert_eq!(tx["Fee"], "12");
        assert_eq!(tx["LastLedgerSequence"], 120);
        // Mainnet (0), Testnet (1) and Devnet (2) refuse a NetworkID.
        assert!(tx.get("NetworkID").is_none());
        assert!(mock.calls().iter().all(|(m, _)| m != "account_info"));
    }

    /// The trait's futures stay Send for the real clients (tokio::spawn needs it).
    #[allow(dead_code)]
    #[cfg(all(feature = "http", feature = "ws"))]
    fn client_futures_are_send(
        http: &crate::XrplHttpClient,
        ws: &crate::XrplWsClient,
        tx: &mut Value,
    ) {
        fn send<T: Send>(_: T) {}
        send(http.account_info("rA", LedgerIndex::Current));
        send(http.account_lines_all("rA", LedgerIndex::Current));
        send(http.submit_and_wait("00"));
        send(ws.account_info("rA", LedgerIndex::Current));
        send(ws.account_tx_all("rA"));
        send(ws.autofill(tx));
    }

    /// A Payment signed with a public test seed, `LastLedgerSequence` 100,
    /// as a blob, and its ID.
    fn signed_payment(last_ledger: Option<u32>) -> (String, String) {
        use xrpl_core::crypto::{sign_transaction, Keypair, Seed};
        let keypair =
            Keypair::from_seed(&Seed::from_base58("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r").unwrap())
                .unwrap();
        let mut tx = json!({"TransactionType": "Payment", "Account": "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD",
            "Destination": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Amount": "1000000", "Fee": "12",
            "Sequence": 1});
        if let Some(l) = last_ledger {
            tx["LastLedgerSequence"] = json!(l);
        }
        let signed = sign_transaction(&tx, &keypair).unwrap();
        let blob = hex::encode_upper(xrpl_core::codec::encode_transaction_json(&signed).unwrap());
        let hash = xrpl_core::hashes::hash_signed_tx_blob(&blob)
            .unwrap()
            .to_string();
        (blob, hash)
    }

    /// An order book's two sides come from one ledger, asks lowest first
    /// and bids highest first, priced in the quote per base.
    #[tokio::test]
    async fn an_order_book_is_both_sides_of_one_ledger() {
        let usd =
            xrpl_core::types::Asset::token("USD", "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh").unwrap();
        let offer = |gets: Value, pays: Value| {
            json!({"Account": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", "Flags": 0, "Sequence": 1,
                "TakerGets": gets, "TakerPays": pays})
        };
        let usd_amount = |v: &str| json!({"currency": "USD", "issuer": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "value": v});
        let mock = Mock::default()
            .reply(
                "book_offers",
                json!({"ledger_index": 77, "validated": true, "offers": [
                    // Selling 10 XRP for 5 USD: 0.5 USD per XRP.
                    offer(json!("10000000"), usd_amount("5")),
                    offer(json!("10000000"), usd_amount("6")),
                ]}),
            )
            .reply(
                "book_offers",
                json!({"ledger_index": 77, "validated": true, "offers": [
                    // Paying 4.5 USD for 10 XRP: 0.45 USD per XRP.
                    offer(usd_amount("4.5"), json!("10000000")),
                ]}),
            );
        let book = mock
            .order_book(&xrpl_core::types::Asset::xrp(), &usd, 10)
            .await
            .unwrap();
        assert_eq!((book.asks.len(), book.bids.len()), (2, 1));
        assert_eq!(book.best_ask(), Some(0.5));
        assert_eq!(book.best_bid(), Some(0.45));
        assert!((book.spread().unwrap() - 0.05).abs() < 1e-12);
        assert!(book.validated);
        let calls = mock.calls();
        assert_eq!(calls[0].1["ledger_index"], "validated");
        assert_eq!(calls[0].1["taker_gets"], json!({"currency": "XRP"}));
        // Every request names the API version, whatever the transport.
        assert!(calls.iter().all(|(_, p)| p["api_version"] == API_VERSION));
        assert_eq!(calls[1].1["ledger_index"], 77);
        assert_eq!(calls[1].1["taker_pays"], json!({"currency": "XRP"}));
    }

    fn validated(mock: Mock, indexes: &[u32]) -> Mock {
        indexes.iter().fold(mock, |m, i| {
            m.reply("ledger", json!({"ledger_index": i, "validated": true}))
        })
    }
    fn submitted(r: &str) -> Value {
        // The server's word for the hash is never used: ours is computed.
        json!({"engine_result": r, "engine_result_code": 0, "engine_result_message": "m",
            "tx_json": {"hash": "NOT_THE_HASH"}})
    }
    fn found(validated: bool, result: &str) -> Value {
        json!({"validated": validated, "ledger_index": 95,
            "meta": {"TransactionResult": result, "TransactionIndex": 0, "AffectedNodes": []}})
    }
    fn not_found(searched_all: bool) -> Value {
        json!({"status": "error", "error": "txnNotFound", "error_message": "Transaction not found.",
            "searched_all": searched_all})
    }
    fn count(mock: &Mock, method: &str) -> usize {
        mock.calls().iter().filter(|(m, _)| m == method).count()
    }

    /// A preliminary tec is not the outcome: the validated result is.
    #[tokio::test(start_paused = true)]
    async fn submit_and_wait_takes_the_validated_result_not_the_preliminary_one() {
        let (blob, hash) = signed_payment(Some(100));
        let mock = validated(Mock::default(), &[90, 91])
            .reply("submit", submitted("tecPATH_DRY"))
            .reply("tx", found(true, "tesSUCCESS"));
        assert!(mock.submit_and_wait(&blob).await.is_ok());
        let lookup = &mock.calls().into_iter().find(|(m, _)| m == "tx").unwrap().1;
        assert_eq!(lookup["transaction"], hash.as_str());
        assert_eq!(
            (lookup["min_ledger"].clone(), lookup["max_ledger"].clone()),
            (json!(90), json!(100))
        );
    }

    /// terQUEUED is waited on, never resubmitted (a resubmit would answer tef).
    #[tokio::test(start_paused = true)]
    async fn a_queued_transaction_is_waited_on_not_resubmitted() {
        let (blob, _) = signed_payment(Some(100));
        let mock = validated(Mock::default(), &[90, 91, 92])
            .reply("submit", submitted("terQUEUED"))
            .reply("tx", not_found(false))
            .reply("tx", found(true, "tesSUCCESS"));
        assert!(mock.submit_and_wait(&blob).await.is_ok());
        assert_eq!(count(&mock, "submit"), 1);
    }

    /// A validated tec is an error that carries the validated transaction.
    #[tokio::test(start_paused = true)]
    async fn a_validated_tec_is_an_error_with_its_result() {
        let (blob, _) = signed_payment(Some(100));
        let mock = validated(Mock::default(), &[90, 91])
            .reply("submit", submitted("tesSUCCESS"))
            .reply("tx", found(true, "tecUNFUNDED_PAYMENT"));
        match mock.submit_and_wait(&blob).await {
            Err(ClientError::TransactionClaimed {
                engine_result,
                result: Some(result),
            }) => {
                assert_eq!(engine_result, "tecUNFUNDED_PAYMENT");
                assert_eq!(result.transaction_result(), Some("tecUNFUNDED_PAYMENT"));
            }
            other => panic!("{other:?}"),
        }
    }

    /// A transaction in the last ledger it allows is found, even though the
    /// network has moved past that ledger by the time it is looked up.
    #[tokio::test(start_paused = true)]
    async fn a_transaction_in_its_last_ledger_is_not_reported_expired() {
        let (blob, _) = signed_payment(Some(100));
        let mock = validated(Mock::default(), &[90, 101])
            .reply("submit", submitted("terQUEUED"))
            .reply("tx", found(true, "tesSUCCESS"));
        assert!(mock.submit_and_wait(&blob).await.is_ok());
    }

    /// Expired only when the last ledger is validated and the server searched
    /// every ledger up to it.
    #[tokio::test(start_paused = true)]
    async fn expired_needs_the_last_ledger_validated_and_searched() {
        let (blob, _) = signed_payment(Some(100));
        let mock = validated(Mock::default(), &[90, 99, 100])
            .reply("submit", submitted("tesSUCCESS"))
            .reply("tx", not_found(false))
            .reply("tx", not_found(true));
        assert!(matches!(
            mock.submit_and_wait(&blob).await,
            Err(ClientError::TransactionExpired(100))
        ));
        // A server missing some of those ledgers cannot prove it.
        let mock = validated(Mock::default(), &[90, 100])
            .reply("submit", submitted("tesSUCCESS"))
            .reply("tx", not_found(false));
        assert!(matches!(
            mock.submit_and_wait(&blob).await,
            Err(ClientError::OutcomeUnknown {
                last_ledger_sequence: 100,
                ..
            })
        ));
    }

    /// tem is final at once; a tef is final only for a transaction no ledger holds.
    #[tokio::test(start_paused = true)]
    async fn malformed_and_refused_transactions_fail_at_once() {
        let (blob, _) = signed_payment(Some(100));
        let mock = validated(Mock::default(), &[90]).reply("submit", submitted("temBAD_AMOUNT"));
        assert!(matches!(
            mock.submit_and_wait(&blob).await,
            Err(ClientError::TransactionFailed { .. })
        ));
        assert_eq!(count(&mock, "tx"), 0);

        let mock = validated(Mock::default(), &[90])
            .reply("submit", submitted("tefPAST_SEQ"))
            .reply("tx", not_found(false));
        assert!(matches!(
            mock.submit_and_wait(&blob).await,
            Err(ClientError::TransactionFailed { .. })
        ));
        // tefPAST_SEQ for a blob an earlier submit already put in a ledger.
        let mock = validated(Mock::default(), &[90, 91])
            .reply("submit", submitted("tefPAST_SEQ"))
            .reply("tx", found(true, "tesSUCCESS"))
            .reply("tx", found(true, "tesSUCCESS"));
        assert!(mock.submit_and_wait(&blob).await.is_ok());
    }

    /// A transaction the server dropped, or a submit whose answer was lost,
    /// is resubmitted as the same blob until it is found.
    #[tokio::test(start_paused = true)]
    async fn a_dropped_transaction_is_resubmitted_until_found() {
        let (blob, _) = signed_payment(Some(100));
        let mock = validated(Mock::default(), &[90, 91, 92])
            .reply("submit", submitted("telCAN_NOT_QUEUE_FULL"))
            .reply("submit", submitted("telCAN_NOT_QUEUE_FULL"))
            .reply("tx", not_found(false))
            .reply("tx", found(true, "tesSUCCESS"));
        assert!(mock.submit_and_wait(&blob).await.is_ok());
        assert_eq!(count(&mock, "submit"), 2);
        assert!(mock
            .calls()
            .iter()
            .filter(|(m, _)| m == "submit")
            .all(|(_, p)| p["tx_blob"] == blob.as_str()));

        // No answer to the submit at all (the mock has none): look it up.
        let mock = validated(Mock::default(), &[90, 91, 92])
            .reply("tx", not_found(false))
            .reply("tx", found(true, "tesSUCCESS"));
        assert!(mock.submit_and_wait(&blob).await.is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn submit_and_wait_needs_a_last_ledger_sequence() {
        let (blob, _) = signed_payment(None);
        let mock = Mock::default();
        assert!(matches!(
            mock.submit_and_wait(&blob).await,
            Err(ClientError::Core(_))
        ));
        assert!(mock.calls().is_empty(), "nothing may be sent");
    }

    /// The server's fee is capped, and a multi-signed transaction's fee
    /// counts its signers.
    #[tokio::test]
    async fn autofill_caps_the_fee_and_counts_signers() {
        let fee = |open: &str| {
            Mock::default()
                .reply("fee", json!({"drops": {"base_fee": "10", "median_fee": "10", "minimum_fee": "10", "open_ledger_fee": open}}))
                .reply("server_info", json!({"info": {"network_id": 1}}))
        };
        let tx = || json!({"TransactionType": "Payment", "Account": "rA", "Sequence": 5, "LastLedgerSequence": 9});
        let mut t = tx();
        assert!(matches!(
            fee("100000000000").autofill(&mut t).await,
            Err(ClientError::FeeTooHigh {
                fee_drops: 100_000_000_000,
                max_fee_drops: DEFAULT_MAX_FEE_DROPS
            })
        ));
        assert!(t.get("Fee").is_none(), "no fee is set above the cap");
        let mut t = tx();
        fee("2000000").autofill(&mut t).await.unwrap();
        assert_eq!(t["Fee"], "2000000");
        let mut t = tx();
        fee("12")
            .autofill_for_multisigning(&mut t, 3)
            .await
            .unwrap();
        assert_eq!(
            (t["Fee"].clone(), t["SigningPubKey"].clone()),
            (json!("48"), json!(""))
        );
        let mut t = tx();
        assert!(matches!(
            fee("12").autofill(&mut json!({"TransactionType": "Payment", "Account": "rA", "Sequence": 5, "LastLedgerSequence": 9, "Fee": null, "NetworkID": 1})).await,
            Ok(())
        ));
        assert!(fee("lots").autofill(&mut t).await.is_err());
    }

    /// Generic code over any `Client` can spawn its futures: each is `Send`.
    /// (A compile-time check: it fails to build if one is not.)
    #[allow(dead_code)]
    fn every_future_is_send<C: Client>(client: &C, tx: &mut Value) {
        fn send<T: Send>(_: T) {}
        send(client.raw_request("fee", json!({})));
        send(client.fee());
        send(client.account_info("rA", LedgerIndex::Validated));
        send(client.request(&FeeRequest {}));
        send(client.request_all(AccountLinesRequest::new("rA")));
        send(client.pages(AccountTxRequest::new("rA")));
        send(client.autofill(tx));
        send(client.submit_and_wait("00"));
        send(client.balances("rA", LedgerIndex::Validated));
        send(client.verified_ledger(LedgerIndex::Validated));
    }

    /// `Arc<dyn Transport>` is a client: a transport chosen at run time.
    #[tokio::test]
    async fn a_dyn_transport_is_a_client() {
        let mock = Mock::default().reply("ledger_current", json!({"ledger_current_index": 7}));
        let client: std::sync::Arc<dyn Transport> = std::sync::Arc::new(mock);
        assert_eq!(client.ledger_current().await.unwrap(), 7);
        let spawned = tokio::spawn({
            let client = client.clone();
            async move { client.max_fee_drops() }
        });
        assert_eq!(spawned.await.unwrap(), DEFAULT_MAX_FEE_DROPS);
    }

    /// `balances` reads XRP, trust lines and MPTs from the one ledger the
    /// first answer came from.
    #[tokio::test]
    async fn balances_are_read_from_one_ledger() {
        let issuance = "000004C463C52827307480341125DA0577DEFC38405B0E3E";
        let mock = Mock::default()
            .reply("account_info", json!({"account_data": {"Account": "rA", "Balance": "25000000", "Flags": 0, "OwnerCount": 2, "Sequence": 5}, "ledger_index": 100, "validated": true}))
            .reply("account_lines", json!({"account": "rA", "lines": [
                {"account": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", "balance": "-12.5", "currency": "USD", "limit": "0", "limit_peer": "100"}]}))
            .reply("account_objects", json!({"account": "rA", "account_objects": [
                {"LedgerEntryType": "MPToken", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "MPTokenIssuanceID": issuance, "MPTAmount": "750", "Flags": 0, "OwnerNode": "0", "PreviousTxnID": "0000000000000000000000000000000000000000000000000000000000000000", "PreviousTxnLgrSeq": 1, "index": "0000000000000000000000000000000000000000000000000000000000000000"}]}));
        let amounts = mock.balances("rA", LedgerIndex::Validated).await.unwrap();
        assert_eq!(
            amounts,
            vec![
                xrpl_core::types::Amount::xrp(25_000_000).unwrap(),
                xrpl_core::types::Amount::token(
                    "-12.5",
                    "USD",
                    "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe"
                )
                .unwrap(),
                xrpl_core::types::Amount::mpt(750, issuance).unwrap(),
            ]
        );
        for (method, params) in mock.calls().iter().skip(1) {
            assert_eq!(params["ledger_index"], 100, "{method}");
        }
    }

    /// The fee follows rippled 3.5.0's price for each type: one owner
    /// reserve for AccountDelete (scaled when the open ledger escalates),
    /// more base fees for an EscrowFinish with a fulfillment and for a
    /// Confidential MPT transaction. (AccountDelete was priced at one base
    /// fee, which rippled refuses: telCAN_NOT_QUEUE, which submit_and_wait
    /// took as dropped and resubmitted until the transaction expired.)
    #[tokio::test]
    async fn autofill_prices_each_type_as_rippled_does() {
        let mock = |open: &str| {
            Mock::default()
                .reply("fee", json!({"drops": {"base_fee": "10", "median_fee": "10", "minimum_fee": "10", "open_ledger_fee": open}}))
                .reply("server_state", json!({"state": {"validated_ledger": {"base_fee": 10, "reserve_base": 1_000_000, "reserve_inc": 200_000, "seq": 9}}}))
        };
        let tx = |kind: &str| json!({"TransactionType": kind, "Account": "rA", "Sequence": 5, "LastLedgerSequence": 9, "NetworkID": 1});
        let fee_of = |m: Mock, mut t: Value, signers: u32| async move {
            m.autofill_for_multisigning(&mut t, signers).await.unwrap();
            (
                t["Fee"].as_str().unwrap().to_string(),
                m.calls()
                    .into_iter()
                    .map(|(method, _)| method)
                    .collect::<Vec<_>>(),
            )
        };
        // One owner reserve, whoever signs.
        let (fee, calls) = fee_of(mock("10"), tx("AccountDelete"), 0).await;
        assert_eq!(fee, "200000");
        assert!(calls.contains(&"server_state".to_string()));
        assert_eq!(fee_of(mock("10"), tx("AMMCreate"), 3).await.0, "200000");
        // AlphaNet c755b98's QuantumRecover: one owner reserve too.
        assert_eq!(
            fee_of(mock("10"), tx("QuantumRecover"), 0).await.0,
            "200000"
        );
        // Its ConfidentialMPTMigrate: 35 base fees.
        assert_eq!(
            fee_of(mock("10"), tx("ConfidentialMPTMigrate"), 0).await.0,
            "350"
        );
        // An escalated open ledger (2.5 times the base fee) scales the reserve.
        assert_eq!(fee_of(mock("25"), tx("AccountDelete"), 0).await.0, "500000");
        // 100 bytes of fulfillment: 1 + 32 + 6 base fees.
        let mut escrow = tx("EscrowFinish");
        escrow["Fulfillment"] = json!("A0".repeat(100));
        let (fee, calls) = fee_of(mock("12"), escrow, 0).await;
        assert_eq!(fee, (12 * 39).to_string());
        assert!(
            !calls.contains(&"server_state".to_string()),
            "no reserve needed"
        );
        // With the `lattice` feature a Send's price depends on the
        // network's rules: here the network has no Amendments entry (off).
        let send_mock = mock("12");
        #[cfg(feature = "lattice")]
        let send_mock = send_mock.reply(
            "ledger_entry",
            json!({"status": "error", "error": "entryNotFound"}),
        );
        assert_eq!(
            fee_of(send_mock, tx("ConfidentialMPTSend"), 1).await.0,
            (12 * 11).to_string()
        );
        // An owner reserve above the cap is refused like any fee.
        let mut t = tx("AccountDelete");
        assert!(matches!(
            mock("10").with_reserve(5_000_000).autofill(&mut t).await,
            Err(ClientError::FeeTooHigh {
                fee_drops: 5_000_000,
                ..
            })
        ));
        // rippled 3.5.0's SmartEscrow: 10 base fees and 5 drops a byte of
        // Bytecode, the drops scaled as a base fee is (2.5 times at 25).
        let mut create = tx("EscrowCreate");
        create["Bytecode"] = json!("00".repeat(100));
        let (fee, calls) = fee_of(mock("25"), create, 0).await;
        assert_eq!(fee, (25 * 10 + 500 * 25 / 10).to_string());
        assert!(!calls.contains(&"server_state".to_string()));
        // Gas at the validated ledger's gas_price (millionths of a drop),
        // rounded up: 3,000,000 gas at 1,500 = 4,500 drops, scaled 2.5 times.
        let with_gas = |open: &str, gas_price: Option<u32>| {
            let mut ledger = json!({"base_fee": 10, "reserve_base": 1_000_000, "reserve_inc": 200_000, "seq": 9});
            if let Some(price) = gas_price {
                ledger["gas_price"] = json!(price);
            }
            Mock::default()
                .reply("fee", json!({"drops": {"base_fee": "10", "median_fee": "10", "minimum_fee": "10", "open_ledger_fee": open}}))
                .reply("server_state", json!({"state": {"validated_ledger": ledger}}))
        };
        let mut finish = tx("EscrowFinish");
        finish["Gas"] = json!(3_000_000);
        let (fee, calls) = fee_of(with_gas("25", Some(1_500)), finish.clone(), 0).await;
        assert_eq!(fee, (25 + 4_500 * 25 / 10).to_string());
        assert!(calls.contains(&"server_state".to_string()));
        // No gas price (SmartEscrow not enabled): refused, not underpriced.
        let mut t = finish.clone();
        let err = with_gas("10", None).autofill(&mut t).await.unwrap_err();
        assert!(matches!(err, ClientError::UnexpectedResponse(_)), "{err}");
        assert!(t.get("Fee").is_none());
    }

    /// A PQKeySet that publishes a key (XRPLF xrplf/quantum @683bd971f0,
    /// PQKeySet.cpp:46-61) pays base + base × 1314 / 10 at a 10-drop fee:
    /// 1324 drops; at an escalated open ledger the extra is scaled and
    /// rounded up. Deleting pays the base fee.
    #[tokio::test]
    async fn autofill_prices_a_pq_key_set_for_the_key_it_publishes() {
        let mock = |open: &str| {
            Mock::default().reply("fee", json!({"drops": {"base_fee": "10", "median_fee": "10", "minimum_fee": "10", "open_ledger_fee": open}}))
        };
        let publish = json!({"TransactionType": "PQKeySet", "Account": "rA", "Sequence": 5,
            "LastLedgerSequence": 9, "NetworkID": 1, "PQPublicKey": format!("F002{}", "AB".repeat(1312))});
        let mut t = publish.clone();
        mock("10").autofill(&mut t).await.unwrap();
        assert_eq!(t["Fee"], "1324");
        // 11 + ⌈11 × 1314 / 10⌉ = 11 + 1446.
        let mut t = publish.clone();
        mock("11").autofill(&mut t).await.unwrap();
        assert_eq!(t["Fee"], "1457");
        let mut delete = json!({"TransactionType": "PQKeySet", "Account": "rA", "Sequence": 5,
            "LastLedgerSequence": 9, "NetworkID": 1, "PQKeyID": "AB".repeat(20)});
        mock("10").autofill(&mut delete).await.unwrap();
        assert_eq!(delete["Fee"], "10");
    }

    /// On AlphaNet (`xrplf/alphanet-uov-falcon` @8b755aec22,
    /// PQKeySet.cpp:51-60) a publishing PQKeySet pays one drop per byte of
    /// its UOV key form on top of the base fee, and xrpld scales the whole
    /// fee by the load; on xrplf/uov @666fc1d9d2 (PublicKeySet.cpp:48-60) a
    /// PublicKeySet pays base × len / 10. The definitions active when
    /// autofill is called decide, wherever the future is polled.
    #[tokio::test]
    async fn autofill_prices_a_uov_key_set_by_the_active_profile() {
        use xrpl_core::codec::Definitions;
        let mock = |open: &str| {
            Mock::default().reply("fee", json!({"drops": {"base_fee": "10", "median_fee": "10", "minimum_fee": "10", "open_ledger_fee": open}}))
        };
        let form = format!("F001{}", "AB".repeat(46_591));
        let publish = json!({"TransactionType": "PQKeySet", "Account": "rA", "Sequence": 5,
            "LastLedgerSequence": 9, "NetworkID": 24100, "PQPublicKey": form});
        let (m10, m20, m11) = (mock("10"), mock("20"), mock("11"));
        // A 20-drop base fee, unloaded: AlphaNet's rule gives 20 + 46,593;
        // xrplf/quantum's would give 20 + 93,186.
        let fee20 = json!({"drops": {"base_fee": "20", "median_fee": "20", "minimum_fee": "20",
            "open_ledger_fee": "20"}});
        let base20 = Mock::default()
            .reply("fee", fee20.clone())
            .reply("fee", fee20);
        let mut t = publish.clone();
        let (m, tx) = (&base20, &mut t);
        let fill = Definitions::alphanet().scope(move || m.autofill(tx));
        fill.await.unwrap();
        assert_eq!(t["Fee"], (20 + 46_593).to_string());
        let mut t = publish.clone();
        t["NetworkID"] = json!(1);
        base20.autofill(&mut t).await.unwrap();
        assert_eq!(t["Fee"], (20 + 93_186).to_string());
        let mut t = publish.clone();
        let (m, tx) = (&m10, &mut t);
        let fill = Definitions::alphanet().scope(move || m.autofill(tx));
        fill.await.unwrap();
        assert_eq!(t["Fee"], "46603");
        // At twice the base fee: 20 + ⌈46,593 × 20 / 10⌉.
        let mut t = publish.clone();
        let (m, tx) = (&m20, &mut t);
        let fill = Definitions::alphanet().scope(move || m.autofill(tx));
        fill.await.unwrap();
        assert_eq!(t["Fee"], (20 + 93_186).to_string());
        // xrplf/uov: PublicKeySet with KeyForm; 11 + ⌈11 × 46,593 / 10⌉.
        let publish = json!({"TransactionType": "PublicKeySet", "Account": "rA", "Sequence": 5,
            "LastLedgerSequence": 9, "NetworkID": 1, "KeyForm": format!("F001{}", "AB".repeat(46_591))});
        let mut t = publish.clone();
        let (m, tx) = (&m11, &mut t);
        let fill = Definitions::uov_develop().scope(move || m.autofill(tx));
        fill.await.unwrap();
        assert_eq!(t["Fee"], (11 + 51_253).to_string());
        // Under the develop definitions a PublicKeySet is unknown: the base fee only.
        let mut t = publish.clone();
        mock("10").autofill(&mut t).await.unwrap();
        assert_eq!(t["Fee"], "10");
    }

    /// A `SetManifest` is filled in to its one canonical form: the fee at
    /// `base_fee` (not the open-ledger fee), the master account's sequence
    /// (0 when it has no account; always 0 on AlphaNet, without asking), no
    /// `LastLedgerSequence`, empty `SigningPubKey` and `TxnSignature`: exactly
    /// `SetManifest::envelope`.
    #[tokio::test]
    async fn autofill_fills_a_set_manifest_in_its_one_canonical_form() {
        use xrpl_core::codec::Definitions;
        use xrpl_core::crypto::{KeyType, Keypair, Seed};
        use xrpl_core::transaction::models::{SetManifest, SignedManifest, TxModel};
        let master = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Ed25519)).unwrap();
        let signing = Keypair::from_seed(&Seed::from_bytes([2; 16], KeyType::Secp256k1)).unwrap();
        let bytes = xrpl_core::manifest::sign_manifest(&master, &signing, 1, None).unwrap();
        let model = SetManifest::new(
            master.classic_address(),
            SignedManifest::from_bytes(&bytes).unwrap(),
        );
        let fee = json!({"drops": {"base_fee": "10", "median_fee": "5000", "minimum_fee": "10",
            "open_ledger_fee": "12"}});
        let info = |seq: u32| {
            json!({"account_data": {"Account": master.classic_address(), "Balance": "100000000",
                "Flags": 0, "OwnerCount": 0, "Sequence": seq}})
        };
        let mock = Mock::default()
            .reply("fee", fee.clone())
            .reply("account_info", info(7))
            .reply("server_info", json!({"info": {"network_id": 1}}));
        let mut tx = model.to_json().unwrap();
        mock.autofill(&mut tx).await.unwrap();
        let canonical = SetManifest::envelope(&bytes, 7, 1, 10).unwrap();
        assert_eq!(tx, canonical.to_json().unwrap());
        assert_eq!(tx["Fee"], (10 * (100 + 10 * bytes.len())).to_string());
        assert!(tx.get("LastLedgerSequence").is_none());
        assert_eq!(
            (tx["SigningPubKey"].clone(), tx["TxnSignature"].clone()),
            (json!(""), json!(""))
        );
        // The master key's account does not exist yet: Sequence 0.
        let mock = Mock::default()
            .reply("fee", fee.clone())
            .reply(
                "account_info",
                json!({"status": "error", "error": "actNotFound",
                "error_message": "Account not found."}),
            )
            .reply("server_info", json!({"info": {"network_id": 1}}));
        let mut tx = model.to_json().unwrap();
        mock.autofill(&mut tx).await.unwrap();
        assert_eq!(tx["Sequence"], 0);
        // AlphaNet: Sequence 0 without asking, and its NetworkID.
        let mock = Mock::default()
            .reply("fee", fee.clone())
            .reply("server_info", json!({"info": {"network_id": 24100}}));
        let mut tx = model.to_json().unwrap();
        let (m, t) = (&mock, &mut tx);
        Definitions::alphanet()
            .scope(move || m.autofill(t))
            .await
            .unwrap();
        assert_eq!(tx["Sequence"], 0);
        assert_eq!(tx["NetworkID"], 24100);
        assert_eq!(count(&mock, "account_info"), 0);
        // A SetManifest has no signers.
        let mut tx = model.to_json().unwrap();
        assert!(Mock::default()
            .autofill_for_multisigning(&mut tx, 1)
            .await
            .is_err());
        // The canonical fee is refused above the cap, as any fee.
        let mut tx = model.to_json().unwrap();
        let small = Mock::default()
            .reply(
                "fee",
                json!({"drops": {"base_fee": "1000000", "median_fee": "5000",
                "minimum_fee": "10", "open_ledger_fee": "12"}}),
            )
            .reply("account_info", info(7))
            .reply("server_info", json!({"info": {"network_id": 1}}));
        assert!(matches!(
            small.autofill(&mut tx).await,
            Err(ClientError::FeeTooHigh { .. })
        ));
    }

    /// A `SetManifest` has no `LastLedgerSequence`: `submit_and_wait` waits
    /// `LAST_LEDGER_OFFSET` ledgers and then says the outcome is unknown,
    /// never that it expired.
    #[tokio::test(start_paused = true)]
    async fn submit_and_wait_takes_a_set_manifest_without_a_last_ledger() {
        use xrpl_core::crypto::{KeyType, Keypair, Seed};
        use xrpl_core::transaction::models::{SetManifest, TxModel};
        let master = Keypair::from_seed(&Seed::from_bytes([1; 16], KeyType::Ed25519)).unwrap();
        let signing = Keypair::from_seed(&Seed::from_bytes([2; 16], KeyType::Secp256k1)).unwrap();
        let bytes = xrpl_core::manifest::sign_manifest(&master, &signing, 1, None).unwrap();
        let envelope = SetManifest::envelope(&bytes, 7, 1, 10)
            .unwrap()
            .to_json()
            .unwrap();
        let blob = hex::encode_upper(xrpl_core::codec::encode_transaction_json(&envelope).unwrap());
        // Validated: Ok.
        let mock = validated(Mock::default(), &[90, 91])
            .reply("submit", submitted("tesSUCCESS"))
            .reply("tx", found(true, "tesSUCCESS"));
        assert!(mock.submit_and_wait(&blob).await.is_ok());
        let lookup = &mock.calls().into_iter().find(|(m, _)| m == "tx").unwrap().1;
        assert_eq!(lookup["max_ledger"], 90 + LAST_LEDGER_OFFSET);
        // In no ledger up to the horizon: unknown, not expired.
        let mock = validated(Mock::default(), &[90, 90 + LAST_LEDGER_OFFSET])
            .reply("submit", submitted("tesSUCCESS"))
            .reply("tx", not_found(true));
        match mock.submit_and_wait(&blob).await {
            Err(ClientError::OutcomeUnknown { reason, .. }) => {
                assert!(reason.contains("no LastLedgerSequence"), "{reason}");
            }
            other => panic!("{other:?}"),
        }
        // Any other transaction still needs one.
        let (blob, _) = signed_payment(None);
        assert!(Mock::default().submit_and_wait(&blob).await.is_err());
    }

    /// The post-quantum calls of xrplf/quantum: ledger_entry with
    /// pq_public_key (the entry's ID) and manifest_entry, submit with a
    /// manifest; a missing PQPublicKey entry is None.
    #[cfg(feature = "pq")]
    #[tokio::test]
    async fn pq_public_key_manifest_entry_and_submit_manifest() {
        let key = vec![7u8; 1312];
        let key_id = xrpl_core::crypto::pq_key::key_id(&key).unwrap();
        let mock = Mock::default()
            .reply(
                "ledger_entry",
                json!({"index": "00", "node": {"LedgerEntryType": "PQPublicKey",
                "PQPublicKeyType": 2, "PQPublicKeyData": hex::encode_upper(&key),
                "Owner": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Flags": 0}}),
            )
            .reply(
                "ledger_entry",
                json!({"index": "00", "node": {"LedgerEntryType": "Manifest",
                "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Sequence": 1}}),
            )
            .reply(
                "submit",
                json!({"engine_result": "tesSUCCESS", "engine_result_code": 0,
                "engine_result_message": "The transaction was applied.",
                "tx_json": {"TransactionType": "SetManifest", "hash": "AB"}}),
            );
        let entry = mock
            .pq_public_key(&key_id, LedgerIndex::Current)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(entry.key_for(&key_id), Some(&key[..]));
        let manifest = mock
            .manifest_entry(&[2; 33], LedgerIndex::Validated)
            .await
            .unwrap();
        assert!(manifest.node.is_some());
        let submitted = mock.submit_manifest(&[0x24, 0, 0, 0, 1]).await.unwrap();
        assert_eq!(submitted.engine_result, "tesSUCCESS");
        let calls = mock.calls();
        assert_eq!(
            calls[0].1["pq_public_key"],
            xrpl_core::hashes::keylet::pq_public_key(&key_id).to_string()
        );
        assert_eq!(calls[0].1["ledger_index"], "current");
        assert_eq!(calls[1].1["manifest_entry"]["public_key"], "02".repeat(33));
        assert_eq!(calls[2].1["manifest"], "2400000001");
        // No entry: None, not an error.
        let none = Mock::default().reply(
            "ledger_entry",
            json!({"status": "error",
            "error": "entryNotFound", "error_code": 21, "error_message": "Entry not found."}),
        );
        assert_eq!(
            none.pq_public_key(&key_id, LedgerIndex::Current)
                .await
                .unwrap(),
            None
        );
    }

    /// A LoanSet is priced for its counterparty's signatures: the size of
    /// the counterparty's signer list (here the loan broker's owner's), or
    /// one when it has none.
    #[tokio::test]
    async fn autofill_prices_a_loan_set_for_its_counterparty() {
        let fee = json!({"drops": {"base_fee": "10", "median_fee": "10", "minimum_fee": "10", "open_ledger_fee": "10"}});
        let tx = json!({"TransactionType": "LoanSet", "Account": "rBorrower", "LoanBrokerID": "AB", "Sequence": 5, "LastLedgerSequence": 9, "NetworkID": 1});
        let mock = Mock::default()
            .reply("fee", fee.clone())
            .reply("ledger_entry", json!({"node": {"LedgerEntryType": "LoanBroker", "Owner": "rBroker"}}))
            .reply("account_info", json!({"account_data": {"Account": "rBroker", "signer_lists": [{"SignerEntries": [{}, {}, {}]}]}}));
        let mut t = tx.clone();
        mock.autofill(&mut t).await.unwrap();
        assert_eq!(t["Fee"], "40");
        let calls = mock.calls();
        let info = calls.iter().find(|(m, _)| m == "account_info").unwrap();
        assert_eq!(info.1["account"], "rBroker");
        // Named counterparty without a signer list (API version 2 shape): one signature.
        let mock = Mock::default().reply("fee", fee).reply(
            "account_info",
            json!({"account_data": {"Account": "rLender"}, "signer_lists": []}),
        );
        let mut t = tx;
        t["Counterparty"] = json!("rLender");
        mock.autofill(&mut t).await.unwrap();
        assert_eq!(t["Fee"], "20");
    }

    /// A batch's inner transactions are priced by their own type.
    #[tokio::test]
    async fn autofill_prices_a_batch_by_its_inner_types() {
        let ra = "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh";
        let mock = Mock::default()
            .reply("fee", json!({"drops": {"base_fee": "10", "median_fee": "10", "minimum_fee": "10", "open_ledger_fee": "10"}}))
            .reply("server_state", json!({"state": {"validated_ledger": {"reserve_inc": 200_000}}}));
        let inner = |kind: &str, seq: u32| json!({"RawTransaction": {"TransactionType": kind, "Account": ra, "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", "Amount": "1", "Sequence": seq}});
        let mut tx = json!({"TransactionType": "Batch", "Account": ra, "Flags": 0x0001_0000, "Sequence": 5, "LastLedgerSequence": 9, "NetworkID": 1,
            "RawTransactions": [inner("Payment", 6), inner("AccountDelete", 7)]});
        mock.autofill(&mut tx).await.unwrap();
        // 10 × (2 + 1 Payment) + one owner reserve.
        assert_eq!(tx["Fee"], "200030");
        // An inner EscrowFinish with Gas and no gas price: refused, and the
        // batch is left exactly as it was (no inner Sequence, no Fee).
        let mock = Mock::default()
            .reply("fee", json!({"drops": {"base_fee": "10", "median_fee": "10", "minimum_fee": "10", "open_ledger_fee": "10"}}))
            .reply("server_state", json!({"state": {"validated_ledger": {"reserve_inc": 200_000}}}))
            .reply("account_info", json!({"account_data": {"Account": ra, "Sequence": 6, "Balance": "1", "Flags": 0, "OwnerCount": 0}}));
        let gas = json!({"RawTransaction": {"TransactionType": "EscrowFinish", "Account": ra, "Owner": ra, "OfferSequence": 1, "Gas": 1000}});
        let mut tx = json!({"TransactionType": "Batch", "Account": ra, "Flags": 0x0001_0000, "LastLedgerSequence": 9, "NetworkID": 1,
            "RawTransactions": [gas.clone(), inner("Payment", 8)]});
        let before = tx.clone();
        assert!(mock.autofill(&mut tx).await.is_err());
        assert_eq!(tx, before);
    }

    /// A Ticket transaction's Sequence is 0; a network above 1024 gets its ID.
    #[tokio::test]
    async fn autofill_handles_tickets_and_network_ids() {
        let mock = Mock::default()
            .reply("ledger_current", json!({"ledger_current_index": 100}))
            .reply("server_info", json!({"info": {"network_id": 21338}}));
        let mut tx = json!({"TransactionType": "Payment", "Account": "rA", "TicketSequence": 7, "Fee": "12"});
        mock.autofill(&mut tx).await.unwrap();
        assert_eq!(
            (tx["Sequence"].clone(), tx["NetworkID"].clone()),
            (json!(0), json!(21338))
        );
        assert_eq!(count(&mock, "account_info"), 0);
    }

    /// A Batch's inner transactions get the network's ID wherever the outer
    /// one does (above 1024: xrpld preflights each inner transaction, and
    /// refuses one without it), and none at 1024 or below; an inner
    /// transaction's own `NetworkID` is kept.
    #[tokio::test]
    async fn autofill_gives_a_batch_s_inner_transactions_the_network_id() {
        let (ra, rc) = (
            "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
            "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1",
        );
        let pay = |seq: u32| json!({"RawTransaction": {"TransactionType": "Payment", "Account": ra, "Destination": rc, "Amount": "1", "Sequence": seq}});
        let batch = || {
            let mut own = pay(8);
            own["RawTransaction"]["NetworkID"] = json!(7);
            // (Not named `null`: inside json! that is the JSON literal.)
            let mut nulled = pay(7);
            nulled["RawTransaction"]["NetworkID"] = Value::Null;
            json!({"TransactionType": "Batch", "Account": ra, "Flags": 0x0001_0000, "Sequence": 5,
                "LastLedgerSequence": 9, "Fee": "40", "RawTransactions": [pay(6), nulled, own]})
        };
        let inner_ids = |tx: &Value| -> Vec<Value> {
            tx["RawTransactions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|w| {
                    w["RawTransaction"]
                        .get("NetworkID")
                        .cloned()
                        .unwrap_or(json!("absent"))
                })
                .collect()
        };
        // (network, the outer NetworkID and each inner one's after autofill)
        for (network, filled) in [
            (1025, Some(json!(1025))),
            (21338, Some(json!(21338))),
            (1024, None),
            (1, None),
            (0, None),
        ] {
            let mock =
                Mock::default().reply("server_info", json!({"info": {"network_id": network}}));
            let mut tx = batch();
            mock.autofill(&mut tx).await.unwrap();
            let absent = json!("absent");
            assert_eq!(
                tx.get("NetworkID").unwrap_or(&absent),
                filled.as_ref().unwrap_or(&absent),
                "{network}"
            );
            // Missing and null are filled above 1024 and left as they were
            // otherwise; the third one's own (wrong) NetworkID is kept: autofill
            // fills what is missing, it does not correct.
            let expected = match &filled {
                Some(id) => vec![id.clone(), id.clone(), json!(7)],
                None => vec![absent.clone(), Value::Null, json!(7)],
            };
            assert_eq!(inner_ids(&tx), expected, "{network}");
        }
        // The outer NetworkID already set: no server_info, and the inner
        // transactions follow it when it is above 1024 (a string too), with
        // autofill and with autofill_batch alone.
        for (outer, filled) in [
            (json!(24100), Some(json!(24100))),
            (json!("24100"), Some(json!("24100"))),
            (json!(1024), None),
        ] {
            let expected = match &filled {
                Some(id) => vec![id.clone(), id.clone(), json!(7)],
                None => vec![json!("absent"), Value::Null, json!(7)],
            };
            let mock = Mock::default();
            let mut tx = batch();
            tx["NetworkID"] = outer.clone();
            mock.autofill(&mut tx).await.unwrap();
            assert_eq!(inner_ids(&tx), expected, "{outer}");
            let mut tx = batch();
            tx["NetworkID"] = outer.clone();
            mock.autofill_batch(&mut tx, ra, None, 0).await.unwrap();
            assert_eq!(inner_ids(&tx), expected, "{outer}");
            assert!(mock.calls().is_empty(), "{:?}", mock.calls());
        }
    }

    /// A Testnet X-address in a transaction for a mainnet server is refused.
    #[tokio::test]
    async fn autofill_refuses_an_x_address_for_the_other_network() {
        let classic = "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe";
        let test_x = xrpl_core::address::classic_to_x_address(classic, Some(7), true).unwrap();
        let main_x = xrpl_core::address::classic_to_x_address(classic, Some(7), false).unwrap();
        let server =
            |id: u32| Mock::default().reply("server_info", json!({"info": {"network_id": id}}));
        let tx = |dest: &str| {
            json!({"TransactionType": "Payment", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
            "Destination": dest, "Amount": "1", "Fee": "12", "Sequence": 1, "LastLedgerSequence": 9})
        };
        assert!(server(0).autofill(&mut tx(&test_x)).await.is_err());
        assert!(server(1).autofill(&mut tx(&main_x)).await.is_err());
        assert!(server(0).autofill(&mut tx(&main_x)).await.is_ok());
        assert!(server(1).autofill(&mut tx(&test_x)).await.is_ok());
    }
}
