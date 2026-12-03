//! The SDK's side of proof P4, "the referee": a standalone `xrpld` built from
//! XRPLF's `xrplf/quantum` branch (with the `Quantum` amendment enabled
//! locally) judges dilithium (ML-DSA-44) keys and signatures made here, and
//! this tool judges the ones `xrpld` makes.
//!
//! It never touches a network. It reads a seed or a transaction on the
//! command line and prints one JSON object; the driver
//! (`post-quantum/referee/referee.py`) carries the JSON to and from `xrpld`.
//!
//! ```text
//! cargo run -p halcyon-xrpl-core --features pq --example pq_referee -- keygen
//! ... -- derive  <seed>
//! ... -- sign    <seed> '<tx json>'      single-sign, hedged ML-DSA-44
//! ... -- msign   <seed> '<tx json>'      one Signers entry for the seed's account
//! ... -- verify  <blob hex>              decode, verify every signature, re-encode
//! ```
//!
//! Every seed is read as a dilithium seed (a family seed, `s…`; the key type
//! travels apart from it, as in `xrpld`'s `key_type`). The keys are throwaway
//! test keys.

use serde_json::{json, Value};
use xrpl_core::codec::{decode_transaction_binary, encode_transaction_json};
use xrpl_core::crypto::{
    dilithium, sign_for_multisigning, sign_transaction, verify_transaction, KeyType, Keypair, Seed,
};
use xrpl_core::hashes::transaction_id;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn keys_json(seed: &Seed) -> Result<Value> {
    let keys = Keypair::from_seed(seed)?;
    Ok(json!({
        "seed": seed.to_base58().as_str(),
        "seed_hex": hex::encode_upper(seed.as_bytes()),
        "key_type": "dilithium",
        "address": keys.classic_address(),
        "public_key": hex::encode_upper(keys.public_key()),
        "public_key_len": keys.public_key().len(),
    }))
}

/// The length in bytes of a hex field of `tx`, 0 when it is absent.
fn hex_len(tx: &Value, field: &str) -> usize {
    tx.get(field)
        .and_then(Value::as_str)
        .map_or(0, |s| s.len() / 2)
}

fn seed(s: &str) -> Result<Seed> {
    Ok(Seed::from_base58_with_type(s, KeyType::Dilithium)?)
}

fn arg(args: &[String], i: usize, what: &str) -> Result<String> {
    args.get(i)
        .cloned()
        .ok_or_else(|| format!("missing argument: {what}").into())
}

fn run(args: &[String]) -> Result<Value> {
    let cmd = arg(args, 1, "command")?;
    match cmd.as_str() {
        "keygen" => keys_json(&Seed::generate_with_type(KeyType::Dilithium)),
        "derive" => keys_json(&seed(&arg(args, 2, "seed")?)?),
        "sign" => {
            let keys = Keypair::from_seed(&seed(&arg(args, 2, "seed")?)?)?;
            let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
            let signed = sign_transaction(&tx, &keys)?;
            let blob = encode_transaction_json(&signed)?;
            let signature_len = hex_len(&signed, "TxnSignature");
            Ok(json!({
                "tx_json": signed,
                "tx_blob": hex::encode_upper(&blob),
                "hash": transaction_id(&blob).to_string(),
                "signature_len": signature_len,
                "self_verify": verify_transaction(&signed)?,
            }))
        }
        "msign" => {
            let keys = Keypair::from_seed(&seed(&arg(args, 2, "seed")?)?)?;
            let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
            let entry = sign_for_multisigning(&tx, &keys.classic_address(), &keys)?;
            Ok(json!({ "Signer": entry }))
        }
        "verify" => {
            let blob = hex::decode(arg(args, 2, "blob hex")?.trim())?;
            let tx = decode_transaction_binary(&blob)?;
            let key_len = hex_len(&tx, "SigningPubKey");
            Ok(json!({
                "tx_json": tx,
                "verify": verify_transaction(&tx)?,
                "signing_pub_key_len": key_len,
                "is_dilithium_key": key_len == dilithium::PUBLIC_KEY_LEN,
                "reencodes_to_same_blob": encode_transaction_json(&tx)? == blob,
                "hash": transaction_id(&blob).to_string(),
            }))
        }
        other => {
            Err(format!("unknown command {other}: keygen | derive | sign | msign | verify").into())
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match run(&args) {
        Ok(v) => println!("{v}"),
        Err(e) => {
            println!("{}", json!({ "error": e.to_string() }));
            std::process::exit(1);
        }
    }
}
