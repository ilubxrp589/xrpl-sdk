//! The client and SDK helpers end to end against a real `xrpld` of XRPLF's
//! post-quantum branches: a standalone server, started for the run and
//! stopped after it, on 127.0.0.1.
//!
//! Set `XRPL_PQ_XRPLD` to its admin RPC URL (`http://127.0.0.1:<port>`); without
//! it every test here passes at once, saying it was skipped. The server's own
//! `server_definitions` decide what runs: under the develop numbers
//! (`xrplf/quantum` @`683bd971f0`, and @`ab285170bf` with rippled 3.5.0
//! merged in) the ML-DSA-44 checks; under AlphaNet's
//! (`xrplf/alphanet-uov-falcon` @`8b755aec22`) the UOV, Falcon-512 (with the
//! `falcon` feature) and ML-DSA-44 checks. A check that needs an amendment the
//! server has not enabled (`WitnessSeparation`, `OnChainManifests`,
//! `Sponsor`, `BatchV1_1`) says so and is skipped; where the outcome depends
//! on `fixCleanup3_5_0` (an empty `SigningPubKey` beside the `Signers` of a
//! `BatchSigner` or a `SponsorSignature`) the test reads whether it is
//! enabled and expects that outcome.
//!
//! The tests share one ledger and its genesis account, so they run one at a
//! time (a lock), and a background task closes a ledger every 700 ms
//! (`ledger_accept`), as consensus would. Every transaction submitted goes
//! through a transport that keeps the server's answer; with
//! `XRPL_PQ_RECORD=<file>` each submission, its intent, the expected and the
//! actual outcome, and every `ledger_entry` answer read are appended to that
//! JSON file (the post-quantum lab's transaction log reads it).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use serde_json::{json, Map, Value};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use xrpl_sdk::models::{
    AccountSet, BatchFlags, LoanBrokerSet, LoanSet, Payment, SetManifest, SignedManifest,
    SignerEntry, SignerListSet, Tx, TxModel, VaultCreate, VaultDeposit,
};
use xrpl_sdk::requests::{
    LedgerEntryRequest, ManifestEntryRequest, PqPublicKeyRequest, Request, SubmitRequest,
};
use xrpl_sdk::wallet::{collect_signers, collect_signers_with_keys};
use xrpl_sdk::xrpl_core::address::{encode_key_token, KeyToken};
use xrpl_sdk::xrpl_core::codec::definitions::{PqResult, Profile};
use xrpl_sdk::xrpl_core::crypto::pq_key::{self, AccountReference, PqKeys};
use xrpl_sdk::xrpl_core::crypto::{
    sign_for_multisigning, sign_transaction, verify_transaction, verify_transaction_with_keys,
    Keypair, Seed, SignatureCheck, SigningKey,
};
use xrpl_sdk::xrpl_core::hashes::{keylet, transaction_id};
use xrpl_sdk::xrpl_core::ledger::{
    signatures_omitted, verify_ledger_response, witness_separated_blob,
};
use xrpl_sdk::xrpl_core::manifest;
use xrpl_sdk::xrpl_core::transaction::{pq_key_set, sponsor};
use xrpl_sdk::{
    batch, loan, Amount, Asset, Client, ClientError, CoreError, Definitions, KeyType, LedgerIndex,
    LedgerObject, Transport, TransportFuture, TxResult, Wallet, XrplHttpClient,
};

/// The standalone genesis account's seed (a public test vector).
const GENESIS_SEED: &str = "snoPBrXtMeMyMHUVTgbuqAfg1SUTb";
/// A funded account's XRP, in drops: enough for a UOV manifest's fee
/// (9,348,400 drops) and every reserve.
const FUNDING: u64 = 1_000_000_000;
const NOT_IN_LEDGER: &str = "not in a validated ledger";

/// The tests take turns: one ledger, one genesis account.
fn turn() -> &'static tokio::sync::Mutex<()> {
    static TURN: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
    TURN.get_or_init(|| tokio::sync::Mutex::new(()))
}

/// What the next submission is for, written into the record.
#[derive(Debug, Clone)]
struct Note {
    step: String,
    intent: String,
    signed_by: String,
    expected_prelim: String,
    expected_final: String,
}

/// One `submit` / `submit_multisigned` request and the server's answer.
#[derive(Debug, Clone)]
struct Submission {
    note: Option<Note>,
    method: String,
    params: Value,
    answer: Result<Value, String>,
    unix_time: u64,
}

/// The server, through a transport that keeps every submission.
#[derive(Clone)]
struct Node {
    http: XrplHttpClient,
    log: Arc<Mutex<Vec<Submission>>>,
    next: Arc<Mutex<Option<Note>>>,
}

impl Transport for Node {
    fn send_raw<'a>(&'a self, method: &'a str, params: Value) -> TransportFuture<'a> {
        Box::pin(async move {
            let answer = self.http.send_raw(method, params.clone()).await;
            if method == "submit" || method == "submit_multisigned" {
                let note = self.next.lock().unwrap().take();
                // An RPC error (`invalidTransaction`, …) is kept as xrpld sent it.
                let kept = match &answer {
                    Ok(answer) => Ok(answer.clone()),
                    Err(ClientError::RpcError { response, .. }) => Ok((**response).clone()),
                    Err(e) => Err(e.to_string()),
                };
                self.log.lock().unwrap().push(Submission {
                    note,
                    method: method.into(),
                    params,
                    answer: kept,
                    unix_time: now(),
                });
            }
            answer
        })
    }

    /// A UOV manifest's canonical fee is 9.3 XRP; a standalone ledger's XRP
    /// is the test's own.
    fn max_fee_drops(&self) -> u64 {
        100_000_000
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// One test's server, numbering and record.
struct Env {
    test: &'static str,
    url: String,
    node: Node,
    defs: Definitions,
    profile: Profile,
    base_fee: u64,
    network_id: u32,
    build_version: String,
    amendments_on: Vec<String>,
    genesis: Wallet,
    first_ledger: u32,
    entries: Vec<Value>,
    checks: Vec<Value>,
    pump: tokio::task::JoinHandle<()>,
    finished: bool,
    _turn: tokio::sync::MutexGuard<'static, ()>,
}

impl Env {
    /// The server `XRPL_PQ_XRPLD` names, or `None` (the test is skipped).
    async fn new(test: &'static str) -> Option<Env> {
        let Ok(url) = std::env::var("XRPL_PQ_XRPLD") else {
            eprintln!("{test}: skipped (set XRPL_PQ_XRPLD to a standalone xrpld's admin URL)");
            return None;
        };
        let turn = turn().lock().await;
        let node = Node {
            http: XrplHttpClient::new(&url).unwrap(),
            log: Arc::default(),
            next: Arc::default(),
        };
        // The server's own numbers: the client helper under test.
        let defs = node.codec_definitions().await.unwrap();
        let profile = defs.profile().expect("a server of a post-quantum branch");
        let fee = node.fee().await.unwrap();
        let base_fee = fee.drops.base_fee.parse().unwrap();
        let info = node.server_info().await.unwrap().info;
        let network_id = info.network_id.unwrap_or(0);
        let build_version = info.build_version.clone().unwrap_or_default();
        // The amendments the ledger has, by name (`feature`).
        let features = node.raw_request("feature", json!({})).await.unwrap();
        let features = features.get("features").unwrap_or(&features);
        let mut amendments_on: Vec<String> = features
            .as_object()
            .into_iter()
            .flat_map(Map::values)
            .filter(|f| f["enabled"] == true)
            .filter_map(|f| f["name"].as_str().map(str::to_string))
            .collect();
        amendments_on.sort();
        let first_ledger = node.validated_ledger_index().await.unwrap();
        let pump_client = XrplHttpClient::new(&url).unwrap();
        let pump = tokio::spawn(async move {
            loop {
                let _ = pump_client.raw_request("ledger_accept", json!({})).await;
                tokio::time::sleep(Duration::from_millis(700)).await;
            }
        });
        eprintln!("{test}: {profile:?} numbering, network {network_id}, base fee {base_fee}");
        Some(Env {
            test,
            url,
            node,
            defs,
            profile,
            base_fee,
            network_id,
            build_version,
            amendments_on,
            genesis: Wallet::from_seed(GENESIS_SEED).unwrap(),
            first_ledger,
            entries: Vec::new(),
            checks: Vec::new(),
            pump,
            finished: false,
            _turn: turn,
        })
    }

    fn alphanet(&self) -> bool {
        self.profile == Profile::AlphaNet
    }

    /// Whether the server's ledger has `name` enabled (`feature`).
    async fn enabled(&self, name: &str) -> bool {
        match self
            .node
            .raw_request("feature", json!({ "feature": name }))
            .await
        {
            Ok(answer) => answer
                .as_object()
                .into_iter()
                .flat_map(Map::values)
                .any(|f| f["enabled"] == true),
            Err(_) => false,
        }
    }

    /// The next submission's note.
    fn note(&self, step: &str, intent: &str, signed_by: &str, prelim: &str, final_result: &str) {
        *self.node.next.lock().unwrap() = Some(Note {
            step: step.into(),
            intent: intent.into(),
            signed_by: signed_by.into(),
            expected_prelim: prelim.into(),
            expected_final: final_result.into(),
        });
    }

    fn check(&mut self, what: &str, result: Value) {
        self.checks.push(json!({"check": what, "result": result}));
    }

    async fn autofill(&self, tx: &mut Value) -> Result<(), ClientError> {
        let c = &self.node;
        self.defs.scope(move || c.autofill(tx)).await
    }

    async fn autofill_multisigned(&self, tx: &mut Value, signers: u32) -> Result<(), ClientError> {
        let c = &self.node;
        self.defs
            .scope(move || c.autofill_for_multisigning(tx, signers))
            .await
    }

    async fn submit_and_wait(&self, blob: &str) -> Result<TxResult, ClientError> {
        let c = &self.node;
        self.defs.scope(move || c.submit_and_wait(blob)).await
    }

    /// `sign_and_submit` with the server's numbers: `tx` is a typed model
    /// (checked with `validate` first) or JSON.
    async fn sign_and_submit<T: xrpl_sdk::ToTxJson, K: xrpl_sdk::AsyncSigningKey + ?Sized>(
        &self,
        tx: &T,
        key: &K,
    ) -> Result<TxResult, ClientError> {
        let c = &self.node;
        self.defs
            .scope(move || xrpl_sdk::sign_and_submit(c, tx, key))
            .await
    }

    /// A signed transaction's blob, with the server's numbers.
    fn blob(&self, tx: &Value) -> String {
        hex::encode_upper(
            self.defs
                .scope(|| xrpl_sdk::encode_transaction_json(tx))
                .unwrap(),
        )
    }

    /// `submit` of `blob`, whatever the answer (not sorted into errors).
    async fn submit_raw(&self, blob: &str) -> Value {
        match self.node.request(&SubmitRequest::new(blob)).await {
            Ok(r) => json!({"engine_result": r.engine_result,
                "engine_result_message": r.engine_result_message}),
            Err(ClientError::RpcError { response, .. }) => *response,
            Err(e) => panic!("{e}"),
        }
    }

    /// Fund `address` from the genesis account.
    async fn fund(&self, address: &str, role: &str) {
        let pay = Payment::new(
            self.genesis.classic_address(),
            address,
            Amount::Xrp(FUNDING),
        );
        self.note(
            "fund",
            &format!("genesis funds {role} ({address})"),
            "our SDK sign_and_submit, the standalone genesis account (secp256k1)",
            "tesSUCCESS",
            "tesSUCCESS",
        );
        self.sign_and_submit(&pay, &self.genesis).await.unwrap();
    }

    async fn balance(&self, address: &str) -> u64 {
        let info = self
            .node
            .account_info(address, LedgerIndex::Validated)
            .await
            .unwrap();
        match info.account_data.balance {
            Amount::Xrp(drops) => drops,
            other => panic!("{other}"),
        }
    }

    /// The last blob submitted (by any path), decoded with the server's numbers.
    fn last_submitted(&self) -> Value {
        let log = self.node.log.lock().unwrap();
        let s = log.last().expect("a submission");
        let blob = s.params["tx_blob"]
            .as_str()
            .or_else(|| s.answer.as_ref().ok().and_then(|a| a["tx_blob"].as_str()))
            .expect("a blob");
        self.defs.decode(&hex::decode(blob).unwrap()).unwrap()
    }

    /// Wait until `hash` is in a validated ledger.
    async fn wait_validated(&self, hash: &str) -> TxResult {
        for _ in 0..40 {
            tokio::time::sleep(Duration::from_millis(500)).await;
            if let Ok(r) = self.node.tx(hash).await {
                if r.validated == Some(true) {
                    return r;
                }
            }
        }
        panic!("{hash} was not validated");
    }

    /// A ledger entry, by `request`: the server's answer is recorded as it
    /// came, then read as the typed `LedgerEntryResult` the client returns.
    async fn read_entry<R: Request<Response = xrpl_sdk::LedgerEntryResult>>(
        &mut self,
        form: &str,
        request: &R,
    ) -> Result<xrpl_sdk::LedgerEntryResult, ClientError> {
        let params = serde_json::to_value(request).unwrap();
        let raw = self.node.raw_request(R::METHOD, params.clone()).await;
        let kept = match &raw {
            Ok(answer) => answer.clone(),
            Err(ClientError::RpcError { code, message, .. }) => {
                json!({"error": code, "error_message": message})
            }
            Err(e) => json!({"error": e.to_string()}),
        };
        self.entries
            .push(json!({"test": self.test, "form": form, "request": params,
            "answer": kept}));
        raw.map(|answer| serde_json::from_value(answer).unwrap_or_else(|e| panic!("{form}: {e}")))
    }

    /// Read every submission's outcome and append the record.
    async fn finish(mut self) {
        let last = self.node.validated_ledger_index().await.unwrap();
        let rows = self.rows(last).await;
        self.write(rows);
        self.finished = true;
    }

    /// The record of submission `n`, as far as the submission itself says
    /// (no outcome yet).
    fn row_of(&self, n: usize, s: &Submission) -> Value {
        let answer = s.answer.clone().unwrap_or_else(|e| json!({ "error": e }));
        let (submitted_as, tool) = match s.method.as_str() {
            "submit_multisigned" => ("submit_multisigned", "our SDK"),
            _ if s.params.get("manifest").is_some() => (
                "submit {manifest}",
                "none on the envelope (xrpld builds SetManifest)",
            ),
            _ => ("submit (tx_blob)", "our SDK"),
        };
        let blob = s.params["tx_blob"]
            .as_str()
            .or_else(|| answer["tx_blob"].as_str())
            .unwrap_or_default()
            .to_uppercase();
        let (hash, tx_type) = match hex::decode(&blob) {
            Ok(bytes) if !bytes.is_empty() => (
                transaction_id(&bytes).to_string(),
                self.defs
                    .decode(&bytes)
                    .map(|t| t["TransactionType"].clone())
                    .unwrap_or(Value::Null),
            ),
            _ => (String::new(), Value::Null),
        };
        let text = |names: &[&str]| {
            names
                .iter()
                .find_map(|n| answer[*n].as_str().filter(|t| !t.is_empty()))
                .unwrap_or_default()
                .to_string()
        };
        let mut row = json!({
            "id": format!("{}-{}", self.test, n + 1), "test": self.test,
            "submitted_as": submitted_as, "signing_tool": tool, "hash": hash, "blob": blob,
            "tx_type": tx_type, "prelim": text(&["engine_result", "error"]),
            "prelim_detail": text(&["engine_result_message", "error_exception", "error_message"]),
            "unix_time": s.unix_time, "final": "", "validated": Value::Null,
        });
        match &s.note {
            Some(note) => {
                row["step"] = json!(note.step);
                row["intent"] = json!(note.intent);
                row["signed_by"] = json!(note.signed_by);
                row["expected_prelim"] = json!(note.expected_prelim);
                row["expected_final"] = json!(note.expected_final);
            }
            None => {
                row["step"] = json!("resend");
                row["intent"] = json!("submit_and_wait sent the same blob again");
            }
        }
        row
    }

    /// Every submission's record, with its outcome read back with `tx`.
    async fn rows(&self, last: u32) -> Vec<Value> {
        let log = self.node.log.lock().unwrap().clone();
        let mut rows = Vec::new();
        let mut seen = std::collections::BTreeMap::new();
        for (n, s) in log.iter().enumerate() {
            let mut row = self.row_of(n, s);
            let hash = row["hash"].as_str().unwrap_or_default().to_string();
            let earlier = seen.get(&hash).cloned();
            if let Some(earlier) = &earlier {
                // The ID's outcome is the earlier row's; this one is only its answer.
                row["note"] = json!(format!(
                    "byte-identical to {earlier}: the same transaction ID, whose outcome is that \
                     row's; this submission's answer is its own"
                ));
                row["final"] = json!("");
                row["validated"] = Value::Null;
                row["match"] = json!(false);
                rows.push(row);
                continue;
            }
            if !hash.is_empty() {
                seen.insert(
                    hash.clone(),
                    row["id"].as_str().unwrap_or_default().to_string(),
                );
            }
            let found = if hash.is_empty() {
                Err("no blob: nothing to look up".to_string())
            } else {
                self.node
                    .raw_request(
                        "tx",
                        json!({"transaction": hash, "min_ledger": self.first_ledger,
                            "max_ledger": last}),
                    )
                    .await
                    .map_err(|e| e.to_string())
            };
            match found {
                Ok(t) if t["validated"] == true => {
                    row["final"] = t["meta"]["TransactionResult"].clone();
                    row["validated"] = json!(true);
                    row["ledger_index"] = t["ledger_index"].clone();
                    row["close_time_iso"] = t["close_time_iso"].clone();
                    row["meta"] = t["meta"].clone();
                }
                // xrpld still knows a refused transaction from its cache, in no
                // ledger: `validated: false` and no ledger index.
                Ok(t) => {
                    row["final"] = json!(NOT_IN_LEDGER);
                    row["validated"] = json!(false);
                    row["tx_status"] = json!(format!(
                        "xrpld's `tx` knows it from its cache only: validated {}, ledger_index {}",
                        t["validated"], t["ledger_index"]
                    ));
                }
                Err(e) => {
                    row["final"] = json!(NOT_IN_LEDGER);
                    row["validated"] = json!(false);
                    row["tx_status"] = json!(e);
                }
            }
            let expected_prelim = row["expected_prelim"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            let expected_final = row["expected_final"]
                .as_str()
                .unwrap_or_default()
                .to_string();
            row["match"] = json!(
                s.note.is_some()
                    && (expected_prelim == "*" || row["prelim"] == expected_prelim.as_str())
                    && row["final"] == expected_final.as_str()
            );
            rows.push(row);
        }
        rows
    }

    fn write(&self, rows: Vec<Value>) {
        let Ok(path) = std::env::var("XRPL_PQ_RECORD") else {
            return;
        };
        let mut record: Value = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_else(|| {
                json!({"label": std::env::var("XRPL_PQ_LABEL").unwrap_or_default(),
                    "server": self.url, "build_version": self.build_version,
                    "amendments_on": self.amendments_on,
                    "numbering": format!("{:?}", self.profile), "network_id": self.network_id,
                    "base_fee": self.base_fee, "started_unix_time": now(),
                    "transactions": [], "ledger_entries": [], "checks": [], "tests": {}})
            });
        record["transactions"].as_array_mut().unwrap().extend(rows);
        record["ledger_entries"]
            .as_array_mut()
            .unwrap()
            .extend(self.entries.iter().cloned());
        record["checks"]
            .as_array_mut()
            .unwrap()
            .extend(self.checks.iter().map(|c| {
                let mut c = c.clone();
                c["test"] = json!(self.test);
                c
            }));
        record["tests"][self.test] = json!({"finished": !std::thread::panicking()});
        std::fs::write(&path, serde_json::to_string_pretty(&record).unwrap()).unwrap();
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        self.pump.abort();
        if !self.finished {
            // A test that stopped early still records what it sent; the
            // outcomes are not read back (`final` stays empty).
            let log = self.node.log.lock().unwrap().clone();
            let rows = log
                .iter()
                .enumerate()
                .map(|(n, s)| {
                    let mut row = self.row_of(n, s);
                    row["note"] = json!("the test stopped before the outcome was read back");
                    row
                })
                .collect();
            self.write(rows);
        }
    }
}

/// The ID of the transaction a `submit` answer names: API version 2 writes
/// `hash` beside `tx_json`, version 1 inside it.
fn submitted_hash(answer: &xrpl_sdk::SubmitResult) -> String {
    answer
        .hash
        .clone()
        .or_else(|| {
            answer
                .tx_json
                .as_ref()
                .and_then(|t| t["hash"].as_str().map(str::to_string))
        })
        .expect("the answer names the transaction")
}

/// A signing key of any kind, for a list of signers.
fn boxed(key: impl SigningKey + 'static) -> Box<dyn SigningKey> {
    Box::new(key)
}

fn keys(byte: u8, key_type: KeyType) -> Keypair {
    Keypair::from_seed(&Seed::from_bytes([byte; 16], key_type)).unwrap()
}

/// The key type a profile publishes in `PQPublicKey` entries.
fn published_type(profile: Profile) -> KeyType {
    match profile {
        Profile::Quantum => KeyType::Dilithium,
        _ => KeyType::Uov,
    }
}

/// Publish `keys`' public key with proof (a), the key signing by the
/// reference to itself (`AccountReference`), through `sign_and_submit`.
async fn publish(env: &Env, keys: &Keypair, step: &str) -> TxResult {
    // The typed model: sign_and_submit checks it (`validate`) under the
    // server's numbers before autofill prices it.
    let tx = xrpl_sdk::models::PQKeySet::publish_key(keys.classic_address(), keys.verifying_key())
        .unwrap();
    let reference = AccountReference::new(keys.clone()).unwrap();
    env.note(
        step,
        "PQKeySet proof (a): the account publishes its own key, signing by the F1 reference to it",
        "our SDK sign_and_submit with AccountReference (autofill prices it)",
        "tesSUCCESS",
        "tesSUCCESS",
    );
    env.sign_and_submit(&tx, &reference).await.unwrap()
}

/// `codec_definitions` and `Definitions::from_server_definitions` read the
/// server's numbers, checked against the hash it carries, and they agree
/// with the bundled numbering of the server's profile on every
/// post-quantum item; under the develop numbers, on every item the bundled
/// definitions (rippled 3.5.0's with the post-quantum ones) and the server
/// both have.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codec_definitions_are_the_servers_and_check_their_hash() {
    let Some(mut env) = Env::new("codec_definitions").await else {
        return;
    };
    let answer = env
        .node
        .raw_request("server_definitions", json!({}))
        .await
        .unwrap();
    let read = Definitions::from_server_definitions(&answer).unwrap();
    assert_eq!(read.hash(), env.defs.hash());
    assert!(env.defs.hash().is_some());
    // A cut answer does not hash to its hash.
    let mut cut = answer.clone();
    cut["TRANSACTION_TYPES"]
        .as_object_mut()
        .unwrap()
        .remove("Payment");
    assert!(Definitions::from_server_definitions(&cut).is_err());

    let bundled = env.profile.definitions();
    let names = env.profile.key_publishing();
    for tx in [names.transaction, "SetManifest"] {
        assert_eq!(
            env.defs.transaction_type_code(tx).unwrap(),
            bundled.transaction_type_code(tx).unwrap(),
            "{tx}"
        );
    }
    for entry in [names.entry, "Manifest"] {
        assert_eq!(
            env.defs.ledger_entry_type_code(entry).unwrap(),
            bundled.ledger_entry_type_code(entry).unwrap(),
            "{entry}"
        );
    }
    let mut fields = Vec::new();
    for name in [
        names.key_field,
        names.key_id_field,
        names.signature_field,
        names.entry_type_field,
        names.entry_data_field,
        "ManifestID",
        "Manifest",
    ] {
        let (server, ours) = (env.defs.field(name).unwrap(), bundled.field(name).unwrap());
        assert_eq!(
            (
                server.type_code,
                server.field_code,
                server.is_signing,
                server.is_vl_encoded
            ),
            (
                ours.type_code,
                ours.field_code,
                ours.is_signing,
                ours.is_vl_encoded
            ),
            "{name}"
        );
        fields.push(json!([
            name,
            server.type_code,
            server.field_code,
            server.is_signing
        ]));
    }
    let mut results = Vec::new();
    for result in PqResult::ALL {
        let Some(name) = result.name(env.profile) else {
            assert!(env
                .defs
                .transaction_result_code("terINSUF_RESERVE")
                .is_err());
            continue;
        };
        assert_eq!(
            env.defs.transaction_result_code(name).ok(),
            result.code(env.profile),
            "{name}"
        );
        results.push(json!([name, result.code(env.profile)]));
    }
    // Under the develop numbers, the bundled definitions (rippled 3.5.0's
    // and the post-quantum items) against the server's whole answer: every
    // item both have has the same number and flags.
    if env.profile == Profile::Quantum {
        let ours: Value =
            serde_json::from_str(xrpl_sdk::xrpl_core::codec::definitions::DEFINITIONS_JSON)
                .unwrap();
        let fields = |defs: &Value| -> std::collections::BTreeMap<String, Value> {
            defs["FIELDS"]
                .as_array()
                .unwrap()
                .iter()
                .map(|f| (f[0].as_str().unwrap().to_string(), f[1].clone()))
                .collect()
        };
        let mut sections = Vec::new();
        for section in [
            "TYPES",
            "TRANSACTION_TYPES",
            "LEDGER_ENTRY_TYPES",
            "TRANSACTION_RESULTS",
        ] {
            let entries = |defs: &Value| -> std::collections::BTreeMap<String, Value> {
                defs[section]
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            };
            sections.push((section, entries(&ours), entries(&answer)));
        }
        sections.push(("FIELDS", fields(&ours), fields(&answer)));
        let (mut same, mut differ, mut only_ours, mut only_server) =
            (0usize, Vec::new(), Vec::new(), Vec::new());
        for (section, a, b) in &sections {
            for (name, value) in a {
                match b.get(name) {
                    Some(v) if v == value => same += 1,
                    Some(v) => differ.push(json!([section, name, value, v])),
                    None => only_ours.push(json!([section, name])),
                }
            }
            only_server.extend(
                b.keys()
                    .filter(|k| !a.contains_key(*k))
                    .map(|k| json!([section, k])),
            );
        }
        env.check(
            "bundled develop definitions against the server's",
            json!({"same": same, "differ": differ, "only_bundled": only_ours,
                "only_server": only_server}),
        );
        assert!(differ.is_empty(), "{differ:?}");
    }
    let profile = format!("{:?}", env.profile);
    env.check(
        "codec_definitions",
        json!({"hash": env.defs.hash(), "profile": profile, "fields": fields, "results": results,
            "transaction": [names.transaction, env.defs.transaction_type_code(names.transaction).unwrap()],
            "set_manifest": env.defs.transaction_type_code("SetManifest").unwrap()}),
    );
    env.finish().await;
}

/// `autofill` prices a key-publishing `PQKeySet` by the server's profile
/// (base + ⌊base × 1314 / 10⌋ for an ML-DSA-44 key form under the develop
/// numbers, base + 46,593 for a UOV key form on AlphaNet), one drop less is
/// refused, and `submit_and_wait` applies both proofs, charging exactly the
/// fee. The typed model is what is built, and what the server's answer
/// parses back into.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn autofill_prices_a_pq_key_set_and_submit_and_wait_applies_it() {
    let Some(mut env) = Env::new("pq_key_set").await else {
        return;
    };
    let kind = published_type(env.profile);
    let owner = keys(0x11, kind);
    env.fund(
        &owner.classic_address(),
        "the account publishing its own key",
    )
    .await;
    let model = env
        .defs
        .scope(|| {
            xrpl_sdk::models::PQKeySet::publish_key(owner.classic_address(), owner.verifying_key())
        })
        .unwrap();
    env.defs.scope(|| model.validate()).unwrap();
    let mut tx = model.to_json().unwrap();
    env.autofill(&mut tx).await.unwrap();
    let form_len = if env.alphanet() { 46_593 } else { 1314 };
    let extra = env.profile.publication_fee_drops(env.base_fee, form_len);
    let fee = env.base_fee + extra;
    assert_eq!(tx["Fee"], fee.to_string(), "autofill's fee");
    assert_eq!(
        env.defs
            .scope(|| model.publication_fee_drops(env.base_fee))
            .unwrap(),
        extra
    );
    env.check(
        "autofill PQKeySet fee",
        json!({"fee": fee, "base": env.base_fee, "extra": extra}),
    );

    let mut under = tx.clone();
    under["Fee"] = json!((fee - 1).to_string());
    let signed = env
        .defs
        .scope(|| pq_key_set::sign_with_published_key(&under, &owner))
        .unwrap();
    env.note(
        "fee-1",
        "PQKeySet proof (a) at autofill's fee less one drop",
        "our SDK pq_key_set::sign_with_published_key",
        "telINSUF_FEE_P",
        NOT_IN_LEDGER,
    );
    let answer = env.submit_raw(&env.blob(&signed)).await;
    assert_eq!(answer["engine_result"], "telINSUF_FEE_P", "{answer}");

    let signed = env
        .defs
        .scope(|| pq_key_set::sign_with_published_key(&tx, &owner))
        .unwrap();
    env.defs
        .scope(|| pq_key_set::check_pq_key_set(&signed))
        .unwrap();
    let before = env.balance(&owner.classic_address()).await;
    env.note(
        "proof-a",
        "PQKeySet proof (a) at autofill's fee: the key signs by the F1 reference to itself",
        "our SDK pq_key_set::sign_with_published_key, submitted by submit_and_wait",
        "tesSUCCESS",
        "tesSUCCESS",
    );
    let result = env.submit_and_wait(&env.blob(&signed)).await.unwrap();
    assert_eq!(result.transaction_result(), Some("tesSUCCESS"));
    let after = env.balance(&owner.classic_address()).await;
    assert_eq!(before - after, fee, "charged exactly autofill's fee");
    let typed = Tx::from_value(strip_api_fields(result.tx_json.clone().unwrap())).unwrap();
    assert!(matches!(typed, Tx::PQKeySet(_)), "{typed:?}");

    // Proof (b): a secp256k1 account publishes another key with PQKeySignature.
    let sender = keys(0x12, KeyType::Secp256k1);
    let other = keys(0x13, kind);
    env.fund(&sender.classic_address(), "a secp256k1 account (proof (b))")
        .await;
    let mut tx = env
        .defs
        .scope(|| {
            xrpl_sdk::models::PQKeySet::publish_key(sender.classic_address(), other.verifying_key())
        })
        .unwrap()
        .to_json()
        .unwrap();
    env.autofill(&mut tx).await.unwrap();
    assert_eq!(tx["Fee"], fee.to_string());
    tx["SigningPubKey"] = json!(hex::encode_upper(sender.public_key()));
    let proven = env
        .defs
        .scope(|| pq_key_set::add_pq_key_signature(&tx, &other))
        .unwrap();
    let signed = env
        .defs
        .scope(|| sign_transaction(&proven, &sender))
        .unwrap();
    assert!(env.defs.scope(|| verify_transaction(&signed)).unwrap());
    env.note(
        "proof-b",
        "PQKeySet proof (b): a secp256k1 account publishes a post-quantum key with PQKeySignature",
        "our SDK pq_key_set::add_pq_key_signature, then sign_transaction (secp256k1)",
        "tesSUCCESS",
        "tesSUCCESS",
    );
    let result = env.submit_and_wait(&env.blob(&signed)).await.unwrap();
    assert_eq!(result.transaction_result(), Some("tesSUCCESS"));
    env.finish().await;
}

/// Drop the fields `xrpld` adds to a transaction's JSON in an answer.
fn strip_api_fields(mut tx: Value) -> Value {
    if let Some(obj) = tx.as_object_mut() {
        for k in [
            "ctid",
            "inLedger",
            "ledger_index",
            "meta",
            "validated",
            "date",
            "close_time_iso",
            "ledger_hash",
        ] {
            obj.remove(k);
        }
    }
    tx
}

/// `ledger_entry` finds a published key by every form the server takes, and
/// refuses the forms it does not (the forms differ by branch:
/// `LedgerEntry.cpp:631-637` at `683bd971f0` takes the entry's ID only;
/// `:357-378` at `8b755aec22` the key id, its address or its `F1`
/// reference, not the ID). Every answer is the typed `PQPublicKey`, whose
/// key the signature checks take.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ledger_entry_finds_a_published_key_by_every_form() {
    let Some(mut env) = Env::new("ledger_entry_pq_public_key").await else {
        return;
    };
    let owner = keys(0x21, published_type(env.profile));
    env.fund(
        &owner.classic_address(),
        "the account whose key is looked up",
    )
    .await;
    publish(&env, &owner, "publish").await;
    let key_id = pq_key::key_id(owner.verifying_key()).unwrap();
    let id = env.defs.scope(|| keylet::pq_public_key(&key_id));
    let address = xrpl_sdk::xrpl_core::address::encode_account_id(&key_id);
    let reference = pq_key::account_reference(&key_id);

    // The client's own helper, in the profile's form.
    let (c, k) = (&env.node, &key_id);
    let entry = env
        .defs
        .scope(move || c.pq_public_key(k, LedgerIndex::Validated))
        .await
        .unwrap()
        .expect("the published key's entry");
    assert_eq!(
        entry.verifying_key_for(&key_id).as_deref(),
        Some(owner.verifying_key())
    );

    let alphanet = env.alphanet();
    let forms: Vec<(&str, PqPublicKeyRequest, bool)> = env.defs.scope(|| {
        vec![
            (
                "pq_public_key: for_key_id (the profile's form)",
                PqPublicKeyRequest::for_key_id(&key_id),
                true,
            ),
            (
                "pq_public_key: the entry ID",
                PqPublicKeyRequest::for_entry_id(&id.to_string()),
                !alphanet,
            ),
            (
                "pq_public_key: the key id's address",
                PqPublicKeyRequest::for_address(&address),
                alphanet,
            ),
            (
                "pq_public_key: the F1 reference",
                PqPublicKeyRequest::for_reference(&reference),
                alphanet,
            ),
        ]
    });
    let mut seen = Vec::new();
    for (form, request, accepted) in forms {
        let answer = env
            .read_entry(form, &request.with_ledger_index(LedgerIndex::Validated))
            .await;
        match (answer, accepted) {
            (Ok(found), true) => {
                assert_eq!(found.index, id.to_string(), "{form}");
                let typed = match found.node {
                    Some(LedgerObject::PQPublicKey(typed)) => typed,
                    other => panic!("{form}: not a typed PQPublicKey: {other:?}"),
                };
                assert_eq!(typed.key_id().unwrap(), key_id, "{form}");
                assert_eq!(typed.owner.to_address(), owner.classic_address());
                assert_eq!(
                    typed
                        .to_entry()
                        .unwrap()
                        .verifying_key_for(&key_id)
                        .as_deref(),
                    Some(owner.verifying_key())
                );
                seen.push(json!([form, "found"]));
            }
            (Err(ClientError::RpcError { code, .. }), false) => {
                seen.push(json!([form, code]));
            }
            (other, accepted) => panic!("{form}: accepted {accepted}, got {other:?}"),
        }
    }
    // ledger_entry by index: every server.
    let found = env
        .read_entry(
            "index: the entry ID",
            &LedgerEntryRequest::new(id.to_string()),
        )
        .await
        .unwrap();
    assert!(matches!(found.node, Some(LedgerObject::PQPublicKey(_))));
    seen.push(json!(["index", "found"]));
    env.check("ledger_entry forms (PQPublicKey)", json!(seen));
    env.finish().await;
}

/// `submit_and_wait` (through `sign_and_submit`) applies a payment signed
/// by each post-quantum algorithm the server has: ML-DSA-44 with its whole
/// key and by reference (develop numbers), UOV by reference, Falcon-512
/// (with the `falcon` feature) and ML-DSA-44 with its whole key (AlphaNet).
/// Each blob it sent verifies with the SDK.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn submit_and_wait_applies_each_algorithm() {
    let Some(mut env) = Env::new("submit_and_wait").await else {
        return;
    };
    let destination = keys(0x31, KeyType::Ed25519);
    env.fund(&destination.classic_address(), "the payments' destination")
        .await;
    let mut done = Vec::new();
    let mut signers: Vec<(String, Box<dyn SigningKey>, String)> = Vec::new();

    let ml_dsa = keys(0x32, KeyType::Dilithium);
    signers.push((
        "ML-DSA-44, the whole key".into(),
        boxed(ml_dsa.clone()),
        ml_dsa.classic_address(),
    ));
    if env.alphanet() {
        let uov = keys(0x33, KeyType::Uov);
        env.fund(&uov.classic_address(), "a UOV account").await;
        publish(&env, &uov, "publish-uov").await;
        signers.push((
            "UOV, by its F1 reference".into(),
            boxed(uov.clone()),
            uov.classic_address(),
        ));
        #[cfg(feature = "falcon")]
        {
            let falcon = keys(0x34, KeyType::Falcon);
            signers.push((
                "Falcon-512".into(),
                boxed(falcon.clone()),
                falcon.classic_address(),
            ));
        }
    } else {
        let by_reference = keys(0x35, KeyType::Dilithium);
        env.fund(
            &by_reference.classic_address(),
            "an ML-DSA-44 account signing by reference",
        )
        .await;
        publish(&env, &by_reference, "publish-ml-dsa").await;
        let address = by_reference.classic_address();
        signers.push((
            "ML-DSA-44, by its F1 reference".into(),
            boxed(AccountReference::new(by_reference).unwrap()),
            address,
        ));
    }
    let mut held = vec![ml_dsa.verifying_key().to_vec()];
    for (what, key, address) in &signers {
        if !what.contains("F1") {
            env.fund(address, &format!("the {what} account")).await;
        }
        held.push(key.verifying_key().to_vec());
        let pay = Payment::new(
            address.as_str(),
            destination.classic_address(),
            Amount::Xrp(1_000_000),
        )
        .to_json()
        .unwrap();
        env.note(
            what,
            &format!("Payment of 1 XRP signed with {what}"),
            "our SDK sign_and_submit (autofill, sign, submit_and_wait)",
            "tesSUCCESS",
            "tesSUCCESS",
        );
        let result = env.sign_and_submit(&pay, &**key).await.unwrap();
        assert_eq!(result.transaction_result(), Some("tesSUCCESS"), "{what}");
        let sent = env.last_submitted();
        let check = env
            .defs
            .scope(|| verify_transaction_with_keys(&sent, &PqKeys::new(held.clone())))
            .unwrap();
        assert_eq!(check, SignatureCheck::Valid, "{what}");
        done.push(json!([
            what,
            result.ledger_index,
            sent["SigningPubKey"].as_str().map(|k| k.len() / 2)
        ]));
    }
    env.check("submit_and_wait per algorithm", json!(done));
    env.finish().await;
}

/// The multi-signing helpers with every key type the server takes:
/// `autofill_for_multisigning` prices the signers, each signs with
/// `Wallet::sign_for_multisigning` (or `sign_for_multisigning` with an
/// `AccountReference`), `collect_signers` refuses the signers by reference
/// it cannot check and `collect_signers_with_keys` checks them, and the
/// result is applied, through `submit_and_wait` and through
/// `submit_multisigned`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn multisigning_takes_every_key_type() {
    let Some(mut env) = Env::new("multisign").await else {
        return;
    };
    let account = keys(0x41, KeyType::Secp256k1);
    env.fund(
        &account.classic_address(),
        "the multi-signed account (secp256k1)",
    )
    .await;
    let destination = keys(0x42, KeyType::Ed25519);
    env.fund(&destination.classic_address(), "the payments' destination")
        .await;
    // The signers: (what, key that signs, its account).
    let mut members: Vec<(String, Box<dyn SigningKey>, String)> = vec![
        (
            "secp256k1".into(),
            boxed(keys(0x43, KeyType::Secp256k1)),
            keys(0x43, KeyType::Secp256k1).classic_address(),
        ),
        (
            "Ed25519".into(),
            boxed(keys(0x44, KeyType::Ed25519)),
            keys(0x44, KeyType::Ed25519).classic_address(),
        ),
        (
            "ML-DSA-44".into(),
            boxed(keys(0x45, KeyType::Dilithium)),
            keys(0x45, KeyType::Dilithium).classic_address(),
        ),
    ];
    let mut held: Vec<Vec<u8>> = Vec::new();
    if env.alphanet() {
        let uov = keys(0x46, KeyType::Uov);
        env.fund(&uov.classic_address(), "the UOV signer's account")
            .await;
        publish(&env, &uov, "publish-uov").await;
        held.push(uov.verifying_key().to_vec());
        members.push(("UOV (F1)".into(), boxed(uov.clone()), uov.classic_address()));
        #[cfg(feature = "falcon")]
        {
            let falcon = keys(0x47, KeyType::Falcon);
            members.push((
                "Falcon-512".into(),
                boxed(falcon.clone()),
                falcon.classic_address(),
            ));
        }
    } else {
        let ml_dsa = keys(0x48, KeyType::Dilithium);
        env.fund(
            &ml_dsa.classic_address(),
            "the ML-DSA-44 signer by reference's account",
        )
        .await;
        publish(&env, &ml_dsa, "publish-ml-dsa").await;
        held.push(ml_dsa.verifying_key().to_vec());
        let address = ml_dsa.classic_address();
        members.push((
            "ML-DSA-44 (F1)".into(),
            boxed(AccountReference::new(ml_dsa).unwrap()),
            address,
        ));
    }
    let n = u32::try_from(members.len()).unwrap();
    let entries: Vec<SignerEntry> = members
        .iter()
        .map(|(_, _, a)| SignerEntry::new(a.as_str(), 1))
        .collect();
    let list = SignerListSet::new(account.classic_address(), n)
        .with_signer_entries(entries)
        .to_json()
        .unwrap();
    env.note(
        "signer-list",
        &format!(
            "SignerListSet: {} signers, quorum {n}",
            members
                .iter()
                .map(|m| m.0.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        "our SDK sign_and_submit (secp256k1)",
        "tesSUCCESS",
        "tesSUCCESS",
    );
    env.sign_and_submit(&list, &account).await.unwrap();

    for (round, via) in ["submit_and_wait", "submit_multisigned"]
        .into_iter()
        .enumerate()
    {
        let mut tx = Payment::new(
            account.classic_address(),
            destination.classic_address(),
            Amount::Xrp(1_000_000 + u64::try_from(round).unwrap()),
        )
        .to_json()
        .unwrap();
        env.autofill_multisigned(&mut tx, n).await.unwrap();
        assert_eq!(tx["Fee"], (env.base_fee * (1 + u64::from(n))).to_string());
        let signatures: Vec<_> = members
            .iter()
            .map(|(_, key, address)| {
                env.defs
                    .scope(|| sign_for_multisigning(&tx, address, &**key))
                    .unwrap()
            })
            .collect();
        // A signer by reference: its key is not in the transaction.
        let refused = env
            .defs
            .scope(|| collect_signers(&mut tx.clone(), signatures.clone()));
        assert!(refused
            .unwrap_err()
            .to_string()
            .contains("collect_signers_with_keys"));
        env.defs
            .scope(|| collect_signers_with_keys(&mut tx, signatures, &PqKeys::new(held.clone())))
            .unwrap();
        let what = members
            .iter()
            .map(|m| m.0.as_str())
            .collect::<Vec<_>>()
            .join(" + ");
        env.note(
            via,
            &format!("multi-signed Payment ({what}), through {via}"),
            "our SDK sign_for_multisigning per signer, collect_signers_with_keys",
            "tesSUCCESS",
            "tesSUCCESS",
        );
        let result = if via == "submit_and_wait" {
            env.submit_and_wait(&env.blob(&tx)).await.unwrap()
        } else {
            let answer = env.node.submit_multisigned(&tx).await.unwrap();
            env.wait_validated(&submitted_hash(&answer)).await
        };
        assert_eq!(result.transaction_result(), Some("tesSUCCESS"), "{via}");
        let sent = env.last_submitted();
        assert_eq!(
            env.defs
                .scope(|| verify_transaction_with_keys(&sent, &PqKeys::new(held.clone())))
                .unwrap(),
            SignatureCheck::Valid
        );
        env.check(
            "multisign",
            json!({"via": via, "signers": what, "fee": tx["Fee"], "ledger": result.ledger_index}),
        );
    }
    env.finish().await;
}

/// The members of a signer list: each one's signing key and account.
type Members = Vec<(Box<dyn SigningKey>, String)>;

/// A `Batch` (all or nothing) in which `outer` pays `approver` `drops` and
/// `approver` pays half of it back, `approver` approving through its signer
/// list: each member signs with `batch::sign_batch_for`, and
/// `multisigned_batch_signer` and `add_batch_signers` put the signatures in.
/// Filled by `autofill` (sequences, last ledger, and the network's
/// `NetworkID` on the outer and the inner transactions above 1024) with the
/// fee `batch_fee` gives for one signature per member. Not yet signed by
/// `outer`.
async fn multisigned_batch(
    env: &Env,
    outer: &Keypair,
    approver: &str,
    members: &[(Box<dyn SigningKey>, String)],
    drops: u64,
) -> Value {
    let inner = |account: &str, destination: &str, amount: u64| {
        json!({"RawTransaction": {"TransactionType": "Payment", "Account": account,
            "Destination": destination, "Amount": amount.to_string()}})
    };
    let outer_address = outer.classic_address();
    let mut tx = json!({"TransactionType": "Batch", "Account": outer_address,
        "Flags": u32::from(BatchFlags::ALL_OR_NOTHING),
        "Fee": batch::batch_fee(env.base_fee, 2, members.len()).to_string(),
        "RawTransactions": [inner(&outer_address, approver, drops),
            inner(approver, &outer_address, drops / 2)]});
    env.autofill(&mut tx).await.unwrap();
    // autofill gives the inner transactions the network's ID where the outer
    // one gets it (xrpld preflights each of them), and none otherwise.
    let expected = network_id_expected(env);
    assert_eq!(network_id_of(&tx), expected);
    assert_eq!(inner_network_ids(&tx), vec![expected.clone(), expected]);
    let signatures = members
        .iter()
        .map(|(key, address)| {
            env.defs
                .scope(|| batch::sign_batch_for(&tx, approver, address, &**key))
                .unwrap()
        })
        .collect();
    let signer = batch::multisigned_batch_signer(approver, signatures).unwrap();
    // 0.9.0: a multi-signed BatchSigner has no SigningPubKey of its own.
    assert!(signer.signing_pub_key.is_none());
    batch::add_batch_signers(&mut tx, vec![signer]).unwrap();
    tx
}

/// A `Batch` that another account approves through its signer list, one
/// for each key type the server takes for the members: secp256k1, Ed25519,
/// ML-DSA-44 with its whole key and by its `F1` reference under the develop
/// numbers; secp256k1, Ed25519, ML-DSA-44, UOV by reference and Falcon-512
/// (with the `falcon` feature) under AlphaNet's. The SDK's multi-signed
/// `BatchSigner` has no `SigningPubKey` (0.9.0), so each is applied, with
/// `fixCleanup3_5_0` enabled or not. The form an SDK before 0.9 wrote, the
/// same `BatchSigner` with `SigningPubKey: ""` beside its `Signers`, is
/// refused with `temBAD_SIGNATURE` where `fixCleanup3_5_0` is enabled
/// (`preflightCheckSigningKeys`, `Transactor.cpp:127-140` at `ab285170bf`,
/// called for each `BatchSigner` by `Batch.cpp:573-575`), and then the same
/// batch as the SDK writes it is applied; where the amendment is not
/// enabled the old form is applied. Skipped without `BatchV1_1`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_batch_with_a_multisigned_batch_signer_is_applied() {
    let Some(mut env) = Env::new("batch_multisigned").await else {
        return;
    };
    if !env.enabled("BatchV1_1").await {
        eprintln!("batch_multisigned: skipped (BatchV1_1 is not enabled)");
        env.finish().await;
        return;
    }
    let fix = env.enabled("fixCleanup3_5_0").await;
    let outer = keys(0x80, KeyType::Secp256k1);
    env.fund(
        &outer.classic_address(),
        "the Batch's outer account (secp256k1)",
    )
    .await;
    let pair = |a: u8, b: u8, kind: KeyType| -> Members {
        [a, b]
            .into_iter()
            .map(|byte| (boxed(keys(byte, kind)), keys(byte, kind).classic_address()))
            .collect()
    };
    // (what, the two members: key that signs, its account)
    let mut kinds: Vec<(String, Members)> = vec![
        ("secp256k1".into(), pair(0x81, 0x82, KeyType::Secp256k1)),
        ("Ed25519".into(), pair(0x83, 0x84, KeyType::Ed25519)),
        (
            "ML-DSA-44, the whole key".into(),
            pair(0x85, 0x86, KeyType::Dilithium),
        ),
    ];
    let (by_reference, name) = if env.alphanet() {
        (KeyType::Uov, "UOV, by its F1 reference")
    } else {
        (KeyType::Dilithium, "ML-DSA-44, by its F1 reference")
    };
    let mut held: Vec<Vec<u8>> = Vec::new();
    let mut referenced = Vec::new();
    for byte in [0x87u8, 0x88] {
        let member = keys(byte, by_reference);
        env.fund(
            &member.classic_address(),
            &format!("a member signing {name}"),
        )
        .await;
        publish(&env, &member, "publish").await;
        held.push(member.verifying_key().to_vec());
        let address = member.classic_address();
        referenced.push((boxed(AccountReference::new(member).unwrap()), address));
    }
    kinds.push((name.into(), referenced));
    #[cfg(feature = "falcon")]
    {
        if env.alphanet() {
            kinds.push(("Falcon-512".into(), pair(0x89, 0x8A, KeyType::Falcon)));
        }
    }
    let lookup = PqKeys::new(held.clone());

    let mut approvers = Vec::new();
    let mut done = Vec::new();
    for (i, (what, members)) in kinds.iter().enumerate() {
        let approver = keys(0x90 + u8::try_from(i).unwrap(), KeyType::Secp256k1);
        let address = approver.classic_address();
        env.fund(
            &address,
            &format!("the account approving through its signer list ({what} members)"),
        )
        .await;
        let list = SignerListSet::new(address.as_str(), 2)
            .with_signer_entries(
                members
                    .iter()
                    .map(|(_, a)| SignerEntry::new(a.as_str(), 1))
                    .collect::<Vec<_>>(),
            )
            .to_json()
            .unwrap();
        env.note(
            "signer-list",
            &format!("SignerListSet: two {what} members, quorum 2"),
            "our SDK sign_and_submit (secp256k1)",
            "tesSUCCESS",
            "tesSUCCESS",
        );
        env.sign_and_submit(&list, &approver).await.unwrap();

        let tx = multisigned_batch(&env, &outer, &address, members, 2_000_000).await;
        let signed = env.defs.scope(|| sign_transaction(&tx, &outer)).unwrap();
        assert!(signed["BatchSigners"][0]["BatchSigner"]
            .get("SigningPubKey")
            .is_none());
        assert_eq!(
            env.defs
                .scope(|| verify_transaction_with_keys(&signed, &lookup))
                .unwrap(),
            SignatureCheck::Valid
        );
        env.note(
            what,
            &format!(
                "Batch (all or nothing): the outer account and the approving account pay each \
                 other; the approver's BatchSigner is multi-signed by two {what} members, with no \
                 SigningPubKey of its own"
            ),
            "our SDK batch::sign_batch_for per member, multisigned_batch_signer, \
             add_batch_signers; the outer account sign_transaction (secp256k1)",
            "tesSUCCESS",
            "tesSUCCESS",
        );
        let result = env.submit_and_wait(&env.blob(&signed)).await.unwrap();
        assert_eq!(result.transaction_result(), Some("tesSUCCESS"), "{what}");
        done.push(json!({"members": what, "fee": signed["Fee"],
            "nested_signers": members.len(), "ledger": result.ledger_index,
            "batch_signer_has_signing_pub_key": false}));
        approvers.push(address);
    }
    env.check(
        "Batch with a multi-signed BatchSigner, per key type",
        json!(done),
    );

    // The form an SDK before 0.9 wrote, built by hand from the SDK's own
    // BatchSigner: an empty SigningPubKey beside the Signers.
    let (what, members) = &kinds[0];
    let new_form = multisigned_batch(&env, &outer, &approvers[0], members, 3_000_000).await;
    let mut old_form = new_form.clone();
    old_form["BatchSigners"][0]["BatchSigner"]["SigningPubKey"] = json!("");
    // The SDK's offline check applies no amendment rules: it takes both.
    assert!(env
        .defs
        .scope(|| batch::verify_batch_signers(&old_form))
        .unwrap());
    let old_signed = env
        .defs
        .scope(|| sign_transaction(&old_form, &outer))
        .unwrap();
    let intent = format!(
        "the same kind of Batch in the form an SDK before 0.9 wrote: the multi-signed \
         BatchSigner ({what} members) carries SigningPubKey \"\" beside its Signers"
    );
    let signed_by = "our SDK (the members' and the outer account's signatures); the empty \
                     SigningPubKey put into the BatchSigner by hand";
    let outcome = if fix {
        env.note(
            "old-form",
            &intent,
            signed_by,
            "temBAD_SIGNATURE",
            NOT_IN_LEDGER,
        );
        let answer = env.submit_raw(&env.blob(&old_signed)).await;
        assert_eq!(answer["engine_result"], "temBAD_SIGNATURE", "{answer}");
        // The same batch (the same inner transactions and signatures) as the
        // SDK writes it.
        let signed = env
            .defs
            .scope(|| sign_transaction(&new_form, &outer))
            .unwrap();
        env.note(
            "new-form",
            "the same Batch as the SDK writes it: the BatchSigner without SigningPubKey",
            "our SDK batch::sign_batch_for per member, multisigned_batch_signer, \
             add_batch_signers; the outer account sign_transaction (secp256k1)",
            "tesSUCCESS",
            "tesSUCCESS",
        );
        let result = env.submit_and_wait(&env.blob(&signed)).await.unwrap();
        assert_eq!(result.transaction_result(), Some("tesSUCCESS"));
        json!({"fixCleanup3_5_0": true, "old_form": answer["engine_result"].clone(),
            "new_form": "tesSUCCESS", "new_form_ledger": result.ledger_index})
    } else {
        env.note("old-form", &intent, signed_by, "tesSUCCESS", "tesSUCCESS");
        let result = env.submit_and_wait(&env.blob(&old_signed)).await.unwrap();
        assert_eq!(result.transaction_result(), Some("tesSUCCESS"));
        json!({"fixCleanup3_5_0": false, "old_form": "tesSUCCESS",
            "old_form_ledger": result.ledger_index})
    };
    env.check("the old BatchSigner form (empty SigningPubKey)", outcome);
    env.finish().await;
}

/// A transaction's `NetworkID`, or `"absent"`.
fn network_id_of(tx: &Value) -> Value {
    tx.get("NetworkID").cloned().unwrap_or(json!("absent"))
}

/// Each inner transaction's `NetworkID`, or `"absent"`.
fn inner_network_ids(tx: &Value) -> Vec<Value> {
    tx["RawTransactions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| network_id_of(&w["RawTransaction"]))
        .collect()
}

/// The `NetworkID` every transaction on the server's network must carry:
/// its ID above 1024, none at 1024 or below (`preflight0`,
/// `Transactor.cpp:77-99` at `ab285170bf` and `8b755aec22`).
fn network_id_expected(env: &Env) -> Value {
    if env.network_id > 1024 {
        json!(env.network_id)
    } else {
        json!("absent")
    }
}

/// A `Batch` (all or nothing) in which `outer` pays `other` `drops` and
/// `other` pays half of it back, filled by `autofill` (sequences, fee, last
/// ledger, `NetworkID`). Not yet signed.
async fn network_batch(env: &Env, outer: &Keypair, other: &Keypair, drops: u64) -> Value {
    let (a, b) = (outer.classic_address(), other.classic_address());
    let inner = |from: &str, to: &str, amount: u64| {
        json!({"RawTransaction": {"TransactionType": "Payment", "Account": from,
            "Destination": to, "Amount": amount.to_string()}})
    };
    let mut tx = json!({"TransactionType": "Batch", "Account": a,
        "Flags": u32::from(BatchFlags::ALL_OR_NOTHING),
        "RawTransactions": [inner(&a, &b, drops), inner(&b, &a, drops / 2)]});
    env.autofill(&mut tx).await.unwrap();
    tx
}

/// `tx` with `other`'s `BatchSigner` (`batch::sign_batch`) and `outer`'s
/// signature.
fn sign_network_batch(env: &Env, tx: &Value, outer: &Keypair, other: &Keypair) -> Value {
    let mut tx = tx.clone();
    let signer = env.defs.scope(|| batch::sign_batch(&tx, other)).unwrap();
    batch::add_batch_signers(&mut tx, vec![signer]).unwrap();
    env.defs.scope(|| sign_transaction(&tx, outer)).unwrap()
}

/// `autofill` gives a `Batch`'s inner transactions the network's `NetworkID`
/// where the outer one needs it (a network whose ID is above 1024) and none
/// where it must have none, because `xrpld` checks each inner transaction
/// as a transaction of its own: `Batch::preflight` runs `preflight` on each
/// (`Batch.cpp:454-463` at `ab285170bf`, `:400-409` at `8b755aec22`), whose
/// `preflight0` applies the network rule (`Transactor.cpp:77-99` in both),
/// and any refusal there refuses the batch with `temINVALID_INNER_BATCH`.
/// Above 1024: the batch autofill filled is applied; the same kind of batch
/// with the inner transactions' `NetworkID` taken out
/// (`telREQUIRES_NETWORK_ID` inside), or set to another network's
/// (`telWRONG_NETWORK` inside), is refused. At 1024 or below: the batch
/// autofill filled (no `NetworkID` anywhere) is applied; one whose inner
/// transactions carry the network's own ID
/// (`telNETWORK_ID_MAKES_TX_NON_CANONICAL` inside) is refused. Skipped
/// without `BatchV1_1`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_batch_s_inner_transactions_carry_the_network_id() {
    let Some(mut env) = Env::new("batch_network_id").await else {
        return;
    };
    if !env.enabled("BatchV1_1").await {
        eprintln!("batch_network_id: skipped (BatchV1_1 is not enabled)");
        env.finish().await;
        return;
    }
    let id = env.network_id;
    let needs = id > 1024;
    let outer = keys(0xA0, KeyType::Secp256k1);
    let other = keys(0xA1, KeyType::Secp256k1);
    env.fund(
        &outer.classic_address(),
        "the Batch's outer account (secp256k1)",
    )
    .await;
    env.fund(
        &other.classic_address(),
        "the other account of the Batch, which approves it with a BatchSigner (secp256k1)",
    )
    .await;

    let filled = network_batch(&env, &outer, &other, 2_000_000).await;
    let expected = network_id_expected(&env);
    assert_eq!(network_id_of(&filled), expected);
    assert_eq!(
        inner_network_ids(&filled),
        vec![expected.clone(), expected.clone()]
    );
    let signed = sign_network_batch(&env, &filled, &outer, &other);
    let what = if needs {
        format!("NetworkID {id} on the outer and on both inner transactions")
    } else {
        format!("no NetworkID on the outer or the inner transactions (network {id})")
    };
    env.note(
        "autofill",
        &format!(
            "Batch (all or nothing): the two accounts pay each other, filled by autofill: {what}"
        ),
        "our SDK autofill, batch::sign_batch (the other account), sign_transaction (the outer \
         account, secp256k1)",
        "tesSUCCESS",
        "tesSUCCESS",
    );
    let result = env.submit_and_wait(&env.blob(&signed)).await.unwrap();
    assert_eq!(result.transaction_result(), Some("tesSUCCESS"));
    let mut outcomes = vec![json!({"case": "autofill", "outer": network_id_of(&filled),
        "inner": inner_network_ids(&filled), "fee": signed["Fee"],
        "result": "tesSUCCESS", "ledger": result.ledger_index})];

    // The forms xrpld refuses, each a batch autofill filled with the inner
    // NetworkID changed by hand before it is signed.
    let mut refused: Vec<(&str, String, Value)> = Vec::new();
    if needs {
        let mut missing = network_batch(&env, &outer, &other, 3_000_000).await;
        for w in missing["RawTransactions"].as_array_mut().unwrap() {
            w["RawTransaction"]
                .as_object_mut()
                .unwrap()
                .remove("NetworkID");
        }
        refused.push((
            "inner-missing",
            format!(
                "the same kind of Batch with the NetworkID taken out of both inner transactions \
                 (the outer keeps {id}): each inner transaction is preflighted, \
                 telREQUIRES_NETWORK_ID"
            ),
            missing,
        ));
        let mut wrong = network_batch(&env, &outer, &other, 3_000_000).await;
        for w in wrong["RawTransactions"].as_array_mut().unwrap() {
            w["RawTransaction"]["NetworkID"] = json!(id + 1);
        }
        refused.push((
            "inner-wrong",
            format!(
                "the same kind of Batch with both inner transactions' NetworkID {} (another \
                 network's; the outer keeps {id}): each inner transaction is preflighted, \
                 telWRONG_NETWORK",
                id + 1
            ),
            wrong,
        ));
    } else {
        let mut present = network_batch(&env, &outer, &other, 3_000_000).await;
        for w in present["RawTransactions"].as_array_mut().unwrap() {
            w["RawTransaction"]["NetworkID"] = json!(id);
        }
        refused.push((
            "inner-present",
            format!(
                "the same kind of Batch with both inner transactions carrying NetworkID {id}, \
                 this network's own, which a network of 1024 or less refuses on any \
                 transaction (the outer has none): each inner transaction is preflighted, \
                 telNETWORK_ID_MAKES_TX_NON_CANONICAL"
            ),
            present,
        ));
    }
    for (step, intent, tx) in refused {
        let signed = sign_network_batch(&env, &tx, &outer, &other);
        env.note(
            step,
            &intent,
            "our SDK autofill, batch::sign_batch, sign_transaction; the inner NetworkID changed \
             by hand before the signatures",
            "temINVALID_INNER_BATCH",
            NOT_IN_LEDGER,
        );
        let answer = env.submit_raw(&env.blob(&signed)).await;
        assert_eq!(
            answer["engine_result"], "temINVALID_INNER_BATCH",
            "{answer}"
        );
        outcomes.push(json!({"case": step, "outer": network_id_of(&tx),
            "inner": inner_network_ids(&tx), "result": answer["engine_result"]}));
    }
    env.check(
        "Batch inner transactions and NetworkID",
        json!({"network_id": id, "outcomes": outcomes}),
    );
    env.finish().await;
}

/// A signing key that reports a weak Ed25519 public key and answers every
/// request with [`forged_signature`]: what anyone could do, since no secret
/// key is needed. The SDK never derives such a key from a seed.
struct WeakEd25519([u8; 33]);

impl SigningKey for WeakEd25519 {
    fn public_key(&self) -> &[u8] {
        &self.0
    }

    fn sign_signing_data(&self, _: &[u8]) -> Result<Vec<u8>, CoreError> {
        Ok(forged_signature())
    }
}

/// R = the base point's encoding, S = 1: for a public key A of small order
/// (the identity here) S·B − h·A = B whatever h is, so this verifies for
/// every message under `rippled`'s Ed25519 verification (`ed25519_sign_open`
/// of ed25519-donna), which checks no key for small order.
fn forged_signature() -> Vec<u8> {
    let mut signature = vec![0x58];
    signature.extend([0x66; 31]);
    signature.push(1);
    signature.extend([0; 31]);
    signature
}

/// The identity point (y = 1), one of the ten encodings
/// `kEd25519SmallOrderPoints` lists, and y = p + 1, the same point with a
/// `y` that is not reduced.
fn weak_ed25519_keys() -> [(&'static str, [u8; 33], &'static str); 2] {
    let mut identity = [0u8; 33];
    identity[0] = 0xED;
    identity[1] = 1;
    let mut unreduced = [0xFF; 33];
    unreduced[0] = 0xED;
    unreduced[1] = 0xEE;
    unreduced[32] = 0x7F;
    [
        (
            "identity",
            identity,
            "the identity point (y = 1, ED01 00…00), one of rippled's ten small-order encodings",
        ),
        (
            "unreduced",
            unreduced,
            "y = p + 1 (EDEE FF…FF 7F): the identity point again, its y not reduced",
        ),
    ]
}

fn address_of(public_key: &[u8]) -> String {
    xrpl_sdk::xrpl_core::address::encode_account_id(
        &xrpl_sdk::xrpl_core::crypto::signing::public_key_to_account_id(public_key),
    )
}

/// Weak Ed25519 signing keys under `fixCleanup3_5_0` (`rippled` 3.5.0): the
/// SDK refuses to sign with one (a `SigningKey` that reports one is
/// refused, `SigningKeyFailed`; a key derived from a seed is never weak) and
/// its `verify_transaction` refuses a transaction signed with one (0.9.0).
/// So each is built by hand, with [`forged_signature`], which verifies for
/// these keys without any secret: a payment from the account whose master
/// key is the identity point, one from the account of its unreduced
/// encoding, and a payment from an account whose signer list's one member
/// is the identity account, multi-signed by it. With the amendment `xrpld`
/// refuses each, `temBAD_SIGNATURE` (`preflightCheckSigningKeys`,
/// `Transactor.cpp:149-153` and `:168-172` at `ab285170bf`); without it, it
/// applies each: anyone can spend from such an account.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_weak_ed25519_signing_key_is_refused() {
    let Some(mut env) = Env::new("weak_ed25519").await else {
        return;
    };
    let fix = env.enabled("fixCleanup3_5_0").await;
    let genesis = env.genesis.classic_address().to_string();
    let expect = |note: &Env, step: &str, intent: &str, signed_by: &str| {
        if fix {
            note.note(step, intent, signed_by, "temBAD_SIGNATURE", NOT_IN_LEDGER);
        } else {
            note.note(step, intent, signed_by, "tesSUCCESS", "tesSUCCESS");
        }
    };
    let weak_refused = |r: Result<String, CoreError>| match r {
        Err(CoreError::SigningKeyFailed(e)) if e.to_string().contains("weak Ed25519") => {
            e.to_string()
        }
        other => panic!("the SDK signed with a weak key: {other:?}"),
    };
    let mut outcomes = Vec::new();
    for (step, key, what) in weak_ed25519_keys() {
        let address = address_of(&key);
        env.fund(
            &address,
            &format!("the account whose master key is a weak Ed25519 key: {what}"),
        )
        .await;
        let mut pay = Payment::new(address.as_str(), genesis.as_str(), Amount::Xrp(1_000_000))
            .to_json()
            .unwrap();
        env.autofill(&mut pay).await.unwrap();
        // The SDK does not sign with it.
        let refusal = weak_refused(
            env.defs
                .scope(|| sign_transaction(&pay, &WeakEd25519(key)))
                .map(|t| t.to_string()),
        );
        // So it is built by hand; the SDK's own check refuses it too.
        let mut forged = pay.clone();
        forged["SigningPubKey"] = json!(hex::encode_upper(key));
        forged["TxnSignature"] = json!(hex::encode_upper(forged_signature()));
        assert!(!env
            .defs
            .scope(|| verify_transaction(&forged))
            .unwrap_or(false));
        expect(
            &env,
            step,
            &format!(
                "Payment of 1 XRP signed with a weak Ed25519 master key, {what}; the signature \
                 is R = the base point, S = 1, which verifies for it without a secret key"
            ),
            "by hand: the SDK refuses to sign with a weak key (SigningKeyFailed), so the key and \
             the signature were put in by hand; the SDK's autofill and encoding",
        );
        let outcome = if fix {
            let answer = env.submit_raw(&env.blob(&forged)).await;
            assert_eq!(answer["engine_result"], "temBAD_SIGNATURE", "{answer}");
            answer["engine_result"].clone()
        } else {
            let result = env.submit_and_wait(&env.blob(&forged)).await.unwrap();
            assert_eq!(result.transaction_result(), Some("tesSUCCESS"));
            json!("tesSUCCESS")
        };
        outcomes.push(
            json!({"case": step, "key": hex::encode_upper(key), "account": address,
            "sdk_signs": refusal, "sdk_verifies": false, "xrpld": outcome}),
        );
    }

    // A member of a signer list whose key is weak.
    let (_, identity, _) = weak_ed25519_keys()[0];
    let member = address_of(&identity);
    let holder = keys(0xB0, KeyType::Secp256k1);
    env.fund(
        &holder.classic_address(),
        "an account whose signer list's one member is the identity-key account (secp256k1)",
    )
    .await;
    let list = SignerListSet::new(holder.classic_address(), 1)
        .with_signer_entries(vec![SignerEntry::new(member.as_str(), 1)])
        .to_json()
        .unwrap();
    env.note(
        "signer-list",
        "SignerListSet: one member, the account whose master key is the identity point, quorum 1",
        "our SDK sign_and_submit (secp256k1)",
        "tesSUCCESS",
        "tesSUCCESS",
    );
    env.sign_and_submit(&list, &holder).await.unwrap();
    let mut pay = Payment::new(
        holder.classic_address(),
        genesis.as_str(),
        Amount::Xrp(1_000_000),
    )
    .to_json()
    .unwrap();
    env.autofill_multisigned(&mut pay, 1).await.unwrap();
    let refusal = weak_refused(
        env.defs
            .scope(|| sign_for_multisigning(&pay, &member, &WeakEd25519(identity)))
            .map(|s| format!("{s:?}")),
    );
    pay["Signers"] = json!([{"Signer": {"Account": member,
        "SigningPubKey": hex::encode_upper(identity),
        "TxnSignature": hex::encode_upper(forged_signature())}}]);
    assert!(!env.defs.scope(|| verify_transaction(&pay)).unwrap_or(false));
    expect(
        &env,
        "multisigned",
        "Payment of 1 XRP multi-signed by the one member of its signer list, whose key is the \
         identity point (weak); the signature R = the base point, S = 1",
        "by hand: the SDK refuses to multi-sign with a weak key (SigningKeyFailed); the SDK's \
         autofill_for_multisigning and encoding",
    );
    let outcome = if fix {
        let answer = env.submit_raw(&env.blob(&pay)).await;
        assert_eq!(answer["engine_result"], "temBAD_SIGNATURE", "{answer}");
        answer["engine_result"].clone()
    } else {
        let result = env.submit_and_wait(&env.blob(&pay)).await.unwrap();
        assert_eq!(result.transaction_result(), Some("tesSUCCESS"));
        json!("tesSUCCESS")
    };
    outcomes.push(
        json!({"case": "multisigned", "member": member, "sdk_signs": refusal,
        "sdk_verifies": false, "xrpld": outcome}),
    );
    env.check(
        "weak Ed25519 signing keys",
        json!({"fixCleanup3_5_0": fix, "outcomes": outcomes}),
    );
    env.finish().await;
}

/// A `LoanSet` from `borrower` for 10 XRP from `broker`, filled by
/// `autofill` (its fee counts the counterparty's signers), its
/// `CounterpartySignature` multi-signed by `members` of the broker owner's
/// signer list (`loan::sign_for_counterparty`, `add_counterparty_signers`:
/// no `SigningPubKey` of its own). Not yet signed by `borrower`.
async fn counterparty_signed_loan(
    env: &Env,
    borrower: &Keypair,
    broker: xrpl_sdk::Hash256,
    members: &[&Keypair],
    rules: loan::SigningRules,
) -> Value {
    let mut request = LoanSet::new(borrower.classic_address(), broker, "10000000");
    request.interest_rate = Some(10_000);
    request.payment_total = Some(2);
    request.payment_interval = Some(60);
    let mut tx = request.to_json().unwrap();
    env.autofill(&mut tx).await.unwrap();
    // One base fee for the borrower, one per counterparty signer.
    let signers = u64::try_from(members.len()).unwrap();
    assert_eq!(tx["Fee"], (env.base_fee * (1 + signers)).to_string());
    tx["SigningPubKey"] = json!(hex::encode_upper(borrower.public_key()));
    let signatures = members
        .iter()
        .map(|m| {
            env.defs
                .scope(|| loan::sign_for_counterparty(&tx, &m.classic_address(), *m, rules))
                .unwrap()
        })
        .collect();
    loan::add_counterparty_signers(&mut tx, signatures).unwrap();
    assert!(tx["CounterpartySignature"].get("SigningPubKey").is_none());
    assert!(env
        .defs
        .scope(|| loan::verify_counterparty_signature(&tx, rules))
        .unwrap());
    tx
}

/// A `LoanSet` whose `CounterpartySignature` the loan broker's owner gives
/// through its signer list (a secp256k1 and an ML-DSA-44 member): as the
/// SDK writes it (no `SigningPubKey` in the `CounterpartySignature`) it is
/// applied; in the old form, `SigningPubKey: ""` beside its `Signers`, it is
/// refused with `temBAD_SIGNATURE` where `fixCleanup3_5_0` is enabled
/// (`LoanSet::preflight` checks it with `preflightCheckSigningKeys`,
/// `LoanSet.cpp:102-106` at `ab285170bf`; `Transactor.cpp:135-140`), and
/// then the same `LoanSet` as the SDK writes it is applied; where the
/// amendment is not enabled the old form is applied. The vault (XRP, open
/// ended), its deposit and the loan broker come first. Skipped without
/// `LendingProtocol`, `SingleAssetVault` and `MPTokensV1`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_loan_s_multisigned_counterparty_signature_is_applied() {
    let Some(mut env) = Env::new("loan_counterparty").await else {
        return;
    };
    for amendment in ["LendingProtocol", "SingleAssetVault", "MPTokensV1"] {
        if !env.enabled(amendment).await {
            eprintln!("loan_counterparty: skipped ({amendment} is not enabled)");
            env.finish().await;
            return;
        }
    }
    let fix = env.enabled("fixCleanup3_5_0").await;
    let rules = env.node.counterparty_signing_rules().await.unwrap();
    let owner = keys(0xC0, KeyType::Secp256k1);
    let borrower = keys(0xC1, KeyType::Ed25519);
    let member_a = keys(0xC2, KeyType::Secp256k1);
    let member_b = keys(0xC3, KeyType::Dilithium);
    env.fund(
        &owner.classic_address(),
        "the owner of the vault and the loan broker (secp256k1)",
    )
    .await;
    env.fund(&borrower.classic_address(), "the borrower (Ed25519)")
        .await;
    let list = SignerListSet::new(owner.classic_address(), 2)
        .with_signer_entries(vec![
            SignerEntry::new(member_a.classic_address(), 1),
            SignerEntry::new(member_b.classic_address(), 1),
        ])
        .to_json()
        .unwrap();
    env.note(
        "signer-list",
        "SignerListSet for the broker's owner: a secp256k1 and an ML-DSA-44 member, quorum 2",
        "our SDK sign_and_submit (secp256k1)",
        "tesSUCCESS",
        "tesSUCCESS",
    );
    env.sign_and_submit(&list, &owner).await.unwrap();

    // The vault, its XRP, and the broker that lends from it.
    let sequence = |env: &Env| -> u32 {
        u32::try_from(env.last_submitted()["Sequence"].as_u64().unwrap()).unwrap()
    };
    let vault = VaultCreate::new(owner.classic_address(), Asset::Xrp)
        .to_json()
        .unwrap();
    env.note(
        "vault",
        "VaultCreate: an XRP vault (open ended) for the loan broker",
        "our SDK sign_and_submit (secp256k1)",
        "tesSUCCESS",
        "tesSUCCESS",
    );
    env.sign_and_submit(&vault, &owner).await.unwrap();
    let vault_id = keylet::vault(&owner.classic_address(), sequence(&env)).unwrap();
    let deposit = VaultDeposit::new(owner.classic_address(), vault_id, Amount::Xrp(50_000_000))
        .to_json()
        .unwrap();
    env.note(
        "deposit",
        "VaultDeposit: 50 XRP into the vault",
        "our SDK sign_and_submit (secp256k1)",
        "tesSUCCESS",
        "tesSUCCESS",
    );
    env.sign_and_submit(&deposit, &owner).await.unwrap();
    let broker = LoanBrokerSet::new(owner.classic_address(), vault_id)
        .to_json()
        .unwrap();
    env.note(
        "broker",
        "LoanBrokerSet: the loan broker that lends from the vault",
        "our SDK sign_and_submit (secp256k1)",
        "tesSUCCESS",
        "tesSUCCESS",
    );
    env.sign_and_submit(&broker, &owner).await.unwrap();
    let broker_id = keylet::loan_broker(&owner.classic_address(), sequence(&env)).unwrap();

    // The LoanSet as the SDK writes it.
    let members = [&member_a, &member_b];
    let tx = counterparty_signed_loan(&env, &borrower, broker_id, &members, rules).await;
    let signed = env.defs.scope(|| sign_transaction(&tx, &borrower)).unwrap();
    env.note(
        "loan",
        "LoanSet for 10 XRP: the broker owner's CounterpartySignature multi-signed by its two \
         members (secp256k1 + ML-DSA-44), with no SigningPubKey of its own",
        "our SDK loan::sign_for_counterparty per member, add_counterparty_signers; the borrower \
         sign_transaction (Ed25519)",
        "tesSUCCESS",
        "tesSUCCESS",
    );
    let result = env.submit_and_wait(&env.blob(&signed)).await.unwrap();
    assert_eq!(result.transaction_result(), Some("tesSUCCESS"));
    let mut outcome = json!({"rules": format!("{rules:?}"), "fixCleanup3_5_0": fix,
        "vault": vault_id.to_string(), "broker": broker_id.to_string(), "fee": signed["Fee"],
        "sdk_form": "tesSUCCESS", "sdk_form_ledger": result.ledger_index});

    // The old form: an empty SigningPubKey beside the Signers.
    let new_form = counterparty_signed_loan(&env, &borrower, broker_id, &members, rules).await;
    let mut old_form = new_form.clone();
    old_form["CounterpartySignature"]["SigningPubKey"] = json!("");
    let old_signed = env
        .defs
        .scope(|| sign_transaction(&old_form, &borrower))
        .unwrap();
    let intent = "the same kind of LoanSet in the old form: its multi-signed \
                  CounterpartySignature (secp256k1 + ML-DSA-44) carries SigningPubKey \"\" \
                  beside its Signers";
    let signed_by = "our SDK (the members' and the borrower's signatures); the empty \
                     SigningPubKey put into the CounterpartySignature by hand";
    if fix {
        env.note(
            "old-form",
            intent,
            signed_by,
            "temBAD_SIGNATURE",
            NOT_IN_LEDGER,
        );
        let answer = env.submit_raw(&env.blob(&old_signed)).await;
        assert_eq!(answer["engine_result"], "temBAD_SIGNATURE", "{answer}");
        // The same LoanSet (the same signatures) as the SDK writes it.
        let signed = env
            .defs
            .scope(|| sign_transaction(&new_form, &borrower))
            .unwrap();
        env.note(
            "new-form",
            "the same LoanSet as the SDK writes it: the CounterpartySignature without \
             SigningPubKey",
            "our SDK loan::sign_for_counterparty per member, add_counterparty_signers; the \
             borrower sign_transaction (Ed25519)",
            "tesSUCCESS",
            "tesSUCCESS",
        );
        let result = env.submit_and_wait(&env.blob(&signed)).await.unwrap();
        assert_eq!(result.transaction_result(), Some("tesSUCCESS"));
        outcome["old_form"] = answer["engine_result"].clone();
        outcome["new_form_after"] = json!("tesSUCCESS");
        outcome["new_form_after_ledger"] = json!(result.ledger_index);
    } else {
        env.note("old-form", intent, signed_by, "tesSUCCESS", "tesSUCCESS");
        let result = env.submit_and_wait(&env.blob(&old_signed)).await.unwrap();
        assert_eq!(result.transaction_result(), Some("tesSUCCESS"));
        outcome["old_form"] = json!("tesSUCCESS");
        outcome["old_form_ledger"] = json!(result.ledger_index);
    }
    env.check("LoanSet with a multi-signed CounterpartySignature", outcome);
    env.finish().await;
}

/// Validator manifests on the ledger (`OnChainManifests`): `autofill` makes a
/// typed `SetManifest` the canonical envelope (`SetManifest::envelope`),
/// which `submit_and_wait` applies without a `LastLedgerSequence`; `submit
/// {"manifest"}` has the server build the same envelope, byte for byte;
/// `manifest_entry` finds both copies by every form the server takes, and
/// each reads as the typed `Manifest` entry, whose manifest verifies. An
/// older manifest is refused with the profile's `tefPAST_MANIFEST_SEQ`, a
/// fee off by one at ingress (`invalidTransaction`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn manifests_go_on_the_ledger_and_read_back() {
    let Some(mut env) = Env::new("manifests").await else {
        return;
    };
    if !env.enabled("OnChainManifests").await {
        eprintln!("manifests: skipped (OnChainManifests is not enabled)");
        env.finish().await;
        return;
    }
    let kind = published_type(env.profile);
    let master = keys(0x51, kind);
    let signing1 = keys(0x52, kind);
    let signing2 = keys(0x53, kind);
    let m1 = manifest::sign_manifest(&master, &signing1, 1, None).unwrap();
    let m2 = manifest::sign_manifest(&master, &signing2, 2, None).unwrap();
    let account = env
        .defs
        .scope(|| manifest::set_manifest_account(&m1))
        .unwrap();
    env.fund(&account.to_address(), "the manifest master key's account")
        .await;

    // 1. A typed SetManifest, filled in by autofill: the canonical envelope.
    let mut tx = SetManifest::new(
        account.to_address(),
        SignedManifest::from_bytes(&m1).unwrap(),
    )
    .to_json()
    .unwrap();
    env.autofill(&mut tx).await.unwrap();
    let sequence = if env.alphanet() {
        0
    } else {
        env.node
            .account_info(&account.to_address(), LedgerIndex::Current)
            .await
            .unwrap()
            .account_data
            .sequence
    };
    let canonical = SetManifest::envelope(&m1, sequence, env.network_id, env.base_fee).unwrap();
    assert_eq!(tx, canonical.to_json().unwrap());
    env.defs.scope(|| canonical.validate()).unwrap();

    // Another fee is refused at ingress, before any ledger sees it
    // (`checkManifestIngressFee`, `OnChainManifests.cpp:129-179` at
    // `683bd971f0`, `:48-95` at `8b755aec22`); `telMANIFEST_FEE_MISMATCH` is preclaim's answer to an
    // envelope that passed ingress on a server with other fee settings.
    let mut under = tx.clone();
    let fee: u64 = tx["Fee"].as_str().unwrap().parse().unwrap();
    under["Fee"] = json!((fee - 1).to_string());
    env.note(
        "fee-1",
        "a SetManifest envelope one drop under the canonical fee",
        "none (SetManifest::envelope, then the fee changed)",
        "invalidTransaction",
        NOT_IN_LEDGER,
    );
    let answer = env.submit_raw(&env.blob(&under)).await;
    assert_eq!(answer["error"], "invalidTransaction", "{answer}");
    let reason = answer["error_exception"].as_str().unwrap_or_default();
    assert!(reason.contains("canonical SetManifest fee"), "{answer}");

    env.note(
        "autofill",
        "SetManifest built by our SDK (typed model + autofill) for manifest 1, through submit_and_wait",
        "none: no key signs the envelope; the manifest by our SDK sign_manifest",
        "tesSUCCESS",
        "tesSUCCESS",
    );
    let result = env.submit_and_wait(&env.blob(&tx)).await.unwrap();
    assert_eq!(result.transaction_result(), Some("tesSUCCESS"));
    let typed = Tx::from_value(strip_api_fields(result.tx_json.clone().unwrap())).unwrap();
    assert!(matches!(typed, Tx::SetManifest(_)), "{typed:?}");

    // 2. submit {"manifest"}: the server's envelope is ours, byte for byte.
    let sequence = if env.alphanet() {
        0
    } else {
        env.node
            .account_info(&account.to_address(), LedgerIndex::Current)
            .await
            .unwrap()
            .account_data
            .sequence
    };
    let ours = SetManifest::envelope(&m2, sequence, env.network_id, env.base_fee).unwrap();
    let ours_blob = env.blob(&ours.to_json().unwrap());
    env.note(
        "submit-manifest",
        "submit {manifest} of manifest 2 (a new signing key); xrpld's envelope compared with SetManifest::envelope",
        "none: xrpld builds the envelope; the manifest by our SDK sign_manifest",
        "tesSUCCESS",
        "tesSUCCESS",
    );
    let answer = env.node.submit_manifest(&m2).await.unwrap();
    assert_eq!(
        answer.tx_blob.as_deref(),
        Some(ours_blob.as_str()),
        "the same envelope"
    );
    env.wait_validated(&submitted_hash(&answer)).await;

    // 3. Another manifest with sequence 1 (another signing key, so another
    // envelope): not newer than the ledger's.
    let older = manifest::sign_manifest(&master, &keys(0x54, kind), 1, None).unwrap();
    let past = PqResult::PastManifestSequence.name(env.profile).unwrap();
    env.note(
        "past",
        "submit {manifest} of a manifest with sequence 1 (another signing key), after manifest 2",
        "none: xrpld builds the envelope; the manifest by our SDK sign_manifest",
        past,
        NOT_IN_LEDGER,
    );
    match env.node.submit_manifest(&older).await {
        Err(ClientError::TransactionFailed { engine_result, .. }) => {
            assert_eq!(engine_result, past)
        }
        other => panic!("{other:?}"),
    }

    // 4. Both copies of manifest 2, by every form.
    let master_name = manifest::manifest_key_name(&manifest_key(&master));
    let signing_name = manifest::manifest_key_name(&manifest_key(&signing2));
    let master_id = env.defs.scope(|| keylet::manifest(&master_name));
    let signing_id = env.defs.scope(|| keylet::manifest(&signing_name));
    let mut forms: Vec<(String, ManifestEntryRequest, Option<String>)> = vec![
        (
            "public_key: the master key's name, hex".into(),
            ManifestEntryRequest::for_public_key(&master_name),
            Some(master_id.to_string()),
        ),
        (
            "public_key: the signing key's name, hex".into(),
            ManifestEntryRequest::for_public_key(&signing_name),
            Some(signing_id.to_string()),
        ),
        (
            "the master copy's entry ID".into(),
            ManifestEntryRequest::for_entry_id(&master_id.to_string()),
            Some(master_id.to_string()),
        ),
        (
            "the signing copy's entry ID".into(),
            ManifestEntryRequest::for_entry_id(&signing_id.to_string()),
            Some(signing_id.to_string()),
        ),
    ];
    if kind == KeyType::Dilithium {
        let token = encode_key_token(KeyToken::NodePublic, master.public_key()).unwrap();
        forms.push((
            "public_key: the master key's base58 node token".into(),
            ManifestEntryRequest::for_node_public_key(&token),
            Some(master_id.to_string()),
        ));
    } else {
        // A UOV key's entries are at its F2 reference, not at its key form.
        forms.push((
            "public_key: the master key form (not its name)".into(),
            ManifestEntryRequest::for_public_key(master.verifying_key()),
            None,
        ));
    }
    let mut seen = Vec::new();
    for (form, request, want) in forms {
        let answer = env
            .read_entry(&form, &request.with_ledger_index(LedgerIndex::Validated))
            .await;
        match (answer, want) {
            (Ok(found), Some(want)) => {
                assert_eq!(found.index, want, "{form}");
                let entry = match found.node {
                    Some(LedgerObject::Manifest(entry)) => entry,
                    other => panic!("{form}: not a typed Manifest: {other:?}"),
                };
                assert_eq!(entry.manifest_bytes().unwrap(), m2, "{form}");
                assert!(manifest::verify_manifest(&entry.manifest_bytes().unwrap()).unwrap());
                let other = if want == master_id.to_string() {
                    signing_id
                } else {
                    master_id
                };
                assert_eq!(entry.manifest_id, Some(other), "{form}: the other copy");
                assert_eq!(entry.account, account);
                seen.push(json!([form, "found"]));
            }
            (Err(ClientError::RpcError { code, .. }), None) => seen.push(json!([form, code])),
            (other, want) => panic!("{form}: wanted {want:?}, got {other:?}"),
        }
    }
    let found = env
        .read_entry(
            "index: the master copy's entry ID",
            &LedgerEntryRequest::new(master_id.to_string()),
        )
        .await
        .unwrap();
    assert!(matches!(found.node, Some(LedgerObject::Manifest(_))));
    seen.push(json!(["index", "found"]));
    // The client's helper, by the master key's name.
    let entry = env
        .node
        .manifest_entry(&master_name, LedgerIndex::Validated)
        .await
        .unwrap();
    assert!(matches!(entry.node, Some(LedgerObject::Manifest(_))));
    env.check("manifest_entry forms", json!(seen));
    env.finish().await;
}

/// The key a manifest holds for `keys`: its public key, or a UOV key's key
/// form.
fn manifest_key(keys: &Keypair) -> Vec<u8> {
    if keys.key_type() == KeyType::Uov {
        keys.verifying_key().to_vec()
    } else {
        keys.public_key().to_vec()
    }
}

/// Under `WitnessSeparation` a closed ledger stores each transaction without
/// its signatures: `verified_ledger` still proves it (API version 2), so
/// does `verify_ledger_response` on version 1's binary answer (`meta`, not
/// `meta_blob`), and version 1's JSON marks it `signatures_omitted`, which
/// `ledger::signatures_omitted` and `verify_transaction` read.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn witness_separation_omits_signatures_and_the_sdk_reads_it() {
    let Some(mut env) = Env::new("witness_separation").await else {
        return;
    };
    if !env.enabled("WitnessSeparation").await {
        eprintln!("witness_separation: skipped (WitnessSeparation is not enabled)");
        env.finish().await;
        return;
    }
    let sender = keys(0x61, KeyType::Dilithium);
    env.fund(&sender.classic_address(), "an ML-DSA-44 account")
        .await;
    let pay = Payment::new(
        sender.classic_address(),
        env.genesis.classic_address(),
        Amount::Xrp(1_000_000),
    )
    .to_json()
    .unwrap();
    env.note(
        "payment",
        "ML-DSA-44 Payment, read back from a WitnessSeparation ledger",
        "our SDK sign_and_submit",
        "tesSUCCESS",
        "tesSUCCESS",
    );
    let result = env.sign_and_submit(&pay, &sender).await.unwrap();
    let hash = result.hash.clone().unwrap();
    let full = hex::decode(
        env.node.log.lock().unwrap().last().unwrap().params["tx_blob"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    // Wait for the next ledger to close, whose parent has the amendment too.
    let ledger = result.ledger_index.unwrap();

    let verified = env
        .node
        .verified_ledger(LedgerIndex::Index(ledger))
        .await
        .unwrap();
    let stored = verified
        .transactions
        .iter()
        .find(|t| t.id.to_string() == hash)
        .unwrap();
    assert!(stored.signatures_omitted);
    assert_eq!(stored.tx_blob, witness_separated_blob(&full).unwrap());

    let v1 = env
        .node
        .raw_request(
            "ledger",
            json!({"ledger_index": ledger, "transactions": true, "expand": true, "binary": true,
                "api_version": 1}),
        )
        .await
        .unwrap();
    let first = &v1["ledger"]["transactions"][0];
    assert!(
        first.get("meta_blob").is_none() && first["meta"].is_string(),
        "{first}"
    );
    let verified_v1 = verify_ledger_response(&v1).unwrap();
    assert_eq!(verified_v1.hash, verified.hash);
    assert_eq!(verified_v1.transactions, verified.transactions);

    let json_v1 = env
        .node
        .raw_request(
            "ledger",
            json!({"ledger_index": ledger, "transactions": true, "expand": true, "api_version": 1}),
        )
        .await
        .unwrap();
    let tx = json_v1["ledger"]["transactions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["hash"] == hash.as_str())
        .unwrap()
        .clone();
    assert_eq!(tx["signatures_omitted"], true, "{tx}");
    assert!(signatures_omitted(&tx));
    let refused = env
        .defs
        .scope(|| verify_transaction(&tx))
        .unwrap_err()
        .to_string();
    assert!(refused.contains("omitted"), "{refused}");
    env.check(
        "witness separation",
        json!({"ledger": ledger, "hash": hash, "stored_bytes": stored.tx_blob.len(),
            "full_bytes": full.len(), "v1_binary_verified": true, "v1_json_marked": true}),
    );
    env.finish().await;
}

/// A sponsor that signs through its signer list (the `Sponsor` amendment):
/// two members, one an ML-DSA-44 key, sign with `sign_for_sponsor`,
/// `add_sponsor_signers` combines them, the sender signs, and the server
/// applies it with the sponsor paying the fee. Then another with an empty
/// `SigningPubKey` put beside the `Signers` of its `SponsorSignature`:
/// refused with `temBAD_SIGNATURE` where `fixCleanup3_5_0` is enabled,
/// applied where it is not. Skipped where `Sponsor` is not enabled (the
/// referee configurations do not enable it).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_multisigned_sponsor_signature_is_applied() {
    let Some(mut env) = Env::new("sponsor").await else {
        return;
    };
    if !env.enabled("Sponsor").await {
        eprintln!("sponsor: skipped (Sponsor is not enabled)");
        env.finish().await;
        return;
    }
    let rules = env.node.counterparty_signing_rules().await.unwrap();
    let sponsor_account = keys(0x71, KeyType::Secp256k1);
    let sender = keys(0x72, KeyType::Ed25519);
    let member_a = keys(0x73, KeyType::Secp256k1);
    let member_b = keys(0x74, KeyType::Dilithium);
    for (k, role) in [
        (&sponsor_account, "the sponsor"),
        (&sender, "the sponsored sender"),
    ] {
        env.fund(&k.classic_address(), role).await;
    }
    let list = SignerListSet::new(sponsor_account.classic_address(), 2)
        .with_signer_entries(vec![
            SignerEntry::new(member_a.classic_address(), 1),
            SignerEntry::new(member_b.classic_address(), 1),
        ])
        .to_json()
        .unwrap();
    env.note(
        "signer-list",
        "SignerListSet for the sponsor: a secp256k1 and an ML-DSA-44 member, quorum 2",
        "our SDK sign_and_submit",
        "tesSUCCESS",
        "tesSUCCESS",
    );
    env.sign_and_submit(&list, &sponsor_account).await.unwrap();

    let mut tx = AccountSet::new(sender.classic_address()).to_json().unwrap();
    tx["Sponsor"] = json!(sponsor_account.classic_address());
    tx["SponsorFlags"] = json!(1); // spfSponsorFee
    env.autofill(&mut tx).await.unwrap();
    // Each multi-signer of the SponsorSignature adds a base fee.
    tx["Fee"] = json!((env.base_fee * 3).to_string());
    tx["SigningPubKey"] = json!(hex::encode_upper(sender.public_key()));
    let signatures = vec![
        env.defs
            .scope(|| sponsor::sign_for_sponsor(&tx, &member_a.classic_address(), &member_a, rules))
            .unwrap(),
        env.defs
            .scope(|| sponsor::sign_for_sponsor(&tx, &member_b.classic_address(), &member_b, rules))
            .unwrap(),
    ];
    sponsor::add_sponsor_signers(&mut tx, signatures).unwrap();
    assert!(env
        .defs
        .scope(|| sponsor::verify_sponsor_signature(&tx, rules))
        .unwrap());
    let signed = env.defs.scope(|| sign_transaction(&tx, &sender)).unwrap();
    let before = env.balance(&sponsor_account.classic_address()).await;
    env.note(
        "sponsored",
        "AccountSet whose fee the sponsor pays, its SponsorSignature multi-signed (secp256k1 + ML-DSA-44)",
        "our SDK sponsor::sign_for_sponsor per member, add_sponsor_signers, then sign_transaction (Ed25519)",
        "tesSUCCESS",
        "tesSUCCESS",
    );
    let result = env.submit_and_wait(&env.blob(&signed)).await.unwrap();
    assert_eq!(result.transaction_result(), Some("tesSUCCESS"));
    assert_eq!(
        before - env.balance(&sponsor_account.classic_address()).await,
        env.base_fee * 3
    );
    env.check(
        "sponsor",
        json!({"rules": format!("{rules:?}"), "fee": env.base_fee * 3}),
    );

    // The form an SDK writing an empty SigningPubKey beside the Signers of a
    // multi-signed object (as before 0.9 for a BatchSigner) would give a
    // SponsorSignature: refused with temBAD_SIGNATURE where fixCleanup3_5_0
    // is enabled (preflight1Sponsor calls preflightCheckSigningKeys,
    // Transactor.cpp:270-276 at ab285170bf), applied where it is not.
    let fix = env.enabled("fixCleanup3_5_0").await;
    let mut old = AccountSet::new(sender.classic_address()).to_json().unwrap();
    old["Sponsor"] = json!(sponsor_account.classic_address());
    old["SponsorFlags"] = json!(1);
    env.autofill(&mut old).await.unwrap();
    old["Fee"] = json!((env.base_fee * 3).to_string());
    old["SigningPubKey"] = json!(hex::encode_upper(sender.public_key()));
    let signatures = [&member_a, &member_b]
        .into_iter()
        .map(|member| {
            env.defs
                .scope(|| sponsor::sign_for_sponsor(&old, &member.classic_address(), member, rules))
                .unwrap()
        })
        .collect();
    sponsor::add_sponsor_signers(&mut old, signatures).unwrap();
    assert!(old["SponsorSignature"].get("SigningPubKey").is_none());
    old["SponsorSignature"]["SigningPubKey"] = json!("");
    assert!(env
        .defs
        .scope(|| sponsor::verify_sponsor_signature(&old, rules))
        .unwrap());
    let signed = env.defs.scope(|| sign_transaction(&old, &sender)).unwrap();
    let intent = "AccountSet whose fee the sponsor pays, its multi-signed SponsorSignature \
                  (secp256k1 + ML-DSA-44) carrying SigningPubKey \"\" beside its Signers";
    let signed_by = "our SDK sponsor::sign_for_sponsor per member, add_sponsor_signers, then \
                     sign_transaction (Ed25519); the empty SigningPubKey put in by hand";
    let old_form = if fix {
        env.note(
            "sponsor-old-form",
            intent,
            signed_by,
            "temBAD_SIGNATURE",
            NOT_IN_LEDGER,
        );
        let answer = env.submit_raw(&env.blob(&signed)).await;
        assert_eq!(answer["engine_result"], "temBAD_SIGNATURE", "{answer}");
        answer["engine_result"].clone()
    } else {
        env.note(
            "sponsor-old-form",
            intent,
            signed_by,
            "tesSUCCESS",
            "tesSUCCESS",
        );
        let result = env.submit_and_wait(&env.blob(&signed)).await.unwrap();
        assert_eq!(result.transaction_result(), Some("tesSUCCESS"));
        json!("tesSUCCESS")
    };
    env.check(
        "sponsor: the old form (empty SigningPubKey)",
        json!({"fixCleanup3_5_0": fix, "old_form": old_form}),
    );
    env.finish().await;
}
