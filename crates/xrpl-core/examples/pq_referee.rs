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
//! For XRPLF's `xrplf/quantum` at `683bd971f0` (checks f-k of the referee):
//!
//! ```text
//! ... -- sign-ref    <seed> '<tx json>'      single-sign by account reference (F1 ‖ key id)
//! ... -- msign-ref   <seed> '<tx json>'      a Signers entry by account reference
//! ... -- pqkeyset-a  <seed> '<tx json>'      PQKeySet publishing the seed's key, proof (a)
//! ... -- pqkeyset-b  <pq seed> <sender seed> <sender key type> '<tx json>'
//!                                            PQKeySet from the sender, proof (b) PQKeySignature
//! ... -- pqdelete    <seed> <key type> '<tx json>' <key id hex>   PQKeySet deleting by PQKeyID
//! ... -- verify-entry <blob hex> '<PQPublicKey node json>'
//!                                            verify a reference-signed blob with xrpld's entry
//! ... -- fee         <base fee drops> '<tx json>'   transaction_fee_drops
//! ... -- strip       <blob hex>              the bytes a WitnessSeparation ledger stores
//! ... -- ledger-verify <file>                verify_ledger_response on a binary `ledger` answer
//! ... -- manifest    <master seed> <signing seed> <sequence>   a signed validator manifest
//! ```
//!
//! For the transaction drill on a private network of `xrpld` validators
//! (`post-quantum/privnet/drill.sh`), any key type:
//!
//! ```text
//! ... -- keys-as         <seed> <key type>           address, keys, key id and references
//! ... -- sign-as         <seed> <key type> '<tx json>'   single-sign
//! ... -- sign-raw        <seed> <key type> '<tx json>'   sign the transaction as given, its
//!                                                       SigningPubKey kept (for refusals)
//! ... -- multisign       '<tx json>' <seed>:<key type>:<key|ref> ...   the multi-signed
//!                                                       transaction, Signers in order
//! ... -- encode          '<tx json>'                    its blob and ID
//! ... -- batch-signers   '<batch json>' <seed>:<key type>:<account>:<key|ref> ...
//!                                                       the batch with its BatchSigners
//! ... -- channel-claim   <seed> <key type> <channel id> <drops>   a claim signature
//! ... -- validator-token <master seed> <master key type> <signing seed> <sequence>
//!                                                       an xrpld [validator_token] with an
//!                                                       ML-DSA-44 signing key
//! ... -- manifest-revoke <master seed> <master key type>   a revocation manifest
//! ```
//!
//! A seed is a family seed (`s…`); the key type travels apart from it, as in
//! `xrpld`'s `key_type`. Commands without a key type read it as a dilithium
//! seed. The keys are throwaway test keys; a validator token holds its
//! signing key's secret.

use serde_json::{json, Map, Value};
use xrpl_core::address::{encode_key_token, KeyToken};
use xrpl_core::codec::{decode_transaction_binary, encode_for_signing, encode_transaction_json};
use xrpl_core::crypto::pq_key::{self, AccountReference, PqKeys, PqPublicKeyEntry};
use xrpl_core::crypto::{
    dilithium, sign_for_multisigning, sign_payment_channel_claim, sign_transaction,
    verify_transaction, verify_transaction_with_keys, KeyType, Keypair, Seed, SignatureCheck,
};
use xrpl_core::hashes::{keylet, transaction_id};
use xrpl_core::ledger::{
    transaction_tree_hash, verify_ledger_response, witness_separated_blob,
};
use xrpl_core::transaction::{batch, cost, pq_key_set};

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

/// The keys of a seed of the named type (`secp256k1`, `ed25519`, `dilithium`).
fn typed_keys(seed: &str, key_type: &str) -> Result<Keypair> {
    let key_type = match key_type {
        "secp256k1" => KeyType::Secp256k1,
        "ed25519" => KeyType::Ed25519,
        "dilithium" => KeyType::Dilithium,
        other => return Err(format!("unknown key type {other}").into()),
    };
    Ok(Keypair::from_seed(&Seed::from_base58_with_type(seed, key_type)?)?)
}

fn arg(args: &[String], i: usize, what: &str) -> Result<String> {
    args.get(i)
        .cloned()
        .ok_or_else(|| format!("missing argument: {what}").into())
}

fn check_name(check: &SignatureCheck) -> String {
    match check {
        SignatureCheck::Valid => "Valid".into(),
        SignatureCheck::Invalid => "Invalid".into(),
        SignatureCheck::Unresolved { key_ids } => format!(
            "Unresolved({})",
            key_ids.iter().map(hex::encode_upper).collect::<Vec<_>>().join(",")
        ),
        _ => "unknown".into(),
    }
}

/// A signed transaction, with what the referee compares.
fn signed_json(signed: &Value, own_keys: &[Vec<u8>]) -> Result<Value> {
    let blob = encode_transaction_json(signed)?;
    let with_keys = verify_transaction_with_keys(signed, &PqKeys::new(own_keys.to_vec()))?;
    let without_keys = verify_transaction_with_keys(signed, &PqKeys::default())?;
    Ok(json!({
        "tx_json": signed,
        "tx_blob": hex::encode_upper(&blob),
        "hash": transaction_id(&blob).to_string(),
        "signing_pub_key": signed.get("SigningPubKey").cloned().unwrap_or(Value::Null),
        "check_with_own_key": check_name(&with_keys),
        "check_without_keys": check_name(&without_keys),
        "stored_blob": hex::encode_upper(witness_separated_blob(&blob)?),
    }))
}

/// `tx` with the fields of `extra` added.
fn merged(mut tx: Value, extra: &Value) -> Value {
    if let (Some(obj), Some(more)) = (tx.as_object_mut(), extra.as_object()) {
        for (k, v) in more {
            obj.insert(k.clone(), v.clone());
        }
    }
    tx
}

fn pq_extra(keys: &Keypair) -> Result<Value> {
    let id = pq_key::key_id(keys.public_key())?;
    Ok(json!({
        "key_id": hex::encode_upper(id),
        "reference": hex::encode_upper(pq_key::account_reference(&id)),
        "pq_entry_index": keylet::pq_public_key(&id).to_string(),
        "key_form_len": pq_key::KEY_FORM_LEN,
    }))
}

/// Standard base64 with padding (RFC 4648 §4), as `xrpld`'s `base64Decode`
/// reads a validator token and the manifest inside it.
fn base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let digit = |sextet: u32| {
        let at = usize::try_from(sextet & 63).unwrap_or(0);
        char::from(ALPHABET.get(at).copied().unwrap_or(b'A'))
    };
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = |i: usize| u32::from(chunk.get(i).copied().unwrap_or(0));
        let n = (b(0) << 16) | (b(1) << 8) | b(2);
        out.push(digit(n >> 18));
        out.push(digit(n >> 12));
        out.push(if chunk.len() > 1 { digit(n >> 6) } else { '=' });
        out.push(if chunk.len() > 2 { digit(n) } else { '=' });
    }
    out
}

/// A key's public parts: hex, its node-public token (as `[validators]` lists
/// it), and for an ML-DSA-44 key its key id and both references.
fn public_json(keys: &Keypair) -> Result<Value> {
    let public_key = keys.public_key();
    let mut out = Map::new();
    out.insert("address".into(), json!(keys.classic_address()));
    out.insert("public_key".into(), json!(hex::encode_upper(public_key)));
    out.insert("public_key_len".into(), json!(public_key.len()));
    out.insert(
        "node_public".into(),
        json!(encode_key_token(KeyToken::NodePublic, public_key)?.as_str()),
    );
    if public_key.len() == dilithium::PUBLIC_KEY_LEN {
        let id = pq_key::key_id(public_key)?;
        out.insert("key_id".into(), json!(hex::encode_upper(id)));
        out.insert(
            "account_reference".into(),
            json!(hex::encode_upper(pq_key::account_reference(&id))),
        );
        out.insert(
            "validator_reference".into(),
            json!(hex::encode_upper(pq_key::validator_reference(public_key)?)),
        );
        out.insert(
            "pq_entry_index".into(),
            json!(keylet::pq_public_key(&id).to_string()),
        );
    }
    Ok(Value::Object(out))
}

/// One `<seed>:<key type>:<account>:<key|ref>` of `batch-signers`.
fn batch_signer(batch_tx: &Value, spec: &str) -> Result<xrpl_core::transaction::models::BatchSigner> {
    let parts: Vec<&str> = spec.split(':').collect();
    let [seed, key_type, account, mode] = parts.as_slice() else {
        return Err(format!("a signer is <seed>:<key type>:<account>:<key|ref>, got {spec}").into());
    };
    let keys = typed_keys(seed, key_type)?;
    Ok(match *mode {
        "key" => batch::sign_batch_as(batch_tx, account, &keys)?,
        "ref" => batch::sign_batch_as(batch_tx, account, &AccountReference::new(keys)?)?,
        other => return Err(format!("signer mode is key or ref, got {other}").into()),
    })
}

fn run(args: &[String]) -> Result<Value> {
    let cmd = arg(args, 1, "command")?;
    match cmd.as_str() {
        "keys-as" => public_json(&typed_keys(&arg(args, 2, "seed")?, &arg(args, 3, "key type")?)?),
        "sign-as" => {
            let keys = typed_keys(&arg(args, 2, "seed")?, &arg(args, 3, "key type")?)?;
            let tx: Value = serde_json::from_str(&arg(args, 4, "tx json")?)?;
            signed_json(&sign_transaction(&tx, &keys)?, &[])
        }
        "sign-raw" => {
            // Signs exactly the fields given, whatever SigningPubKey holds: for transactions
            // xrpld must refuse (a key form or a validator reference as SigningPubKey).
            let keys = typed_keys(&arg(args, 2, "seed")?, &arg(args, 3, "key type")?)?;
            let tx: Value = serde_json::from_str(&arg(args, 4, "tx json")?)?;
            let signature = keys.sign_signing_data(&encode_for_signing(&tx)?)?;
            let signed = merged(tx, &json!({"TxnSignature": hex::encode_upper(signature)}));
            let blob = encode_transaction_json(&signed)?;
            Ok(json!({
                "tx_json": signed,
                "tx_blob": hex::encode_upper(&blob),
                "hash": transaction_id(&blob).to_string(),
            }))
        }
        "multisign" => {
            // Every signer signs the transaction with an empty SigningPubKey; the Signers go in
            // ascending account-ID order, as xrpld requires.
            let tx = merged(
                serde_json::from_str(&arg(args, 2, "tx json")?)?,
                &json!({"SigningPubKey": ""}),
            );
            let mut entries = Vec::new();
            for spec in args.get(3..).unwrap_or_default() {
                let parts: Vec<&str> = spec.split(':').collect();
                let [seed, key_type, mode] = parts.as_slice() else {
                    return Err(format!("a signer is <seed>:<key type>:<key|ref>, got {spec}").into());
                };
                let keys = typed_keys(seed, key_type)?;
                let account = keys.classic_address();
                let entry = match *mode {
                    "key" => sign_for_multisigning(&tx, &account, &keys)?,
                    "ref" => sign_for_multisigning(&tx, &account, &AccountReference::new(keys)?)?,
                    other => return Err(format!("signer mode is key or ref, got {other}").into()),
                };
                entries.push((xrpl_core::address::decode_account_id(&account)?, json!({ "Signer": entry })));
            }
            entries.sort_by_key(|(id, _)| *id);
            let signed = merged(
                tx,
                &json!({"Signers": entries.into_iter().map(|(_, e)| e).collect::<Vec<_>>()}),
            );
            signed_json(&signed, &[])
        }
        "encode" => {
            let tx: Value = serde_json::from_str(&arg(args, 2, "tx json")?)?;
            let blob = encode_transaction_json(&tx)?;
            Ok(json!({
                "tx_blob": hex::encode_upper(&blob),
                "hash": transaction_id(&blob).to_string(),
            }))
        }
        "batch-signers" => {
            let mut batch_tx: Value = serde_json::from_str(&arg(args, 2, "batch json")?)?;
            let signers = args
                .get(3..)
                .unwrap_or_default()
                .iter()
                .map(|spec| batch_signer(&batch_tx, spec))
                .collect::<Result<Vec<_>>>()?;
            batch::add_batch_signers(&mut batch_tx, signers)?;
            Ok(json!({ "tx_json": batch_tx }))
        }
        "channel-claim" => {
            let keys = typed_keys(&arg(args, 2, "seed")?, &arg(args, 3, "key type")?)?;
            let channel = arg(args, 4, "channel id")?;
            let drops: u64 = arg(args, 5, "drops")?.parse()?;
            Ok(json!({
                "signature": sign_payment_channel_claim(&channel, drops, &keys)?,
                "public_key": hex::encode_upper(keys.public_key()),
            }))
        }
        "validator-token" => {
            // xrpld reads [validator_token] as base64 of {"manifest": base64, "validation_secret_key":
            // hex}, and takes a 2560-byte secret for [validator_key_type] dilithium; the manifest's
            // signing key must be the secret's public key (ValidatorKeys.cpp:70-104, Manifest.cpp:284-325).
            let master = typed_keys(&arg(args, 2, "master seed")?, &arg(args, 3, "master key type")?)?;
            let signing = Keypair::from_seed(&seed(&arg(args, 4, "signing seed")?)?)?;
            let sequence: u32 = arg(args, 5, "sequence")?.parse()?;
            let bytes = xrpl_core::manifest::sign_manifest(&master, &signing, sequence, None)?;
            let token = json!({
                "manifest": base64(&bytes),
                "validation_secret_key": hex::encode_upper(signing.private_key()),
            });
            Ok(json!({
                "validator_token": base64(token.to_string().as_bytes()),
                "manifest": hex::encode_upper(&bytes),
                "manifest_len": bytes.len(),
                "verify": xrpl_core::manifest::verify_manifest(&bytes)?,
                "sequence": sequence,
                "master": public_json(&master)?,
                "signing": public_json(&signing)?,
                "master_entry_index": keylet::manifest(master.public_key()).to_string(),
                "signing_entry_index": keylet::manifest(signing.public_key()).to_string(),
            }))
        }
        "manifest-revoke" => {
            let master = typed_keys(&arg(args, 2, "master seed")?, &arg(args, 3, "master key type")?)?;
            let bytes = xrpl_core::manifest::revoke_master_key(&master)?;
            Ok(json!({
                "manifest": hex::encode_upper(&bytes),
                "manifest_len": bytes.len(),
                "verify": xrpl_core::manifest::verify_manifest(&bytes)?,
                "decoded": xrpl_core::manifest::decode_manifest(&bytes)?,
                "master_entry_index": keylet::manifest(master.public_key()).to_string(),
            }))
        }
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
        "sign-ref" => {
            let keys = Keypair::from_seed(&seed(&arg(args, 2, "seed")?)?)?;
            let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
            let signed = sign_transaction(&tx, &AccountReference::new(keys.clone())?)?;
            Ok(merged(
                signed_json(&signed, &[keys.public_key().to_vec()])?,
                &pq_extra(&keys)?,
            ))
        }
        "msign-ref" => {
            let keys = Keypair::from_seed(&seed(&arg(args, 2, "seed")?)?)?;
            let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
            let entry = sign_for_multisigning(
                &tx,
                &keys.classic_address(),
                &AccountReference::new(keys.clone())?,
            )?;
            Ok(json!({ "Signer": entry }))
        }
        "pqkeyset-a" => {
            let keys = Keypair::from_seed(&seed(&arg(args, 2, "seed")?)?)?;
            let fields: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
            let account = fields.get("Account").and_then(Value::as_str).ok_or("no Account")?;
            let tx = merged(pq_key_set::publish_key(account, keys.public_key())?, &fields);
            let signed = pq_key_set::sign_with_published_key(&tx, &keys)?;
            pq_key_set::check_pq_key_set(&signed)?;
            Ok(merged(signed_json(&signed, &[])?, &pq_extra(&keys)?))
        }
        "pqkeyset-b" => {
            let pq = Keypair::from_seed(&seed(&arg(args, 2, "pq seed")?)?)?;
            let sender = typed_keys(&arg(args, 3, "sender seed")?, &arg(args, 4, "sender key type")?)?;
            let fields: Value = serde_json::from_str(&arg(args, 5, "tx json")?)?;
            let account = fields.get("Account").and_then(Value::as_str).ok_or("no Account")?;
            let tx = merged(
                merged(pq_key_set::publish_key(account, pq.public_key())?, &fields),
                &json!({"SigningPubKey": hex::encode_upper(sender.public_key())}),
            );
            let proven = pq_key_set::add_pq_key_signature(&tx, &pq)?;
            let signed = sign_transaction(&proven, &sender)?;
            pq_key_set::check_pq_key_set(&signed)?;
            let checks = json!({
                "verify": verify_transaction(&signed)?,
                "pq_key_signature_verifies": pq_key_set::verify_pq_key_signature(&signed)?,
            });
            Ok(merged(merged(signed_json(&signed, &[])?, &pq_extra(&pq)?), &checks))
        }
        "pqdelete" => {
            let keys = typed_keys(&arg(args, 2, "seed")?, &arg(args, 3, "key type")?)?;
            let fields: Value = serde_json::from_str(&arg(args, 4, "tx json")?)?;
            let account = fields.get("Account").and_then(Value::as_str).ok_or("no Account")?;
            let key_id: [u8; 20] = hex::decode(arg(args, 5, "key id hex")?.trim())?
                .try_into()
                .map_err(|_| "a key id is 20 bytes")?;
            let tx = merged(pq_key_set::delete_key(account, &key_id)?, &fields);
            pq_key_set::check_pq_key_set(&tx)?;
            signed_json(&sign_transaction(&tx, &keys)?, &[])
        }
        "verify-entry" => {
            let blob = hex::decode(arg(args, 2, "blob hex")?.trim())?;
            let node: Value = serde_json::from_str(&arg(args, 3, "node json")?)?;
            let entry = PqPublicKeyEntry::from_json(&node)?;
            let tx = decode_transaction_binary(&blob)?;
            let lookup = |id: &[u8; 20]| entry.key_for(id).map(|_| entry.clone());
            Ok(json!({
                "check": check_name(&verify_transaction_with_keys(&tx, &lookup)?),
                "entry_key_type": entry.key_type,
                "entry_key_len": entry.key.len(),
                "hash": transaction_id(&blob).to_string(),
            }))
        }
        "fee" => {
            let base: u64 = arg(args, 2, "base fee")?.parse()?;
            let tx: Value = serde_json::from_str(&arg(args, 3, "tx json")?)?;
            Ok(json!({ "fee_drops": cost::transaction_fee_drops(&tx, 0, base, 0)? }))
        }
        "strip" => {
            let blob = hex::decode(arg(args, 2, "blob hex")?.trim())?;
            let stored = witness_separated_blob(&blob)?;
            Ok(json!({
                "stored_blob": hex::encode_upper(&stored),
                "stored_hash": transaction_id(&stored).to_string(),
                "hash": transaction_id(&blob).to_string(),
            }))
        }
        "ledger-verify" => {
            let text = std::fs::read_to_string(arg(args, 2, "ledger json file")?)?;
            let answer: Value = serde_json::from_str(&text)?;
            let answer = answer.get("result").unwrap_or(&answer);
            let ledger = verify_ledger_response(answer)?;
            let old_rule = transaction_tree_hash(
                ledger
                    .transactions
                    .iter()
                    .map(|t| (t.tx_blob.as_slice(), t.meta.as_slice())),
            )?;
            let txs: Vec<Value> = ledger
                .transactions
                .iter()
                .map(|t| {
                    let json = t.tx_json().unwrap_or(Value::Null);
                    json!({
                        "id": t.id.to_string(),
                        "type": json.get("TransactionType").cloned().unwrap_or(Value::Null),
                        "signatures_omitted": t.signatures_omitted,
                        "blob_hashes_to_id": transaction_id(&t.tx_blob) == t.id,
                        "has_TxnSignature": json.get("TxnSignature").is_some(),
                        "has_Signers": json.get("Signers").is_some(),
                    })
                })
                .collect();
            Ok(json!({
                "verified": true,
                "ledger_hash": ledger.hash.to_string(),
                "ledger_index": ledger.header.ledger_index,
                "transaction_hash": ledger.header.transaction_hash.to_string(),
                "old_rule_root": old_rule.to_string(),
                "old_rule_matches": old_rule == ledger.header.transaction_hash,
                "omitted": ledger.transactions.iter().filter(|t| t.signatures_omitted).count(),
                "transactions": txs,
            }))
        }
        "manifest" => {
            let master = Keypair::from_seed(&seed(&arg(args, 2, "master seed")?)?)?;
            let signing = Keypair::from_seed(&seed(&arg(args, 3, "signing seed")?)?)?;
            let sequence: u32 = arg(args, 4, "sequence")?.parse()?;
            let bytes = xrpl_core::manifest::sign_manifest(&master, &signing, sequence, None)?;
            Ok(json!({
                "manifest": hex::encode_upper(&bytes),
                "manifest_len": bytes.len(),
                "verify": xrpl_core::manifest::verify_manifest(&bytes)?,
                "master_public_key": hex::encode_upper(master.public_key()),
                "signing_public_key": hex::encode_upper(signing.public_key()),
                "master_account": master.classic_address(),
                "master_entry_index": keylet::manifest(master.public_key()).to_string(),
                "signing_entry_index": keylet::manifest(signing.public_key()).to_string(),
            }))
        }
        other => Err(format!(
            "unknown command {other}: keygen | derive | sign | msign | verify | sign-ref | \
             msign-ref | pqkeyset-a | pqkeyset-b | pqdelete | verify-entry | fee | strip | \
             ledger-verify | manifest | keys-as | sign-as | sign-raw | \
             multisign | encode | batch-signers | channel-claim | validator-token | \
             manifest-revoke"
        )
        .into()),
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
