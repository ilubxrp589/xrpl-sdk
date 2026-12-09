//! # Halcyon XRPL SDK
//!
//! A Rust SDK for the [XRP Ledger](https://xrpl.org): create wallets, build,
//! sign and submit transactions, query `rippled` over HTTP or WebSocket, and
//! work with every XRPL data type. Signatures, hashes, the binary codec and
//! ledger entry IDs are checked byte for byte against `rippled` itself (see
//! [How it is checked](#how-it-is-checked)).
//!
//! This crate (`halcyon-xrpl-sdk` on crates.io, `xrpl_sdk` in code) is the one
//! most applications need. It is built from two smaller crates and re-exports
//! everything in them:
//!
//! | Crate (crates.io) | In code | What it holds |
//! |---|---|---|
//! | `halcyon-xrpl-core` | `xrpl_core` | Types, binary codec, keys and signing, hashes and ledger entry IDs, utilities. No networking. Types and crypto build without `std`. |
//! | `halcyon-xrpl-client` | `xrpl_client` | The [`Client`] trait over HTTP JSON-RPC, WebSocket and browser WebSocket (wasm); typed requests and responses; the Testnet/Devnet faucet. |
//! | `halcyon-xrpl-sdk` | `xrpl_sdk` | [`Wallet`], autofill + sign + submit in one call, and everything above. |
//!
//! ## Install
//!
//! ```toml
//! [dependencies]
//! halcyon-xrpl-sdk = "0.9"
//! tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
//! serde_json = "1"
//! ```
//!
//! ## Quick start: a funded Testnet wallet and a payment
//!
//! [`generate_faucet_wallet`] makes a new wallet on this machine and asks the
//! Testnet faucet to fund it. Only the address is sent; the seed never leaves.
//! [`sign_and_submit`] fills in `Sequence`, `Fee` and `LastLedgerSequence`,
//! signs, submits, and waits until a validated ledger includes the
//! transaction.
//!
//! ```no_run
//! use xrpl_sdk::*;
//!
//! # #[cfg(not(feature = "http"))] fn main() {}
//! # #[cfg(feature = "http")]
//! #[tokio::main]
//! async fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let wallet = generate_faucet_wallet(FaucetNetwork::Testnet).await?;
//!     let client = XrplHttpClient::new(FaucetNetwork::Testnet.rpc_url())?;
//!
//!     let payment = models::Payment::new(
//!         wallet.classic_address(),
//!         "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
//!         Amount::xrp(utils::xrp_to_drops("1.5")?)?, // 1,500,000 drops
//!     );
//!     let result = sign_and_submit(&client, &payment, &wallet).await?;
//!
//!     let meta = result.meta.as_ref().expect("a validated transaction has metadata");
//!     println!("result: {}", meta.transaction_result);
//!     for account in utils::get_balance_changes(meta)? {
//!         println!("{}: {:?}", account.account, account.balances);
//!     }
//!     println!("keep this seed to reuse the wallet: {}", wallet.seed().unwrap().as_str());
//!     Ok(())
//! }
//! ```
//!
//! The same program is `examples/testnet_quickstart.rs`:
//! `cargo run --example testnet_quickstart`.
//!
//! ## Wallets and signing
//!
//! A [`Wallet`] is a key pair and its address. New wallets use Ed25519, as
//! `rippled` does by default; [`Wallet::generate_with_type`] makes secp256k1
//! ones. [`Wallet::from_seed`] restores a wallet from its seed (`s…`), and
//! [`Wallet::seed`] gives the seed of a wallet made from one. Private keys and
//! seeds are wiped from memory when dropped and never shown by `Debug` (the
//! limits of that, and what is signed how, are in
//! [docs/CRYPTO.md](https://github.com/ilubxrp589/xrpl-sdk/blob/main/docs/CRYPTO.md)).
//!
//! Signing needs no network. This example signs a payment and checks the
//! result against `rippled` 3.4.1, which signed the same transaction with the
//! same (public, test-only) seed and reported this hash:
//!
//! ```
//! use xrpl_sdk::*;
//!
//! let wallet = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
//! assert_eq!(wallet.classic_address(), "rLUEXYuLiQptky37CqLcm9USQpPiz5rkpD");
//!
//! let tx = serde_json::json!({
//!     "TransactionType": "Payment",
//!     "Account": wallet.classic_address(),
//!     "Destination": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
//!     "Amount": "1000000",
//!     "Fee": "12",
//!     "Sequence": 1,
//!     "Flags": 0,
//! });
//! let signed = wallet.sign(&tx)?; // signed JSON, the blob for `submit`, and the ID
//! assert_eq!(
//!     signed.hash.to_string(),
//!     "05DD129B3CBA984E7DEB24FA2522C9DA9AAF4A518F1A01C78F2BD35B46298BF3",
//! );
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! ### Keys that stay in an HSM, a KMS or a hardware wallet
//!
//! Anything that signs as `rippled` verifies can sign: implement
//! [`SigningKey`] for a key you reach synchronously (an HSM, a hardware
//! wallet) or [`AsyncSigningKey`] for a remote one (a cloud KMS, a signing
//! service), and pass it wherever a [`Wallet`] goes: [`sign`],
//! [`sign_async`], [`sign_and_submit`], [`sign_for_multisigning`], batch,
//! loan co-signing and channel-claim signing. A secp256k1 signature with a high S (as AWS KMS
//! returns half the time) is turned into the low-S form `rippled` requires,
//! and a remote key's signature is checked against its public key before
//! anything is submitted. `examples/remote_signer.rs` signs and submits
//! through a stand-in remote key: `cargo run --example remote_signer`.
//!
//! ### Multi-signing
//!
//! Each signer signs the same transaction with
//! [`Wallet::sign_for_multisigning`]; [`wallet::collect_signers`] puts the
//! signatures in the order `rippled` requires (by account ID, which is not the
//! order of the addresses as text) and clears `SigningPubKey`:
//!
//! ```
//! use xrpl_sdk::*;
//! use xrpl_sdk::wallet::collect_signers;
//!
//! let (alice, bob) = (Wallet::generate(), Wallet::generate());
//! let mut tx = serde_json::json!({
//!     "TransactionType": "Payment",
//!     "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", // has a SignerList of Alice and Bob
//!     "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
//!     "Amount": "1000000",
//!     "Fee": "30", // (1 + number of signers) × the 10-drop base fee
//!     "Sequence": 7,
//!     "SigningPubKey": "",
//! });
//! let signatures = vec![alice.sign_for_multisigning(&tx)?, bob.sign_for_multisigning(&tx)?];
//! collect_signers(&mut tx, signatures)?;
//! let blob = hex::encode_upper(encode_transaction_json(&tx)?);
//! # assert_eq!(tx["Signers"].as_array().unwrap().len(), 2);
//! # let _ = blob;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! ## Building transactions
//!
//! Transactions are `serde_json::Value`s in the same JSON `rippled` and
//! xrpl.js use, so every one of the 86 transaction types in `rippled` 3.5.0
//! works, including `Batch`, `DelegateSet`, `MPToken*`, `Credential*`,
//! `Vault*` and `Loan*`. The codec refuses fields it does not know, as
//! `rippled` does, instead of dropping them.
//!
//! Or use the typed models ([`models`]): a struct for each of the 86 types,
//! generated from `rippled`'s definitions, with every field and every flag
//! as a constant: `new` takes the required fields, `with_…` sets the others,
//! and `validate` runs `rippled`'s checks that need no ledger (signing runs
//! it too). `to_json` gives the JSON to autofill, sign and submit:
//!
//! ```
//! use xrpl_sdk::{models::{Payment, TrustSet, TrustSetFlags}, Amount, TxModel};
//!
//! let pay = Payment::new("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", Amount::Xrp(2_000_000))
//!     .with_destination_tag(77u32);
//! assert_eq!(pay.to_json()?["DestinationTag"], 77);
//!
//! // Flags are typed per transaction type: a flag of another type does not compile.
//! let line = TrustSet::new("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh")
//!     .with_limit_amount(Amount::token("1000", "USD", "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe")?)
//!     .with_flags(TrustSetFlags::SET_NO_RIPPLE);
//! assert_eq!(line.to_json()?["LimitAmount"]["value"], "1000");
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! ### Batch: several transactions at once
//!
//! A `Batch` (XLS-56) applies up to eight transactions together, from one
//! or several accounts: all or nothing, only one, until one fails, or each
//! independently. [`Client::autofill`] numbers the inner transactions and
//! prices the batch; every other account involved approves it with
//! [`Wallet::sign_batch`]; the outer account signs and submits it as usual.
//!
//! ```no_run
//! use xrpl_sdk::*;
//!
//! # #[cfg(feature = "http")]
//! # async fn run(client: &XrplHttpClient, alice: &Wallet, bob: &Wallet) -> Result<(), Box<dyn std::error::Error>> {
//! // Alice pays Bob 5 XRP and Bob pays Alice 2 XRP, all or nothing.
//! let pay_bob: Tx = models::Payment::new(alice.classic_address(), bob.classic_address(), Amount::Xrp(5_000_000)).into();
//! let pay_alice: Tx = models::Payment::new(bob.classic_address(), alice.classic_address(), Amount::Xrp(2_000_000)).into();
//! let batch_tx = models::Batch::new(alice.classic_address(), vec![pay_bob, pay_alice])
//!     .with_flags(models::BatchFlags::ALL_OR_NOTHING);
//!
//! let mut tx = batch_tx.to_json()?;
//! client.autofill(&mut tx).await?;                         // inner sequences and the batch fee
//! let approval = bob.sign_batch(&tx)?;                       // Bob approves
//! batch::add_batch_signers(&mut tx, vec![approval])?;
//! let signed = alice.sign(&tx)?;                            // Alice signs the batch
//! client.submit_and_wait(&signed.tx_blob).await?;                 // the Batch itself succeeded
//! // Each inner transaction that applied is on the ledger under its ID; one
//! // that failed is in no ledger (`tx` answers `txnNotFound`).
//! for id in batch::inner_transaction_ids(&tx)? {
//!     let applied = client.tx(&id.to_string()).await.is_ok();
//!     println!("inner transaction {id}: {}", if applied { "applied" } else { "not applied" });
//! }
//! # Ok(()) }
//! ```
//!
//! ### Lending: a loan both parties sign
//!
//! A `LoanSet` (XLS-66) opens a loan between a borrower and the owner of the
//! loan broker that lends from a vault. One of them sends it; the other, the
//! counterparty, approves it inside the same transaction with a
//! `CounterpartySignature` ([`Wallet::sign_as_counterparty`], or
//! [`Wallet::sign_for_counterparty`] and [`loan::add_counterparty_signers`]
//! for a counterparty with a signer list). The counterparty signs the final
//! `Sequence`, `Fee` and the sender's `SigningPubKey`, so autofill first.
//! [`loan`] explains the signing rules (the prefixes `fixCleanup3_4_0`
//! introduced) and `examples/lending.rs` runs a loan from start to finish on
//! Devnet.
//!
//! ```no_run
//! use xrpl_sdk::*;
//!
//! # #[cfg(feature = "http")]
//! # async fn run(client: &XrplHttpClient, alice: &Wallet, carol: &Wallet, broker_id: Hash256) -> Result<(), Box<dyn std::error::Error>> {
//! // Carol borrows 10 XRP from the broker Alice owns.
//! let mut tx = models::LoanSet::new(carol.classic_address(), broker_id, "10000000").to_json()?;
//! client.autofill(&mut tx).await?;                            // the Fee includes Alice's signature
//! tx["SigningPubKey"] = serde_json::json!(carol.public_key_hex()); // Alice signs it too
//! let rules = client.counterparty_signing_rules().await?;     // SigningRules::Current on public networks
//! let approved = alice.sign_as_counterparty(&tx, rules)?;     // Alice approves
//! let signed = carol.sign(&approved)?;                        // Carol signs, and sends it
//! client.submit_and_wait(&signed.tx_blob).await?;
//! # Ok(()) }
//! ```
//!
//! ## Submitting, and what can go wrong
//!
//! | Function | What it does |
//! |---|---|
//! | [`sign_and_submit`] | autofill, sign (with any key), submit, wait for the final outcome |
//! | [`Wallet::sign`], [`sign`], [`sign_async`] | sign; returns the signed JSON, the blob and the ID |
//! | [`Client::autofill`] | fill `Sequence`, `Fee` (capped), `LastLedgerSequence` and `NetworkID` where missing |
//! | [`Client::autofill_for_multisigning`] | the same, with the fee for a number of signers |
//! | [`Client::submit`] | submit a signed blob once; the answer is preliminary |
//! | [`Client::submit_and_wait`] | submit, then wait until it is validated or provably in no ledger |
//!
//! [`Client::submit_and_wait`], and so [`sign_and_submit`], answers only
//! with a final outcome:
//!
//! | Outcome | Meaning | Sign a replacement? |
//! |---|---|---|
//! | `Ok(result)` | validated with `tesSUCCESS` | no need |
//! | [`ClientError::TransactionClaimed`] | validated with a `tec`: failed, fee charged (`result` holds the transaction) | yes |
//! | [`ClientError::TransactionFailed`] | malformed (`tem`), or refused (`tef`, `tel`) and in no ledger | yes |
//! | [`ClientError::TransactionExpired`] | its `LastLedgerSequence` is validated and no ledger holds it | yes |
//! | [`ClientError::OutcomeUnknown`] | sent, but the outcome could not be learned | **not yet**: look it up by `hash` first |
//! | [`ClientError::FeeTooHigh`] (from autofill) | the fee would pass the client's cap (2 XRP unless set with `with_max_fee_drops`) | nothing was sent |
//!
//! [`Client::submit`] sorts the server's *preliminary* result into a
//! [`ClientError`] (`tec` → [`ClientError::TransactionClaimed`], `tem`/`tef`/most
//! `tel` → [`ClientError::TransactionFailed`], `ter`/`telINSUF_FEE_P`/`telCAN_NOT_QUEUE…`
//! → [`ClientError::TransactionRetry`]). Only a `tem` is final there: a
//! transaction that got `tec` or `terQUEUED` can still succeed, so never sign
//! a replacement on a preliminary result alone.
//!
//! ## Querying the ledger
//!
//! [`XrplHttpClient`] and [`XrplWsClient`] implement the same [`Client`]
//! trait, so code written against one works with the other. Bring the trait
//! into scope (`use xrpl_sdk::*` does) to call its methods.
//!
//! ```no_run
//! use xrpl_sdk::*;
//!
//! # #[cfg(feature = "http")]
//! # async fn run() -> Result<(), ClientError> {
//! let client = XrplHttpClient::new("https://xrplcluster.com")?;
//!
//! // A method with typed arguments and response.
//! let info = client.account_info("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", LedgerIndex::Validated).await?;
//! println!("{}, sequence {}", info.account_data.balance, info.account_data.sequence);
//!
//! // Any typed request, by value.
//! let fee = client.request(&requests::FeeRequest::new()).await?;
//! println!("open ledger fee: {} drops", fee.drops.open_ledger_fee);
//!
//! // Every page of a paginated request, following `marker`.
//! let lines = client
//!     .request_all(requests::AccountLinesRequest::new("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh").with_limit(400u32))
//!     .await?;
//! println!("{} trust lines", lines.len());
//!
//! // Every public rippled method has a typed request (see `requests`).
//! let book = client.request(&requests::BookChangesRequest::new(LedgerIndex::Validated)).await?;
//! for change in &book.changes {
//!     println!("{} / {}: close {}", change.currency_a, change.currency_b, change.close);
//! }
//!
//! // Or any method at all, as JSON.
//! let state = client.raw_request("server_state", serde_json::json!({})).await?;
//! println!("{}", state["state"]["server_state"]);
//! # Ok(()) }
//! ```
//!
//! ### Simulate before you submit
//!
//! [`Client::simulate`] runs a transaction against the open ledger and
//! returns the result and metadata it would have, without signing or
//! sending anything (rippled 2.4+):
//!
//! ```no_run
//! use xrpl_sdk::*;
//!
//! # #[cfg(feature = "http")]
//! # async fn run() -> Result<(), ClientError> {
//! let client = XrplHttpClient::new("https://xrplcluster.com")?;
//! let outcome = client
//!     .simulate(&serde_json::json!({
//!         "TransactionType": "Payment",
//!         "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
//!         "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
//!         "Amount": "1000000",
//!     }))
//!     .await?;
//! println!("would be {}", outcome.engine_result); // e.g. tesSUCCESS or tecUNFUNDED_PAYMENT
//! # Ok(()) }
//! ```
//!
//! ## Streaming over WebSocket
//!
//! ```no_run
//! use xrpl_sdk::*;
//!
//! # #[cfg(feature = "ws")]
//! # async fn run() -> Result<(), ClientError> {
//! let ws = XrplWsClient::connect("wss://xrplcluster.com").await?;
//! let mut ledgers = ws.subscribe_ledger().await?;
//! while let Some(event) = ledgers.recv().await {
//!     match event {
//!         WsEvent::Ledger(l) => println!("ledger {} closed with {:?} transactions", l.ledger_index, l.txn_count),
//!         WsEvent::Reconnected => println!("reconnected; subscriptions restored"),
//!         _ => {}
//!     }
//! }
//! # Ok(()) }
//! ```
//!
//! Each `subscribe_*` receiver ([`Subscription`]) hears only its own stream
//! (`subscribe_account` only that account's validated transactions);
//! `events()` hears everything. A receiver that falls behind gets
//! [`WsEvent::Missed`] instead of an error that ends the loop. When the
//! connection drops or goes silent, the client sends [`WsEvent::Disconnected`],
//! reconnects, subscribes again to everything (a refusal is
//! [`WsEvent::ResubscribeFailed`]) and sends [`WsEvent::Reconnected`];
//! dropping the client closes the connection. Every `rippled` stream arrives
//! as a typed [`WsEvent`] (checked against messages recorded from mainnet):
//! subscribe with `subscribe_ledger`,
//! `subscribe_transactions` (each transaction a typed [`Tx`]),
//! `subscribe_transactions_proposed`, `subscribe_account`,
//! `subscribe_validations`, `subscribe_server`, `subscribe_consensus`,
//! `subscribe_book_changes`, `subscribe_manifests`, `subscribe_order_book`
//! (with the book's current offers), or `subscribe` with any parameters.
//!
//! ## Without async: the blocking client
//!
//! [`BlockingClient`] gives every method as a plain call, for scripts and
//! tools without an async runtime:
//!
//! ```no_run
//! use xrpl_sdk::*;
//!
//! # #[cfg(not(feature = "http"))] fn main() {}
//! # #[cfg(feature = "http")]
//! fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let client = BlockingClient::new("https://xrplcluster.com")?;
//!     let info = client.account_info("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", LedgerIndex::Validated)?;
//!     println!("{}", info.account_data.balance);
//!     Ok(())
//! }
//! ```
//!
//! ## Cookbook
//!
//! Runnable recipes, each with its own funded Testnet wallets (Devnet
//! wallets for `vault` and `lending`, whose amendments are only on Devnet so
//! far; `cargo run --example <name>` in the repository), each run on its
//! network before release:
//!
//! | Recipe | Shows |
//! |---|---|
//! | `testnet_quickstart` | a funded wallet, a payment, its hash and balance changes |
//! | `issue_token` | issuing a token: DefaultRipple, trust lines, issuing, paying holder to holder |
//! | `nft_marketplace` | minting with a transfer fee, selling, reselling, the royalty |
//! | `dex_order` | an order, the order book, taking it, cancelling |
//! | `amm` | an AMM pool, a trade against it |
//! | `escrow` | XRP locked until a time, then released |
//! | `checks` | writing a check, cashing part of it |
//! | `payment_channel` | a channel paid with off-ledger signed claims |
//! | `multisign` | a signer list and a multi-signed transaction |
//! | `batch` | two accounts' payments in one all-or-nothing Batch |
//! | `mpt` | a Multi-Purpose Token: create, opt in, send |
//! | `vault` | a single-asset vault: deposit for shares, withdraw, redeem, delete (Devnet) |
//! | `lending` | a loan from start to finish, co-signed by the broker's owner (Devnet) |
//! | `blocking` | all of it without async |
//! | `watch_streams` | live mainnet ledgers, trading and validations |
//!
//! ## Command line
//!
//! `cargo install halcyon-xrpl-cli` installs `hxrpl`: wallets and the
//! faucet, account queries, signing and sending, transaction hashes and
//! ledger entry IDs, order books and live streams, from a terminal. It uses
//! Testnet unless told otherwise, needs `--yes` to send on mainnet, and reads
//! seeds only from `XRPL_SEED` or a file.
//!
//! ## Hashes and ledger entry IDs
//!
//! [`hash_signed_tx`] and [`hash_signed_tx_blob`] give a transaction's ID
//! before it is submitted. [`keylet`] gives the ID of any ledger entry, for
//! `ledger_entry` lookups or to recognise entries in metadata:
//!
//! ```
//! use xrpl_sdk::keylet;
//!
//! let account = keylet::account("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh")?;
//! assert_eq!(account.to_string(), "2B6AC232AA4C4BE41BF49D2459FA4A0347E1B543A4C92FCEE0821C0201E2E9A8");
//!
//! // Order does not matter: a trust line has one ID for both accounts.
//! let a = keylet::trust_line("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "rB5TihdPbKgMrkFqrqUC3yLdE8hhv4BdeY", "USD")?;
//! let b = keylet::trust_line("rB5TihdPbKgMrkFqrqUC3yLdE8hhv4BdeY", "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "USD")?;
//! assert_eq!(a, b);
//! # Ok::<(), xrpl_sdk::CoreError>(())
//! ```
//!
//! ## Utilities
//!
//! [`utils`] holds the conversions an application needs every day. Amounts
//! are computed in exact decimal, never in floating point.
//!
//! | Function | Does |
//! |---|---|
//! | [`utils::xrp_to_drops`], [`utils::drops_to_xrp`] | XRP ↔ drops, refusing more than 6 decimals |
//! | [`utils::ripple_time_to_iso8601`], [`utils::iso8601_to_ripple_time`], [`utils::ripple_time_to_unix`], [`utils::unix_to_ripple_time`] | ledger time (seconds since 2000-01-01) ↔ ISO 8601 / Unix |
//! | [`utils::str_to_hex`], [`utils::hex_to_str`] | text ↔ hex for `Domain`, memos, URIs |
//! | [`utils::percent_to_transfer_rate`], [`utils::decimal_to_quality`] and their inverses | `TransferRate`, `QualityIn` / `QualityOut` |
//! | [`utils::parse_nftoken_id`] | issuer, taxon, transfer fee, flags and sequence of an NFTokenID |
//! | [`utils::get_nftoken_id`] | the NFTokenID a mint created, from its metadata |
//! | [`utils::get_balance_changes`] | every account's balance changes, from metadata |
//!
//! ```
//! use xrpl_sdk::utils;
//!
//! assert_eq!(utils::xrp_to_drops("1.5")?, 1_500_000);
//! assert_eq!(utils::drops_to_xrp(12), "0.000012");
//! assert_eq!(utils::ripple_time_to_iso8601(0), "2000-01-01T00:00:00Z");
//! assert_eq!(utils::percent_to_transfer_rate("0.5%")?, 1_005_000_000);
//! assert_eq!(utils::hex_to_str(&utils::str_to_hex("example.com"))?, "example.com");
//!
//! let nft = utils::parse_nftoken_id("000B0539C35B55AA096BA6D87A6E6C965A6534150DC56E5E12C5D09E0000000C")?;
//! assert_eq!((nft.issuer.as_str(), nft.taxon, nft.transfer_fee), ("rJoxBSzpXhPtAuqFmqxQtGKjA13jUJWthE", 1337, 1337));
//! # Ok::<(), xrpl_sdk::CoreError>(())
//! ```
//!
//! ## Payment channels
//!
//! [`Wallet::sign_payment_channel_claim`] signs a claim off-ledger;
//! [`verify_payment_channel_claim`] checks one, as `rippled`'s
//! `channel_verify` does. The amount is the channel's running total, in drops.
//!
//! ```
//! use xrpl_sdk::*;
//!
//! let channel = "5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3";
//! let source = Wallet::from_seed("sEdSKaCy2JT7JaM7v95H9SxkhP9wS2r")?;
//! let claim = source.sign_payment_channel_claim(channel, 1_000_000)?;
//! assert!(verify_payment_channel_claim(channel, 1_000_000, &claim, &source.public_key_hex())?);
//! assert!(!verify_payment_channel_claim(channel, 2_000_000, &claim, &source.public_key_hex())?);
//! # Ok::<(), xrpl_sdk::CoreError>(())
//! ```
//!
//! ## Feature flags
//!
//! | Crate | Feature | Default | Enables |
//! |---|---|---|---|
//! | `halcyon-xrpl-sdk`, `halcyon-xrpl-client` | `http` | yes | [`XrplHttpClient`], the faucet ([`generate_faucet_wallet`]) and [`BlockingClient`] (`reqwest`) |
//! | | `ws` | yes | [`XrplWsClient`]: subscriptions, `path_find` (`tokio-tungstenite`) |
//! | | `wasm` | no | what every `wasm32-unknown-unknown` build (browser, Node.js, workers) needs: JavaScript's random source and bindings. On `wasm32`, `http` goes through `fetch` and `ws` through JavaScript's `WebSocket` |
//! | `halcyon-xrpl-core` | `std` | yes | the codec, hashes, utilities and JSON support; without it, types and crypto only (`no_std` + `alloc`) |
//! | | `wasm` | no | `wasm32-unknown-unknown` builds and the JavaScript bindings |
//! | all three | `pq` | no | experimental post-quantum keys: ML-DSA-44 (FIPS 204), `KeyType::Dilithium`, and its key tokens, as `rippled`'s unreleased `xrplf/quantum` branch defines them (`ml-dsa`); and UOV (OV-Ip, compressed public key), `KeyType::Uov`, as XRPLF's UOV branches and the AlphaNet test network define it (`halcyon-xrpl-uov`, safe Rust) |
//! | all three | `falcon` | no | experimental post-quantum keys: Falcon-512 (round 3, padded signatures), `KeyType::Falcon`, as XRPLF's unreleased `xrplf/falcon` branch and the AlphaNet test network define them; turns on `pq`; builds C code (PQClean's falcon-padded-512 from liboqs 0.16.0, the code `xrpld` compiles, through `halcyon-xrpl-falcon`), so it needs a C compiler and does not build for `wasm32` |
//!
//! Without `http` and `ws` (`default-features = false`), the client part is
//! the [`Client`] trait with every typed request and response, and nothing
//! that touches the network: bring your own [`Transport`].
//!
//! ## How it is checked
//!
//! Everything that has to agree with the XRP Ledger is tested against the
//! real thing, not against itself:
//!
//! - **Signatures, multi-signatures, transaction hashes and channel claims**:
//!   byte for byte against `rippled` 3.4.1's `sign`, `sign_for` and
//!   `channel_authorize`, for Ed25519 and secp256k1 keys.
//! - **Binary codec**: all 34 transaction and 261 ledger-object fixtures of the
//!   XRPL codec test suite, plus mainnet transactions and ledger entries.
//! - **Ledger entry IDs**: the `index` of real mainnet entries, xrpl.js's hash
//!   tests, and a live run that creates each kind of entry on Testnet.
//! - **Stream events**: messages recorded from `rippled` 3.4.1 on mainnet,
//!   one or more of each stream type, parse into their typed events and keep
//!   every field; streamed transactions parse into typed [`Tx`]s.
//! - **Cookbook**: every recipe runs end to end on Testnet before a release.
//! - **Transaction models**: 186 real transactions (51 types) round-trip
//!   through their typed models to the same JSON, bytes and ID; an example of
//!   every other type, signed by `rippled` 3.5.0, encodes to its exact
//!   `tx_blob`: all 86 types. Batch signatures verify against real batches,
//!   and loan counterparty signatures against 60 loans applied on Devnet.
//! - **Utilities**: xrpl.js's own fixtures and expected results.
//! - **Typed responses**: 45 responses (42 methods) recorded from `rippled`
//!   3.4.1, Clio and Testnet; each must parse, and serializing it back must
//!   keep every one of their 2,605 field paths.
//! - **End to end** (`RUSTFLAGS="--cfg xrpl_live_tests" cargo test -p halcyon-xrpl-sdk --test live_testnet`):
//!   two faucet wallets create a Ticket, Check, Escrow, payment channel (and
//!   redeem a claim), NFToken and offer, DID, Oracle, MPT issuance and holding,
//!   Credential, PermissionedDomain, DepositPreauth, Delegate and trust line on
//!   Testnet, push a multi-signed transaction through `submit_multisigned`,
//!   and submit two `Batch`es (one built from the typed models, approved by a
//!   second account) whose inner transactions must land under the IDs
//!   computed for them;
//!   every ID, hash and balance change must be what the network recorded, and
//!   the typed queries for what they made (channels, NFT offers, oracle prices,
//!   MPT holders through Clio) must parse the answers.
//! - **Edge cases of the format** (`Number`, amounts, token values, payment
//!   paths): each was put to `rippled` itself (3.4.1, and again on 3.5.0),
//!   and the codec reads,
//!   writes and refuses what `rippled` does (the deliberate differences are in
//!   the parity report).
//! - **Ledger entry IDs**: every kind, including bridges, credential
//!   preauthorizations and order-book directories, matches the index
//!   `rippled` 3.4.1 computes.
//! - **Robustness**: nine fuzz targets, seeded with all of the above, run in
//!   CI on every change: nothing panics, and decode → encode → decode is stable.
//!
//! Every check, with its numbers and how to repeat it, is in the
//! [parity report](https://github.com/ilubxrp589/xrpl-sdk/blob/main/docs/PARITY.md).
//! Speed against xrpl-rust, on the same inputs, is in the
//! [benchmarks](https://github.com/ilubxrp589/xrpl-sdk/blob/main/docs/BENCHMARKS.md).
//!
//! ## Minimum supported Rust version
//!
//! Rust 1.88, for every crate, checked in CI.
//!
//! ## Safety
//!
//! No `unsafe` code, and no `unwrap`, `expect` or unchecked indexing in
//! library code (enforced by workspace lints). Private keys and seeds are
//! zeroized on drop.
//!
//! ## License
//!
//! Apache License 2.0, with a NOTICE that must travel with any redistribution
//! or derived work (Apache 2.0, section 4(d)). If you use, copy or modify this
//! code, please credit James Turner with a link to
//! <https://github.com/ilubxrp589/xrpl-sdk>. Releases up to 0.7.0 were licensed
//! MIT with an attribution clause, and stay so.

#![warn(missing_docs)]
// docs.rs labels each feature- or platform-gated item with what it needs.
#![cfg_attr(docsrs, feature(doc_cfg))]
// Without `http` or `ws` the crate docs still name what they leave out
// (`XrplHttpClient`, `XrplWsClient`, `BlockingClient`,
// `generate_faucet_wallet`): those links have nothing to point to and show as
// plain names. Every one is checked with both features on (CI's Docs job,
// built as docs.rs builds it), which has every item a smaller feature set has.
#![cfg_attr(
    not(all(feature = "http", feature = "ws")),
    allow(rustdoc::broken_intra_doc_links)
)]

/// Wallets: keys and address, signing, multi-signing, batches, loan co-signing and channel claims.
pub mod wallet;

/// The client crate (`halcyon-xrpl-client`), in full.
pub use xrpl_client;
/// The core crate (`halcyon-xrpl-core`), in full.
pub use xrpl_core;

// Re-exports from xrpl-core
pub use xrpl_core::address::KeyType;
pub use xrpl_core::codec::{decode_transaction_binary, encode_transaction_json, Definitions};
pub use xrpl_core::crypto::{hd::DerivationPath, mnemonic::Mnemonic};
pub use xrpl_core::crypto::{
    sign_for_multisigning, sign_for_multisigning_async, sign_payment_channel_claim,
    sign_payment_channel_claim_async, sign_transaction, sign_transaction_async,
    verify_payment_channel_claim, verify_transaction, AsyncSigningKey, Keypair, Seed, SigningKey,
};
pub use xrpl_core::hashes::{self, hash_signed_tx, hash_signed_tx_blob, keylet};
pub use xrpl_core::transaction::batch;
pub use xrpl_core::transaction::loan;
pub use xrpl_core::transaction::models::{self, Tx, TxModel};
pub use xrpl_core::types::*;
pub use xrpl_core::utils;
pub use xrpl_core::CoreError;

// Re-exports from xrpl-client
pub use xrpl_client::error::{ClientError, TransportErrorKind};
pub use xrpl_client::requests::{self, Paginated, Request};
pub use xrpl_client::stream::{LedgerEvent, TransactionEvent, WsEvent};
pub use xrpl_client::types::*;
pub use xrpl_client::{Client, Transport, TransportFuture, API_VERSION};

#[cfg(all(feature = "http", not(target_arch = "wasm32")))]
pub use xrpl_client::blocking::BlockingClient;
#[cfg(feature = "http")]
pub use xrpl_client::faucet::{self, FaucetNetwork};
#[cfg(feature = "http")]
pub use xrpl_client::XrplHttpClient;
#[cfg(feature = "ws")]
pub use xrpl_client::{Subscription, XrplWsClient};

pub use wallet::{sign, sign_async, SignedTransaction, Wallet};
pub use xrpl_core::transaction::metadata::{
    self, AffectedNode, DeliveredAmount, TransactionMetadata,
};
pub use xrpl_core::transaction::ToTxJson;

/// Generate a new wallet (Ed25519) and fund it with test XRP from `network`'s
/// faucet; returns once a validated ledger shows the account. Only the
/// address leaves this machine; keep the seed with [`Wallet::seed`].
///
/// ```no_run
/// # async fn run() -> Result<(), xrpl_sdk::ClientError> {
/// use xrpl_sdk::{generate_faucet_wallet, Client, FaucetNetwork, LedgerIndex, XrplHttpClient};
///
/// let wallet = generate_faucet_wallet(FaucetNetwork::Testnet).await?;
/// let client = XrplHttpClient::new(FaucetNetwork::Testnet.rpc_url())?;
/// let info = client.account_info(wallet.classic_address(), LedgerIndex::Validated).await?;
/// println!("{} holds {}", wallet.classic_address(), info.account_data.balance);
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// The errors of [`faucet::fund_and_wait`]: [`ClientError::HttpStatus`]
/// when the faucet refuses (429 when it limits its rate),
/// [`ClientError::UnexpectedResponse`] when no validated ledger shows the
/// funding within about 40 seconds, and a [`ClientError`] when a request fails.
#[cfg(feature = "http")]
pub async fn generate_faucet_wallet(network: FaucetNetwork) -> Result<Wallet, ClientError> {
    let wallet = Wallet::generate();
    faucet::fund_and_wait(network, wallet.classic_address()).await?;
    Ok(wallet)
}

/// Autofill a copy of `tx` (a typed transaction or JSON), sign it with
/// `key`, submit it and wait for the final outcome: `Ok` only for a
/// transaction validated with `tesSUCCESS`; every other ending is an error
/// (see [`Client::submit_and_wait`]: on [`ClientError::OutcomeUnknown`] look
/// the transaction up by its hash before sending it again).
///
/// `key` is a [`Wallet`], a [`Keypair`], or a key of your own: one that
/// never leaves an HSM ([`SigningKey`]) or a remote one, a cloud KMS
/// ([`AsyncSigningKey`]), whose signature is checked against its public key
/// before it is submitted.
///
/// ```no_run
/// use xrpl_sdk::*;
///
/// # #[cfg(feature = "http")]
/// # async fn run() -> Result<(), Box<dyn std::error::Error>> {
/// let wallet = generate_faucet_wallet(FaucetNetwork::Testnet).await?;
/// let client = XrplHttpClient::new(FaucetNetwork::Testnet.rpc_url())?;
/// let payment = models::Payment::new(
///     wallet.classic_address(),
///     "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     Amount::xrp(1_500_000)?,
/// );
/// let result = sign_and_submit(&client, &payment, &wallet).await?;
/// println!("validated in ledger {:?}", result.ledger_index);
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// [`ClientError`]: the transaction could not be filled in, signed or
/// encoded, the fee is above the client's cap, the key failed
/// ([`CoreError::SigningKeyFailed`] in [`ClientError::Core`]), or it did not
/// end validated with `tesSUCCESS`.
///
/// It fills in, signs, encodes and reads back with the definitions active
/// when it is called (`xrpl_core::codec::Definitions::scope`), wherever the
/// future is polled: for AlphaNet, call it inside
/// `Definitions::alphanet().scope(…)`.
pub fn sign_and_submit<'a, K: AsyncSigningKey + ?Sized>(
    client: &'a impl Client,
    tx: &'a impl ToTxJson,
    key: &'a K,
) -> impl core::future::Future<Output = Result<TxResult, ClientError>> + 'a {
    let definitions = xrpl_core::codec::Definitions::active();
    let json = tx.to_tx_json();
    async move {
        let mut json = json?;
        let to_fill = &mut json;
        definitions.scope(move || client.autofill(to_fill)).await?;
        let signed = definitions.scope(|| sign_async(&json, key)).await?;
        definitions
            .scope(|| client.submit_and_wait(&signed.tx_blob))
            .await
    }
}
