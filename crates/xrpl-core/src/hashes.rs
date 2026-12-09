//! Hashes rippled derives: a transaction's ID, and the ID ("keylet") of every
//! kind of ledger entry, as `STTx::getTransactionID` and rippled's
//! `Indexes.cpp` compute them.

use crate::address::decode_account_id;
use crate::codec::{decode_transaction_binary, encode_transaction_json};
use crate::crypto::sha512_half;
use crate::transaction::models::XChainBridge;
use crate::types::{Asset, Currency, Hash192, Hash256};
use crate::CoreError;
use serde_json::Value;

/// `HashPrefix::transactionID` ("TXN\0").
const PREFIX_TRANSACTION_ID: [u8; 4] = *b"TXN\0";

/// `tfInnerBatchTxn`: an unsigned transaction inside a Batch.
const TF_INNER_BATCH_TXN: u64 = 0x4000_0000;

/// Pseudo-transactions: validators put them in a ledger; nobody signs them.
const PSEUDO_TRANSACTIONS: &[&str] = &["EnableAmendment", "SetFee", "UNLModify"];

/// The ID of a serialized transaction: SHA-512Half("TXN\0" ‖ blob). The blob
/// must be the signed transaction exactly as submitted.
///
/// ```
/// use xrpl_core::codec::encode_transaction_json;
/// use xrpl_core::hashes::transaction_id;
///
/// // An EnableAmendment pseudo-transaction: validators add it, nobody signs it.
/// let blob = encode_transaction_json(&serde_json::json!({
///     "TransactionType": "EnableAmendment", "Account": "rrrrrrrrrrrrrrrrrrrrrhoLvTp",
///     "Amendment": "AE35ABDEFBDE520372B31C957020B34A7A4A9DC3115A69803A44016477C84D6E",
///     "Fee": "0", "LedgerSequence": 84206081, "Sequence": 0, "SigningPubKey": ""
/// }))?;
/// assert_eq!(transaction_id(&blob).to_string(),
///     "CA4562711E4679FE9317DD767871E90A404C7A8B84FAFD35EC2CF0231F1F6DAF");
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
pub fn transaction_id(blob: &[u8]) -> Hash256 {
    let mut data = Vec::with_capacity(PREFIX_TRANSACTION_ID.len() + blob.len());
    data.extend_from_slice(&PREFIX_TRANSACTION_ID);
    data.extend_from_slice(blob);
    Hash256(sha512_half(&data))
}

/// The ID (hash) of a signed transaction given as JSON. An unsigned one is an
/// error, except a pseudo-transaction, a Batch's inner transaction and a
/// `SetManifest` (the `OnChainManifests` amendment of XRPLF's post-quantum
/// branches, whose envelope carries empty `SigningPubKey` and
/// `TxnSignature`: the manifest's own signatures are its authority), which
/// never carry a signature.
///
/// ```
/// use xrpl_core::hashes::hash_signed_tx;
/// let tx = serde_json::json!({
///     "TransactionType": "EnableAmendment", "Account": "rrrrrrrrrrrrrrrrrrrrrhoLvTp",
///     "Amendment": "AE35ABDEFBDE520372B31C957020B34A7A4A9DC3115A69803A44016477C84D6E",
///     "Fee": "0", "LedgerSequence": 84206081, "Sequence": 0, "SigningPubKey": ""
/// });
/// assert_eq!(hash_signed_tx(&tx).unwrap().to_string(),
///     "CA4562711E4679FE9317DD767871E90A404C7A8B84FAFD35EC2CF0231F1F6DAF");
/// ```
///
/// # Errors
///
/// [`CoreError::ValidationError`] for a transaction with no `TxnSignature` or
/// `Signers` (other than a pseudo-transaction, a Batch's inner transaction
/// or a `SetManifest`), and the errors of [`encode_transaction_json`] when
/// it does not encode.
pub fn hash_signed_tx(tx: &Value) -> Result<Hash256, CoreError> {
    require_signed(tx)?;
    Ok(transaction_id(&encode_transaction_json(tx)?))
}

/// The ID of an amendment: SHA-512Half of its name (`rippled`'s
/// `feature` table). This is how the ledger's `Amendments` entry
/// ([`keylet::amendments`]) lists the ones enabled, and how `feature`,
/// `EnableAmendment` and validators' votes name them.
///
/// ```
/// use xrpl_core::hashes::amendment_id;
///
/// assert_eq!(amendment_id("MultiSign").to_string(),
///     "4C97EBA926031A7CF7D7B36FDE3ED66DDA5421192D63DE53FFB46E43B9DC8373");
/// assert_eq!(amendment_id("LendingProtocol").to_string(),
///     "565B90CA1AB2B9D42208ED10884188C64F9E19083DECB9634AAF06EB03299509");
/// ```
pub fn amendment_id(name: &str) -> Hash256 {
    Hash256(sha512_half(name.as_bytes()))
}

/// The ID of a signed transaction blob (hex, as `submit` takes it).
///
/// `rippled` hashes the transaction as it re-serializes it (canonical field
/// order and forms), not the bytes it was sent, so this does the same: a
/// blob whose fields someone reordered on the way still has the ID the
/// ledger will show.
///
/// ```
/// use xrpl_core::hashes::hash_signed_tx_blob;
///
/// # let tx_blob = "120000220000000024000000016140000000000F424068400000000000000C7321030D58EB48B4420B1F7B9DF55087E0E29FEF0E8468F9A6825B01CA2C361042D43574473045022100BC95504DC72DDBDAA0F5EAA973EC07E057FD9A3E7500AC3CF07454C68219985E02200B0992C47857A867F5664BB6F74E62F086A59A0C31848E0FB3819127E8EC0A1281148049717CC948789F32F267ADC2582484E3DFA6988314B5F762798A53D543A014CAF8B297CFF8F2F937E8";
/// // `tx_blob`: a Payment `rippled` 3.4.1 signed, and the hash it gave it.
/// assert_eq!(hash_signed_tx_blob(tx_blob)?.to_string(),
///     "4A37F580F84306C73D3E38D9EB7C183A39154223CB173ACDD18BBB5C06BDD62C");
/// assert!(hash_signed_tx_blob("not hex").is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::InvalidHex`] if `tx_blob` is not hex; the errors of
/// [`decode_transaction_binary`] when the bytes do not decode; then as
/// [`hash_signed_tx`].
pub fn hash_signed_tx_blob(tx_blob: &str) -> Result<Hash256, CoreError> {
    let blob = hex::decode(tx_blob).map_err(|e| CoreError::InvalidHex(e.to_string()))?;
    hash_signed_tx(&decode_transaction_binary(&blob)?)
}

fn require_signed(tx: &Value) -> Result<(), CoreError> {
    let has = |field: &str| match tx.get(field) {
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        _ => false,
    };
    // A SetManifest is no pseudo-transaction, but no key signs its envelope
    // either (`SetManifest::checkSign`, `SetManifest.cpp:240-246` at
    // `683bd971f0`).
    let pseudo = tx
        .get("TransactionType")
        .and_then(Value::as_str)
        .is_some_and(|t| PSEUDO_TRANSACTIONS.contains(&t) || t == "SetManifest");
    let inner_batch = tx
        .get("Flags")
        .and_then(crate::codec::encode::read_uint32)
        .is_some_and(|f| u64::from(f) & TF_INNER_BATCH_TXN != 0);
    if has("TxnSignature") || has("Signers") || pseudo || inner_batch {
        Ok(())
    } else {
        Err(CoreError::ValidationError(
            "the transaction is not signed: it has no TxnSignature or Signers".into(),
        ))
    }
}

/// Ledger entry IDs ("keylets"), as rippled computes them (`Indexes.cpp`):
/// SHA-512Half of a two-byte namespace and the entry's identifying fields.
/// Addresses are classic addresses; IDs are hex. Every ledger entry type
/// `rippled` 3.4.1 has can be found from these, except an `NFTokenPage`,
/// which is looked up from a range ([`keylet::nftoken_page_min`] /
/// [`keylet::nftoken_page_max`], or `account_nfts`).
///
/// ```
/// use xrpl_core::hashes::keylet;
/// assert_eq!(keylet::account("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh").unwrap().to_string(),
///     "2B6AC232AA4C4BE41BF49D2459FA4A0347E1B543A4C92FCEE0821C0201E2E9A8");
/// ```
pub mod keylet {
    use super::*;

    /// SHA-512Half(namespace ‖ parts), rippled's `indexHash`.
    fn index_hash(space: u8, parts: &[&[u8]]) -> Hash256 {
        let mut data = vec![0, space];
        for p in parts {
            data.extend_from_slice(p);
        }
        Hash256(sha512_half(&data))
    }

    fn id(address: &str) -> Result<[u8; 20], CoreError> {
        decode_account_id(address)
    }

    fn hash256(hex_id: &str) -> Result<[u8; 32], CoreError> {
        Ok(Hash256::from_hex(hex_id)?.0)
    }

    /// A currency code as [`Currency::from_code`] reads it ("USD", "RLUSD",
    /// 40 hex digits; "XRP" is XRP's all-zero code, as in `rippled`).
    fn currency(code: &str) -> Result<[u8; 20], CoreError> {
        Ok(Currency::from_code(code)?.to_bytes())
    }

    /// A token or XRP as rippled hashes an Issue: currency, then issuer
    /// (both all zero for XRP). `None` for an MPT.
    fn issue_bytes(asset: &Asset) -> Option<([u8; 20], [u8; 20])> {
        match asset {
            Asset::Xrp => Some(([0; 20], [0; 20])),
            Asset::Token { currency, issuer } => Some((currency.to_bytes(), issuer.0)),
            _ => None,
        }
    }

    fn account_seq(space: u8, account: &str, seq: u32) -> Result<Hash256, CoreError> {
        Ok(index_hash(space, &[&id(account)?, &seq.to_be_bytes()]))
    }

    /// `AccountRoot`.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // rHb9…'s AccountRoot on mainnet.
    /// let id = keylet::account("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh")?;
    /// assert_eq!(id.to_string(), "2B6AC232AA4C4BE41BF49D2459FA4A0347E1B543A4C92FCEE0821C0201E2E9A8");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `account` is not a classic address.
    pub fn account(account: &str) -> Result<Hash256, CoreError> {
        Ok(index_hash(b'a', &[&id(account)?]))
    }

    /// An account's owner directory (its first page).
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // rHb9…'s owner directory on mainnet.
    /// let root = keylet::owner_dir("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh")?;
    /// assert_eq!(root.to_string(), "D8120FC732737A2CF2E9968FDF3797A43B457F2A81AA06D2653171A1EA635204");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `account` is not a classic address.
    pub fn owner_dir(account: &str) -> Result<Hash256, CoreError> {
        Ok(index_hash(b'O', &[&id(account)?]))
    }

    /// Page `page` of the directory whose first page is `root` (page 0 is `root`).
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // The second page of rHb9…'s owner directory on mainnet.
    /// let root = keylet::owner_dir("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh")?;
    /// assert_eq!(keylet::dir_page(&root, 0), root);
    /// assert_eq!(keylet::dir_page(&root, 1).to_string(),
    ///     "B001E91B2C4405A56F0BD0F6770A0B3230832C472667DFE9754933CA7F49A4F7");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn dir_page(root: &Hash256, page: u64) -> Hash256 {
        if page == 0 {
            return *root;
        }
        index_hash(b'd', &[&root.0, &page.to_be_bytes()])
    }

    /// `RippleState`: the trust line between two accounts (in either order).
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// let (a, b) = ("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "rB5TihdPbKgMrkFqrqUC3yLdE8hhv4BdeY");
    /// let id = keylet::trust_line(a, b, "USD")?;
    /// assert_eq!(id.to_string(), "C683B5BB928F025F1E860D9D69D6C554C2202DE0D45877ADB3077DA4CB9E125C");
    /// assert_eq!(keylet::trust_line(b, a, "USD")?, id);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `account_a` or `account_b` is not a classic address;
    /// [`CoreError::InvalidCurrency`] (or `InvalidHex`, for 40 characters that
    /// are not hex) for a currency code that does not parse.
    pub fn trust_line(
        account_a: &str,
        account_b: &str,
        currency_code: &str,
    ) -> Result<Hash256, CoreError> {
        let (a, b) = (id(account_a)?, id(account_b)?);
        let (low, high) = if a <= b { (a, b) } else { (b, a) };
        Ok(index_hash(b'r', &[&low, &high, &currency(currency_code)?]))
    }

    /// `Offer`, by the sequence of the OfferCreate that placed it.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// let id = keylet::offer("r32UufnaCGL82HubijgJGDmdE5hac7ZvLw", 137)?;
    /// assert_eq!(id.to_string(), "03F0AED09DEEE74CEF85CD57A0429D6113507CF759C597BABB4ADB752F734CE3");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `account` is not a classic address.
    pub fn offer(account: &str, sequence: u32) -> Result<Hash256, CoreError> {
        account_seq(b'o', account, sequence)
    }

    /// `Check`, by the sequence of its CheckCreate.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // A mainnet Check.
    /// let id = keylet::check("rMzKB1K6v5cjs6A9AVYX5UpKzce184TjYw", 98748328)?;
    /// assert_eq!(id.to_string(), "5500034F12C4319A1D93AC2684DED262F372D24F0BFF649C34BCAB8F73C3BF6B");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `account` is not a classic address.
    pub fn check(account: &str, sequence: u32) -> Result<Hash256, CoreError> {
        account_seq(b'C', account, sequence)
    }

    /// `Escrow`, by the sequence of its EscrowCreate.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// let id = keylet::escrow("rDx69ebzbowuqztksVDmZXjizTd12BVr4x", 84)?;
    /// assert_eq!(id.to_string(), "61E8E8ED53FA2CEBE192B23897071E9A75217BF5A410E9CB5B45AAB7AECA567A");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `account` is not a classic address.
    pub fn escrow(account: &str, sequence: u32) -> Result<Hash256, CoreError> {
        account_seq(b'u', account, sequence)
    }

    /// `PayChannel`, by source, destination and the PaymentChannelCreate's sequence.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// let (source, destination) = ("rDx69ebzbowuqztksVDmZXjizTd12BVr4x", "rLFtVprxUEfsH54eCWKsZrEQzMDsx1wqso");
    /// let id = keylet::payment_channel(source, destination, 82)?;
    /// assert_eq!(id.to_string(), "E35708503B3C3143FB522D749AAFCC296E8060F0FB371A9A56FAE0B1ED127366");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `source` or `destination` is not a classic address.
    pub fn payment_channel(
        source: &str,
        destination: &str,
        sequence: u32,
    ) -> Result<Hash256, CoreError> {
        Ok(index_hash(
            b'x',
            &[&id(source)?, &id(destination)?, &sequence.to_be_bytes()],
        ))
    }

    /// `Ticket`, by its TicketSequence.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // A mainnet Ticket.
    /// let id = keylet::ticket("rs2a4RFPjW6P7zLJhKUwxBMMhGxNYMEU4M", 68747193)?;
    /// assert_eq!(id.to_string(), "2A000DC511A7ED1F5BC863AFBE6C4A93EDE052BC32318DF066B59C17AE6270F1");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `account` is not a classic address.
    pub fn ticket(account: &str, ticket_sequence: u32) -> Result<Hash256, CoreError> {
        account_seq(b'T', account, ticket_sequence)
    }

    /// `TransactionProposal` (`rippled` 3.5.0, the `Cosign` amendment): the
    /// proposal of a transaction for `target` to send with its Ticket
    /// `ticket_sequence`. One proposal per Ticket, so the target's account and
    /// the Ticket name it (`keylet::txProposal`, namespace `'y'`), not its
    /// proposer.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // A proposal for rPT1Sjq2… to send with its Ticket 7.
    /// let id = keylet::transaction_proposal("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", 7)?;
    /// assert_eq!(id.to_string(), "F885B3235FF4C435D5D1FB690DCC24AF694B9401111D92B97A529742AE58713F");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// `Cosign` is not supported by `rippled` 3.5.0 (it cannot be enabled
    /// with 3.5.0), and 3.5.0's `ledger_entry` has no way to ask for a
    /// proposal by its parts; the ID here is `rippled`'s `indexHash('y',
    /// target, ticket)`, the same layout as [`ticket`]'s.
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `target` is not a classic address.
    pub fn transaction_proposal(target: &str, ticket_sequence: u32) -> Result<Hash256, CoreError> {
        account_seq(b'y', target, ticket_sequence)
    }

    /// `SignerList` (rippled only ever uses list 0).
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // A mainnet SignerList.
    /// let id = keylet::signer_list("rLdhU5DKrpztzVPnQmtzAbHfiHR8LPYtaX")?;
    /// assert_eq!(id.to_string(), "00008A294610EB3882BA12E9439210C8ACC800C03D0DD6A978DA78E2C5AF34F0");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `account` is not a classic address.
    pub fn signer_list(account: &str) -> Result<Hash256, CoreError> {
        account_seq(b'S', account, 0)
    }

    /// `DepositPreauth` of one account by an owner.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // The ID rippled's ledger_entry gives.
    /// let id = keylet::deposit_preauth("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe")?;
    /// assert_eq!(id.to_string(), "FC26823605E3BF58DB0AED272882ABBFC118ED09BE8C8727D81F6C4AA1016B33");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `owner` or `authorized` is not a classic address.
    pub fn deposit_preauth(owner: &str, authorized: &str) -> Result<Hash256, CoreError> {
        Ok(index_hash(b'p', &[&id(owner)?, &id(authorized)?]))
    }

    /// `NFTokenOffer`, by the sequence of its NFTokenCreateOffer.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // A mainnet NFTokenOffer: r3zyqf6…'s NFTokenCreateOffer with Sequence 102661093.
    /// let id = keylet::nftoken_offer("r3zyqf6efQgSDBR1XfKhd92Z2xrGHvkuCF", 102661093)?;
    /// assert_eq!(id.to_string(), "D50098E60016DC7BABD8EF75DB3F73AF3E158D0FCD4E27AE8033212BF17C99AD");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `owner` is not a classic address.
    pub fn nftoken_offer(owner: &str, sequence: u32) -> Result<Hash256, CoreError> {
        account_seq(b'q', owner, sequence)
    }

    /// The directory of buy offers for an NFToken.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // A mainnet NFT's buy-offer directory.
    /// let id = keylet::nftoken_buy_offers("000803E88ACAA32313BB87F729EF7DA56BD13C57BE46E3C837604C0104811B77")?;
    /// assert_eq!(id.to_string(), "4188B72989D6593D7041917D9C17864FF9F6995BDB839D7D860DB9F53ED53A10");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidHex`] if `nftoken_id` is not 32 bytes in hex.
    pub fn nftoken_buy_offers(nftoken_id: &str) -> Result<Hash256, CoreError> {
        Ok(index_hash(b'h', &[&hash256(nftoken_id)?]))
    }

    /// The directory of sell offers for an NFToken.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // A mainnet NFT's sell-offer directory.
    /// let id = keylet::nftoken_sell_offers("0008138882D0F98C64A1A0E6D15053589771AD08B8C13D53DBC09EAF00001213")?;
    /// assert_eq!(id.to_string(), "0DDD4641F43EF151BE3613C61030E66EEE7B109A4D1E163CBABBFC8A8CE7CD1D");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidHex`] if `nftoken_id` is not 32 bytes in hex.
    pub fn nftoken_sell_offers(nftoken_id: &str) -> Result<Hash256, CoreError> {
        Ok(index_hash(b'i', &[&hash256(nftoken_id)?]))
    }

    /// `AMM`: the pool of `asset1` and `asset2` (in either order), as
    /// `rippled` 3.4.1 hashes it: the smaller asset first (MPTs before XRP
    /// and tokens), a token as issuer then currency, an MPT as its ID.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    /// use xrpl_core::types::Asset;
    ///
    /// let usd = Asset::token("USD", "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe")?;
    /// assert_eq!(keylet::amm(&Asset::xrp(), &usd), keylet::amm(&usd, &Asset::xrp()));
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn amm(asset1: &Asset, asset2: &Asset) -> Hash256 {
        let (low, high) = if asset1 <= asset2 {
            (asset1, asset2)
        } else {
            (asset2, asset1)
        };
        // rippled's four branches (Indexes.cpp `amm`); its ordering puts an
        // MPT first, so the token-then-MPT one is there for completeness.
        match (issue_bytes(low), issue_bytes(high)) {
            (Some((c1, i1)), Some((c2, i2))) => index_hash(b'A', &[&i1, &c1, &i2, &c2]),
            (Some((c1, i1)), None) => index_hash(b'A', &[&i1, &c1, &mpt_id(high)]),
            (None, Some((c2, i2))) => index_hash(b'A', &[&mpt_id(low), &i2, &c2]),
            (None, None) => index_hash(b'A', &[&mpt_id(low), &mpt_id(high)]),
        }
    }

    /// An MPT's issuance ID (zero for XRP and tokens).
    fn mpt_id(asset: &Asset) -> [u8; 24] {
        match asset {
            Asset::Mpt { issuance_id } => issuance_id.0,
            _ => [0; 24],
        }
    }

    /// `DID`.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // The ID rippled's ledger_entry gives.
    /// let id = keylet::did("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh")?;
    /// assert_eq!(id.to_string(), "5D71AD4469C5444C5FBAAFCF6DAE6E625D32F74995098F4FEF3E0B0F7B36B8F9");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `account` is not a classic address.
    pub fn did(account: &str) -> Result<Hash256, CoreError> {
        Ok(index_hash(b'I', &[&id(account)?]))
    }

    /// `Oracle`, by owner and OracleDocumentID.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // The ID rippled's ledger_entry gives.
    /// let id = keylet::oracle("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", 1)?;
    /// assert_eq!(id.to_string(), "08198EB44C3FEABCC015AE1C1DB979CF3B057DB25D72F0C65372873F30242C27");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `owner` is not a classic address.
    pub fn oracle(owner: &str, document_id: u32) -> Result<Hash256, CoreError> {
        account_seq(b'R', owner, document_id)
    }

    /// An MPT issuance's ID (MPTokenIssuanceID): the issuing transaction's
    /// sequence, then the issuer.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // rHb9… is account ID B5F76279…; sequence 1 is 00000001.
    /// let id = keylet::mpt_issuance_id(1, "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh")?;
    /// assert_eq!(id.to_string(), "00000001B5F762798A53D543A014CAF8B297CFF8F2F937E8");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `issuer` is not a classic address.
    pub fn mpt_issuance_id(sequence: u32, issuer: &str) -> Result<Hash192, CoreError> {
        let mut out = [0u8; 24];
        let (seq, acct) = out.split_at_mut(4);
        seq.copy_from_slice(&sequence.to_be_bytes());
        acct.copy_from_slice(&id(issuer)?);
        Ok(Hash192(out))
    }

    /// `MPTokenIssuance`, by MPTokenIssuanceID (48 hex digits).
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // The ID rippled's ledger_entry gives.
    /// let id = keylet::mpt_issuance("000004C463C52827307480341125DA0577DEFC38405B0E3E")?;
    /// assert_eq!(id.to_string(), "354FD62545655A3D64E6503D4DC4554D63F4ECB52ABCD94AE857DDD209DFDC41");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidHex`] if `mpt_issuance_id` is not 24 bytes in hex.
    pub fn mpt_issuance(mpt_issuance_id: &str) -> Result<Hash256, CoreError> {
        Ok(index_hash(b'~', &[&Hash192::from_hex(mpt_issuance_id)?.0]))
    }

    /// `MPToken`: a holder's balance of an MPT issuance.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // The ID rippled's ledger_entry gives.
    /// let mpt = "000004C463C52827307480341125DA0577DEFC38405B0E3E";
    /// let id = keylet::mptoken(mpt, "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh")?;
    /// assert_eq!(id.to_string(), "654428B1615D49B23D549306B3F326963C4299B3E4F523C8FBBB1956D4C5D0F9");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidHex`] if `mpt_issuance_id` is not 24 bytes in hex;
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `holder` is not a classic address.
    pub fn mptoken(mpt_issuance_id: &str, holder: &str) -> Result<Hash256, CoreError> {
        Ok(index_hash(
            b't',
            &[&mpt_issuance(mpt_issuance_id)?.0, &id(holder)?],
        ))
    }

    /// `Credential`, by subject, issuer and CredentialType (hex, as in the transaction).
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // The ID rippled's ledger_entry gives ("4B5943" is "KYC").
    /// let (subject, issuer) = ("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe");
    /// let id = keylet::credential(subject, issuer, "4B5943")?;
    /// assert_eq!(id.to_string(), "EAE038707C2706638B6B5BC9B4B9562691558023EE99D7B47FEE2B1EA83677B8");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `subject` or `issuer` is not a classic address;
    /// [`CoreError::InvalidHex`] if `credential_type` is not hex.
    pub fn credential(
        subject: &str,
        issuer: &str,
        credential_type: &str,
    ) -> Result<Hash256, CoreError> {
        let ty = hex::decode(credential_type).map_err(|e| CoreError::InvalidHex(e.to_string()))?;
        Ok(index_hash(b'D', &[&id(subject)?, &id(issuer)?, &ty]))
    }

    /// `Delegate`: the permissions `account` gave `authorized`.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // The ID rippled's ledger_entry gives.
    /// let id = keylet::delegate("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe")?;
    /// assert_eq!(id.to_string(), "0482B042D3E6F399BD2723FB6119FBAF953FB76CDF2C90EE9A7063749A27E025");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `account` or `authorized` is not a classic address.
    pub fn delegate(account: &str, authorized: &str) -> Result<Hash256, CoreError> {
        Ok(index_hash(b'E', &[&id(account)?, &id(authorized)?]))
    }

    /// `PermissionedDomain`, by owner and the PermissionedDomainSet's sequence.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // The ID rippled's ledger_entry gives.
    /// let id = keylet::permissioned_domain("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", 5)?;
    /// assert_eq!(id.to_string(), "5480A41DE4C33469BE429E3B8442DA30DE8EF8CF21C5DA7970C1CBFE589B0DD8");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `owner` is not a classic address.
    pub fn permissioned_domain(owner: &str, sequence: u32) -> Result<Hash256, CoreError> {
        account_seq(b'm', owner, sequence)
    }

    /// `Vault`, by owner and the VaultCreate's sequence.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// let id = keylet::vault("rDcMtA1XpH5DGwiaqFif2cYCvgk5vxHraS", 18)?;
    /// assert_eq!(id.to_string(), "9C3208D7F99E5644643542518859401A96C93D80CC5F757AF0DF1781046C0A6A");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `owner` is not a classic address.
    pub fn vault(owner: &str, sequence: u32) -> Result<Hash256, CoreError> {
        account_seq(b'V', owner, sequence)
    }

    /// `LoanBroker`, by owner and the LoanBrokerSet's sequence.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// let id = keylet::loan_broker("rNTrjogemt4dZD13PaqphezBWSmiApNH4K", 84)?;
    /// assert_eq!(id.to_string(), "E799B84AC949CE2D8F27435C784F15C72E6A23ACA6841BA6D2F37A1E5DA4110F");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `owner` is not a classic address.
    pub fn loan_broker(owner: &str, sequence: u32) -> Result<Hash256, CoreError> {
        account_seq(b'l', owner, sequence)
    }

    /// `Loan`, by its LoanBroker's ID and the loan's sequence there.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// let broker = "AEB642A65066A6E6F03D312713475D958E0B320B74AD1A76B5B2EABB752E52AA";
    /// let id = keylet::loan(broker, 1)?;
    /// assert_eq!(id.to_string(), "E93874AB62125DF2E86FB6C724B261F8E654E0334715C4D7160C0F148CDC9B47");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidHex`] if `loan_broker_id` is not 32 bytes in hex.
    pub fn loan(loan_broker_id: &str, loan_sequence: u32) -> Result<Hash256, CoreError> {
        Ok(index_hash(
            b'L',
            &[&hash256(loan_broker_id)?, &loan_sequence.to_be_bytes()],
        ))
    }

    /// A bridge asset's (currency, issuer) as `rippled` hashes an Issue.
    fn bridge_issue(asset: &Asset) -> Result<([u8; 20], [u8; 20]), CoreError> {
        issue_bytes(asset).ok_or_else(|| {
            CoreError::ValidationError("a bridge's asset is XRP or a token, not an MPT".into())
        })
    }

    /// `Bridge`, as the ledger of `door` (one of the bridge's two doors)
    /// holds it: the door and its chain's currency.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    /// use xrpl_core::transaction::models::XChainBridge;
    /// use xrpl_core::types::Asset;
    ///
    /// let (a, b) = ("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe");
    /// let bridge = XChainBridge::new(a, Asset::xrp(), b, Asset::xrp());
    /// // The IDs rippled's ledger_entry gives, one for each door.
    /// assert_eq!(keylet::bridge(&bridge, a)?.to_string(),
    ///     "20C736B81A2632BE6A0FCE130FC3649334A041B79C6017896709F39B6059DB92");
    /// assert_eq!(keylet::bridge(&bridge, b)?.to_string(),
    ///     "5CE45F9906FC077A90654A76C4B60302CC2F75ACE80F8DC8BCA7482AE782EA74");
    /// assert!(keylet::bridge(&bridge, "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1").is_err());
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::ValidationError`] if `door` is neither of the bridge's
    /// doors or its asset is an MPT; [`CoreError::InvalidAddress`] (or
    /// `InvalidBase58`, `InvalidChecksum`) if `door` is not a classic address.
    pub fn bridge(bridge: &XChainBridge, door: &str) -> Result<Hash256, CoreError> {
        let issue = if door == bridge.locking_chain_door {
            &bridge.locking_chain_issue
        } else if door == bridge.issuing_chain_door {
            &bridge.issuing_chain_issue
        } else {
            return Err(CoreError::ValidationError(format!(
                "{door} is neither of the bridge's doors"
            )));
        };
        let (currency, _) = bridge_issue(issue)?;
        Ok(index_hash(b'H', &[&id(door)?, &currency]))
    }

    fn bridge_claim(space: u8, bridge: &XChainBridge, sequence: u64) -> Result<Hash256, CoreError> {
        let (lc, li) = bridge_issue(&bridge.locking_chain_issue)?;
        let (ic, ii) = bridge_issue(&bridge.issuing_chain_issue)?;
        Ok(index_hash(
            space,
            &[
                &id(&bridge.locking_chain_door)?,
                &lc,
                &li,
                &id(&bridge.issuing_chain_door)?,
                &ic,
                &ii,
                &sequence.to_be_bytes(),
            ],
        ))
    }

    /// `XChainOwnedClaimID`: the bridge and the claim ID.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    /// use xrpl_core::transaction::models::XChainBridge;
    /// use xrpl_core::types::Asset;
    ///
    /// let (a, b, c) = ("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1");
    /// let bridge = XChainBridge::new(a, Asset::token("USD", c)?, b, Asset::token("USD", b)?);
    /// // The ID rippled's ledger_entry gives.
    /// assert_eq!(keylet::xchain_owned_claim_id(&bridge, 5)?.to_string(),
    ///     "9A2056C0B047D9BA8E00A0171AF1746B6CDCCDB028D56F3BEDF7298F752B003D");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if a door in `bridge` is not a classic address;
    /// [`CoreError::ValidationError`] if an asset of `bridge` is an MPT.
    pub fn xchain_owned_claim_id(
        bridge: &XChainBridge,
        claim_id: u64,
    ) -> Result<Hash256, CoreError> {
        bridge_claim(b'Q', bridge, claim_id)
    }

    /// `XChainOwnedCreateAccountClaimID`: the bridge and the account-create count.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    /// use xrpl_core::transaction::models::XChainBridge;
    /// use xrpl_core::types::Asset;
    ///
    /// let (a, b) = ("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe");
    /// let bridge = XChainBridge::new(a, Asset::xrp(), b, Asset::xrp());
    /// // The ID rippled's ledger_entry gives.
    /// assert_eq!(keylet::xchain_owned_create_account_claim_id(&bridge, 7)?.to_string(),
    ///     "AB149AE49054FE238765E056A93DB965828BAA245BC8B09F4491E097743A5B5A");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if a door in `bridge` is not a classic address;
    /// [`CoreError::ValidationError`] if an asset of `bridge` is an MPT.
    pub fn xchain_owned_create_account_claim_id(
        bridge: &XChainBridge,
        create_count: u64,
    ) -> Result<Hash256, CoreError> {
        bridge_claim(b'K', bridge, create_count)
    }

    /// `DepositPreauth` by credentials: the owner and the credentials it
    /// accepts, each `(issuer, credential type in hex)`, in any order (they
    /// are sorted and de-duplicated as rippled's set does).
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// let owner = "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh";
    /// let (b, c) = ("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1");
    /// // The ID rippled's ledger_entry gives, for the credentials in either order.
    /// let id = keylet::deposit_preauth_credentials(owner, &[(c, "AA"), (b, "4B5943")])?;
    /// assert_eq!(id.to_string(), "3769E2AD8BC6BCD48242A1FF7DBFE667A5CD78376B9704A0E4744BD3D81DB382");
    /// assert_eq!(keylet::deposit_preauth_credentials(owner, &[(b, "4B5943"), (c, "AA")])?, id);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `owner` or an issuer is not a classic address;
    /// [`CoreError::InvalidHex`] if a credential type is not hex.
    pub fn deposit_preauth_credentials(
        owner: &str,
        credentials: &[(&str, &str)],
    ) -> Result<Hash256, CoreError> {
        let mut creds = credentials
            .iter()
            .map(|(issuer, kind)| {
                Ok((
                    id(issuer)?,
                    hex::decode(kind).map_err(|e| CoreError::InvalidHex(e.to_string()))?,
                ))
            })
            .collect::<Result<Vec<_>, CoreError>>()?;
        creds.sort();
        creds.dedup();
        let hashes: Vec<[u8; 32]> = creds
            .iter()
            .map(|(issuer, kind)| {
                let mut data = issuer.to_vec();
                data.extend_from_slice(kind);
                sha512_half(&data)
            })
            .collect();
        let count = u64::try_from(hashes.len())
            .unwrap_or(u64::MAX)
            .to_be_bytes();
        let mut parts: Vec<&[u8]> = Vec::with_capacity(hashes.len() + 2);
        let owner = id(owner)?;
        parts.push(&owner);
        parts.extend(hashes.iter().map(|h| &h[..]));
        // beast's hash_append of a vector ends with its length.
        parts.push(&count);
        Ok(index_hash(b'P', &parts))
    }

    /// `Sponsorship`: the sponsor and the sponsored account.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // The ID rippled's ledger_entry gives.
    /// let id = keylet::sponsorship("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe")?;
    /// assert_eq!(id.to_string(), "2AACE00AD0C7A845AF761136F6CC1D2269652F556DC1B558D352CBE52198556F");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `sponsor` or `sponsee` is not a classic address.
    pub fn sponsorship(sponsor: &str, sponsee: &str) -> Result<Hash256, CoreError> {
        Ok(index_hash(b'>', &[&id(sponsor)?, &id(sponsee)?]))
    }

    /// The `PQPublicKey` entry of the post-quantum key whose key id is
    /// `key_id` (XRPLF's `xrplf/quantum` branch at `683bd971f0`:
    /// `keylet::pqPublicKey`, namespace `'k'`, `Indexes.cpp:120, 606-609`):
    /// SHA-512Half(`00 6B` ‖ key id). The entry is keyed by the key, not by
    /// the account that published it. For an ML-DSA-44 key the key id is
    /// the key's account ID (`crypto::pq_key::key_id`).
    ///
    /// ```
    /// use xrpl_core::crypto::sha512_half;
    /// use xrpl_core::hashes::keylet;
    ///
    /// let key_id = [0xAB; 20];
    /// let mut data = vec![0x00, 0x6B];
    /// data.extend_from_slice(&key_id);
    /// assert_eq!(keylet::pq_public_key(&key_id).0, sha512_half(&data));
    /// ```
    ///
    /// The key space follows the active definitions' profile
    /// ([`Profile::published_key_space`](crate::codec::definitions::Profile::published_key_space)):
    /// on AlphaNet it is `'8'` (`00 38`; `Indexes.cpp:120` at
    /// `xrplf/alphanet-uov-falcon` `8b755aec22`), and for a UOV key the key
    /// id hashes the key form. [`pq_public_key_in`] names the profile.
    #[must_use]
    pub fn pq_public_key(key_id: &[u8; 20]) -> Hash256 {
        let profile = crate::codec::definitions::Profile::active()
            .unwrap_or(crate::codec::definitions::Profile::Quantum);
        pq_public_key_in(profile, key_id)
    }

    /// [`pq_public_key`] in `profile`'s key space: `'k'` on the develop
    /// numbers (the `PQPublicKey` entry of `xrplf/quantum`, the
    /// `PublishedKey` entry of `xrplf/uov`, `Indexes.cpp:120` at
    /// `666fc1d9d2`), `'8'` on AlphaNet.
    ///
    /// ```
    /// use xrpl_core::codec::definitions::Profile;
    /// use xrpl_core::crypto::sha512_half;
    /// use xrpl_core::hashes::keylet;
    ///
    /// let key_id = [0x6C; 20];
    /// let mut data = vec![0x00, b'8'];
    /// data.extend_from_slice(&key_id);
    /// assert_eq!(keylet::pq_public_key_in(Profile::AlphaNet, &key_id).0, sha512_half(&data));
    /// assert_eq!(keylet::pq_public_key_in(Profile::UovDevelop, &key_id),
    ///     keylet::pq_public_key_in(Profile::Quantum, &key_id));
    /// ```
    #[must_use]
    pub fn pq_public_key_in(
        profile: crate::codec::definitions::Profile,
        key_id: &[u8; 20],
    ) -> Hash256 {
        index_hash(profile.published_key_space(), &[key_id])
    }

    /// A `Manifest` entry (the `OnChainManifests` amendment of XRPLF's
    /// `xrplf/quantum` branch at `683bd971f0`: `keylet::manifest`, namespace
    /// `'M'`, `Indexes.cpp:119, 600-604`): SHA-512Half(`00 4D` ‖ the public
    /// key's bytes). A validator's manifest is stored twice, at its master
    /// key and at its current signing key (unless it is a revocation); for
    /// an ML-DSA-44 key the bytes are the full 1312.
    ///
    /// ```
    /// use xrpl_core::crypto::sha512_half;
    /// use xrpl_core::hashes::keylet;
    ///
    /// let master = hex::decode("0330E7FC9D56BB25D6893BA3F317AE5BCF33B3291BD63DB32654A313222F7FD020")?;
    /// let mut data = vec![0x00, 0x4D];
    /// data.extend_from_slice(&master);
    /// assert_eq!(keylet::manifest(&master).0, sha512_half(&data));
    /// # Ok::<(), hex::FromHexError>(())
    /// ```
    ///
    /// The key space follows the active definitions' profile
    /// ([`Profile::manifest_space`](crate::codec::definitions::Profile::manifest_space)):
    /// on AlphaNet it is `'&'` (`00 26`; `Indexes.cpp:119` at `8b755aec22`).
    /// A UOV key is named by its 33-byte validator reference `F2` ‖
    /// SHA-512Half(key form), never by its key form (`manifestMasterKey`,
    /// `SetManifest.cpp:111-118` at `8b755aec22`).
    /// [`manifest_in`] names the profile.
    #[must_use]
    pub fn manifest(public_key: &[u8]) -> Hash256 {
        let profile = crate::codec::definitions::Profile::active()
            .unwrap_or(crate::codec::definitions::Profile::Quantum);
        manifest_in(profile, public_key)
    }

    /// [`manifest`] in `profile`'s key space: `'M'` on the develop numbers,
    /// `'&'` on AlphaNet.
    ///
    /// ```
    /// use xrpl_core::codec::definitions::Profile;
    /// use xrpl_core::crypto::sha512_half;
    /// use xrpl_core::hashes::keylet;
    ///
    /// let reference = [0xF2; 33];
    /// let mut data = vec![0x00, b'&'];
    /// data.extend_from_slice(&reference);
    /// assert_eq!(keylet::manifest_in(Profile::AlphaNet, &reference).0, sha512_half(&data));
    /// ```
    #[must_use]
    pub fn manifest_in(profile: crate::codec::definitions::Profile, public_key: &[u8]) -> Hash256 {
        index_hash(profile.manifest_space(), &[public_key])
    }

    /// The base of the order book whose offers take `taker_pays` and give
    /// `taker_gets` (quality 0; offers at a quality are in
    /// [`book_directory`]), in the permissioned DEX `domain` if given, as
    /// `rippled` 3.4.1 hashes it (`getBookBase`): currencies then issuers
    /// for two tokens or XRP, and for a book with an MPT a one-byte tag (1:
    /// token to MPT, 2: MPT to token, 3: MPT to MPT) before the parts. The
    /// token-and-XRP form is checked against mainnet order books; the MPT
    /// and domain forms follow `rippled`'s source.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    /// use xrpl_core::types::Asset;
    ///
    /// let usd = Asset::token("USD", "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe")?;
    /// let base = keylet::book_base(&usd, &Asset::xrp(), None);
    /// assert_eq!(keylet::book_directory(&usd, &Asset::xrp(), None, 0), base);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn book_base(taker_pays: &Asset, taker_gets: &Asset, domain: Option<&Hash256>) -> Hash256 {
        let mut parts: Vec<Vec<u8>> = match (issue_bytes(taker_pays), issue_bytes(taker_gets)) {
            (Some((pc, pi)), Some((gc, gi))) => {
                vec![pc.to_vec(), gc.to_vec(), pi.to_vec(), gi.to_vec()]
            }
            (Some((pc, pi)), None) => vec![
                vec![0x01],
                pc.to_vec(),
                mpt_id(taker_gets).to_vec(),
                pi.to_vec(),
            ],
            (None, Some((gc, gi))) => vec![
                vec![0x02],
                mpt_id(taker_pays).to_vec(),
                gc.to_vec(),
                gi.to_vec(),
            ],
            (None, None) => vec![
                vec![0x03],
                mpt_id(taker_pays).to_vec(),
                mpt_id(taker_gets).to_vec(),
            ],
        };
        if let Some(domain) = domain {
            parts.push(domain.0.to_vec());
        }
        let parts: Vec<&[u8]> = parts.iter().map(Vec::as_slice).collect();
        book_directory_at(index_hash(b'B', &parts), 0)
    }

    /// The order-book directory for `quality` (a `DirectoryNode`'s
    /// `ExchangeRate`, as a number): the book base with the quality in its
    /// last eight bytes.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    /// use xrpl_core::types::{AccountId, Asset, Hash160};
    ///
    /// // A mainnet book directory: TakerPays BGHOUSE (issuer DF6685E3…), TakerGets XRP.
    /// let issuer = AccountId(Hash160::from_hex("DF6685E310BE8A909B2175A5CD82C57468C760A4")?.0);
    /// let bghouse = Asset::token("BGHOUSE", &issuer.to_address())?;
    /// let dir = keylet::book_directory(&bghouse, &Asset::xrp(), None, 0x5903_8D7E_A4C6_8000);
    /// assert_eq!(dir.to_string(), "D5003567ADA05825B4AB518BE95CBF342E1C6EA658FC570559038D7EA4C68000");
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    pub fn book_directory(
        taker_pays: &Asset,
        taker_gets: &Asset,
        domain: Option<&Hash256>,
        quality: u64,
    ) -> Hash256 {
        book_directory_at(book_base(taker_pays, taker_gets, domain), quality)
    }

    fn book_directory_at(base: Hash256, quality: u64) -> Hash256 {
        let mut key = base.0;
        let (_, last) = key.split_at_mut(24);
        last.copy_from_slice(&quality.to_be_bytes());
        Hash256(key)
    }

    /// The lowest `NFTokenPage` ID an account's pages can have (its
    /// AccountID, then 12 zero bytes).
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// let min = keylet::nftoken_page_min("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh")?;
    /// // rHb9…'s account ID, then 24 zero digits.
    /// assert_eq!(min.to_string(), format!("B5F762798A53D543A014CAF8B297CFF8F2F937E8{}", "0".repeat(24)));
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `owner` is not a classic address.
    pub fn nftoken_page_min(owner: &str) -> Result<Hash256, CoreError> {
        let mut key = [0u8; 32];
        key[..20].copy_from_slice(&id(owner)?);
        Ok(Hash256(key))
    }

    /// The highest `NFTokenPage` ID an account's pages can have (its
    /// AccountID, then 12 bytes of 0xFF): its last page.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// let owner = "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh";
    /// let max = keylet::nftoken_page_max(owner)?;
    /// assert!(max.to_string().ends_with(&"F".repeat(24)));
    /// assert!(keylet::nftoken_page_min(owner)? < max);
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::InvalidAddress`] (or `InvalidBase58`, `InvalidChecksum`)
    /// if `owner` is not a classic address.
    pub fn nftoken_page_max(owner: &str) -> Result<Hash256, CoreError> {
        let mut key = [0xFFu8; 32];
        key[..20].copy_from_slice(&id(owner)?);
        Ok(Hash256(key))
    }

    /// The `Amendments` singleton.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// assert_eq!(keylet::amendments().to_string(),
    ///     "7DB0788C020F02780A673DC74757F23823FA3014C1866E72CC4CD8B226CD6EF4");
    /// ```
    pub fn amendments() -> Hash256 {
        index_hash(b'f', &[])
    }

    /// The `FeeSettings` singleton.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// assert_eq!(keylet::fee_settings().to_string(),
    ///     "4BC50C9B0D8515D3EAAE1E74B29A95804346C491EE1A95BF25E4AAB854A6A651");
    /// ```
    pub fn fee_settings() -> Hash256 {
        index_hash(b'e', &[])
    }

    /// The `NegativeUNL` singleton.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// assert_eq!(keylet::negative_unl().to_string(),
    ///     "2E8A59AA9D3B5B186B0B9E0F62E6C02587CA74A4D778938E957B6357D364B244");
    /// ```
    pub fn negative_unl() -> Hash256 {
        index_hash(b'N', &[])
    }

    /// The `LedgerHashes` entry holding the last 256 ledger hashes.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// assert_eq!(keylet::ledger_hashes().to_string(),
    ///     "B4979A36CDC7F3D3D5C31A4EAE2AC7D7209DDA877588B9AFC66799692AB0D66B");
    /// ```
    pub fn ledger_hashes() -> Hash256 {
        index_hash(b's', &[])
    }

    /// The `LedgerHashes` entry holding every 256th hash for the 65,536
    /// ledgers around `ledger_sequence`.
    ///
    /// ```
    /// use xrpl_core::hashes::keylet;
    ///
    /// // The mainnet entry for ledgers 107,806,720 to 107,872,255.
    /// let id = keylet::ledger_hashes_for(107_852_951);
    /// assert_eq!(id.to_string(), "A309AF6148BEC21C4D6EB30AAD988053F19B071B4D3E540D3CD62010247E7944");
    /// assert_eq!(keylet::ledger_hashes_for(107_806_720), id);
    /// ```
    pub fn ledger_hashes_for(ledger_sequence: u32) -> Hash256 {
        index_hash(b's', &[&(ledger_sequence >> 16).to_be_bytes()])
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::keylet;
    use super::*;

    fn s(h: Hash256) -> String {
        h.to_string()
    }

    // rippled 3.5.0 keylet::txProposal = indexHash('y', target, ticket), computed
    // independently (SHA-512Half of 0x0079 ‖ account ID ‖ ticket, big-endian).
    #[test]
    fn transaction_proposal_ids() {
        assert_eq!(
            s(
                keylet::transaction_proposal("rs2a4RFPjW6P7zLJhKUwxBMMhGxNYMEU4M", 68747193)
                    .unwrap()
            ),
            "7A1B804139E15B3F0C08D9854A2D47CE766A4720A06DA2D6CCBECFAAF9C5EDA1"
        );
        // Same account and number as a Ticket, another namespace: another ID.
        assert_ne!(
            keylet::transaction_proposal("rs2a4RFPjW6P7zLJhKUwxBMMhGxNYMEU4M", 68747193).unwrap(),
            keylet::ticket("rs2a4RFPjW6P7zLJhKUwxBMMhGxNYMEU4M", 68747193).unwrap()
        );
        assert!(keylet::transaction_proposal("not an address", 7).is_err());
    }

    // The keylet cases of xrpl.js hashes.test.ts.
    #[test]
    fn keylets_match_xrpl_js() {
        assert_eq!(
            s(keylet::trust_line(
                "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
                "rB5TihdPbKgMrkFqrqUC3yLdE8hhv4BdeY",
                "USD"
            )
            .unwrap()),
            "C683B5BB928F025F1E860D9D69D6C554C2202DE0D45877ADB3077DA4CB9E125C"
        );
        assert_eq!(
            s(keylet::trust_line(
                "rB5TihdPbKgMrkFqrqUC3yLdE8hhv4BdeY",
                "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
                "USD"
            )
            .unwrap()),
            "C683B5BB928F025F1E860D9D69D6C554C2202DE0D45877ADB3077DA4CB9E125C"
        );
        assert_eq!(
            s(keylet::trust_line(
                "r3kmLJN5D28dHuH8vZNUZpMC43pEHpaocV",
                "rUAMuQTfVhbfqUDuro7zzy4jj4Wq57MPTj",
                "UAM"
            )
            .unwrap()),
            "AE9ADDC584358E5847ADFC971834E471436FC3E9DE6EA1773DF49F419DC0F65E"
        );
        assert_eq!(
            s(keylet::offer("r32UufnaCGL82HubijgJGDmdE5hac7ZvLw", 137).unwrap()),
            "03F0AED09DEEE74CEF85CD57A0429D6113507CF759C597BABB4ADB752F734CE3"
        );
        assert_eq!(
            s(keylet::signer_list("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh").unwrap()),
            "778365D5180F5DF3016817D1F318527AD7410D83F8636CF48C43E8AF72AB49BF"
        );
        assert_eq!(
            s(keylet::escrow("rDx69ebzbowuqztksVDmZXjizTd12BVr4x", 84).unwrap()),
            "61E8E8ED53FA2CEBE192B23897071E9A75217BF5A410E9CB5B45AAB7AECA567A"
        );
        assert_eq!(
            s(keylet::payment_channel(
                "rDx69ebzbowuqztksVDmZXjizTd12BVr4x",
                "rLFtVprxUEfsH54eCWKsZrEQzMDsx1wqso",
                82
            )
            .unwrap()),
            "E35708503B3C3143FB522D749AAFCC296E8060F0FB371A9A56FAE0B1ED127366"
        );
        assert_eq!(
            s(keylet::vault("rDcMtA1XpH5DGwiaqFif2cYCvgk5vxHraS", 18).unwrap()),
            "9C3208D7F99E5644643542518859401A96C93D80CC5F757AF0DF1781046C0A6A"
        );
        assert_eq!(
            s(keylet::loan_broker("rNTrjogemt4dZD13PaqphezBWSmiApNH4K", 84).unwrap()),
            "E799B84AC949CE2D8F27435C784F15C72E6A23ACA6841BA6D2F37A1E5DA4110F"
        );
        assert_eq!(
            s(keylet::loan(
                "AEB642A65066A6E6F03D312713475D958E0B320B74AD1A76B5B2EABB752E52AA",
                1
            )
            .unwrap()),
            "E93874AB62125DF2E86FB6C724B261F8E654E0334715C4D7160C0F148CDC9B47"
        );
    }

    /// Every entry in the mainnet sample whose ID its own fields determine must
    /// hash to the `index` rippled gave it.
    fn issue(a: &Value) -> Asset {
        serde_json::from_value(a.clone()).unwrap()
    }

    #[test]
    fn keylets_match_mainnet_entries() {
        let path = format!(
            "{}/tests/fixtures/mainnet_ledger_objects.jsonl",
            env!("CARGO_MANIFEST_DIR")
        );
        let mut checked = std::collections::BTreeSet::new();
        for line in std::fs::read_to_string(path).unwrap().lines() {
            let o: Value = serde_json::from_str(line).unwrap();
            let str_of = |k: &str| o[k].as_str().unwrap();
            let u32_of = |k: &str| u32::try_from(o[k].as_u64().unwrap()).unwrap();
            let ty = str_of("LedgerEntryType");
            let computed = match ty {
                "AccountRoot" => keylet::account(str_of("Account")).unwrap(),
                "Check" => keylet::check(str_of("Account"), u32_of("Sequence")).unwrap(),
                "Offer" => keylet::offer(str_of("Account"), u32_of("Sequence")).unwrap(),
                "Ticket" => keylet::ticket(str_of("Account"), u32_of("TicketSequence")).unwrap(),
                "Delegate" => keylet::delegate(str_of("Account"), str_of("Authorize")).unwrap(),
                "RippleState" => keylet::trust_line(
                    o["LowLimit"]["issuer"].as_str().unwrap(),
                    o["HighLimit"]["issuer"].as_str().unwrap(),
                    o["Balance"]["currency"].as_str().unwrap(),
                )
                .unwrap(),
                "AMM" => keylet::amm(&issue(&o["Asset"]), &issue(&o["Asset2"])),
                "Amendments" => keylet::amendments(),
                "FeeSettings" => keylet::fee_settings(),
                "LedgerHashes" => keylet::ledger_hashes(),
                "DirectoryNode" if o.get("Owner").is_some() && o["RootIndex"] == o["index"] => {
                    keylet::owner_dir(str_of("Owner")).unwrap()
                }
                "SignerList" if o.get("Owner").is_some() => {
                    keylet::signer_list(str_of("Owner")).unwrap()
                }
                _ => continue,
            };
            assert_eq!(s(computed), str_of("index"), "{ty}");
            checked.insert(ty.to_string());
        }
        assert!(checked.len() >= 10, "checked only {checked:?}");
    }

    // xrpl.js hashes.test.ts: an AccountRoot, a pseudo-transaction, a Batch inner transaction.
    #[test]
    fn transaction_hashes_match_xrpl_js() {
        assert_eq!(
            s(keylet::account("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh").unwrap()),
            "2B6AC232AA4C4BE41BF49D2459FA4A0347E1B543A4C92FCEE0821C0201E2E9A8"
        );
        let inner = serde_json::json!({
            "Account": "rPMh7Pi9ct699iZUTWaytJUoHcJ7cgyziK", "Amount": "1000000",
            "Destination": "rJCxK2hX9tDMzbnn3cg1GU2g19Kfmhzxkp", "Fee": "0", "Flags": 0x4000_0000u32,
            "Sequence": 470, "SigningPubKey": "", "TransactionType": "Payment"
        });
        assert_eq!(
            s(hash_signed_tx(&inner).unwrap()),
            "9EDF5DB29F536DD3919037F1E8A72B040D075571A10C9000294C57B5ECEEA791"
        );
        let mut unsigned = inner.clone();
        unsigned["Flags"] = serde_json::json!(0);
        assert!(hash_signed_tx(&unsigned).is_err());
        let blob = hex::encode_upper(encode_transaction_json(&unsigned).unwrap());
        assert!(hash_signed_tx_blob(&blob).is_err());
    }

    // rippled 3.4.1 offline `sign` of the Payment in crypto::signing's tests:
    // its tx_json.hash for each key type.
    #[test]
    fn transaction_hashes_match_rippled() {
        for (blob, hash) in [
            (
                "120000220000000024000000016140000000000F424068400000000000000C7321030D58EB48B4420B1F7B9DF55087E0E29FEF0E8468F9A6825B01CA2C361042D43574473045022100BC95504DC72DDBDAA0F5EAA973EC07E057FD9A3E7500AC3CF07454C68219985E02200B0992C47857A867F5664BB6F74E62F086A59A0C31848E0FB3819127E8EC0A1281148049717CC948789F32F267ADC2582484E3DFA6988314B5F762798A53D543A014CAF8B297CFF8F2F937E8",
                "4A37F580F84306C73D3E38D9EB7C183A39154223CB173ACDD18BBB5C06BDD62C",
            ),
            (
                "120000220000000024000000016140000000000F424068400000000000000C7321ED01FA53FA5A7E77798F882ECE20B1ABC00BB358A9E55A202D0D0676BD0CE37A637440A7C427E6D84B1DB144466DF589D88C2F4CFC530743015EF5E5C31587FDA5334EB5A7E9C418DC17702A56860C28EEC2475098106330504543CEF0965D27EF570C8114D28B177E48D9A8D057E70F7E464B498367281B988314B5F762798A53D543A014CAF8B297CFF8F2F937E8",
                "05DD129B3CBA984E7DEB24FA2522C9DA9AAF4A518F1A01C78F2BD35B46298BF3",
            ),
        ] {
            assert_eq!(s(hash_signed_tx_blob(blob).unwrap()), hash);
            let json = decode_transaction_binary(&hex::decode(blob).unwrap()).unwrap();
            assert_eq!(s(hash_signed_tx(&json).unwrap()), hash);
        }
    }

    #[test]
    fn mpt_and_directory_ids() {
        let mptid = keylet::mpt_issuance_id(5, "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh").unwrap();
        assert!(mptid.to_string().starts_with("00000005"));
        let root = keylet::owner_dir("rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh").unwrap();
        assert_eq!(keylet::dir_page(&root, 0), root);
        assert_ne!(keylet::dir_page(&root, 1), root);
        let usd = Asset::token("USD", "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh").unwrap();
        assert_eq!(
            keylet::amm(&Asset::xrp(), &usd),
            keylet::amm(&usd, &Asset::xrp())
        );
    }

    /// AMM IDs with MPTs, as `rippled` 3.4.1's `ledger_entry` computes them
    /// (it names the ID even for a pool that does not exist; recorded on
    /// mainnet 2026-10-23).
    #[test]
    fn amm_ids_with_mpts_match_rippled() {
        let mpt = Asset::mpt("000004C463C52827307480341125DA0577DEFC38405B0E3E").unwrap();
        let mpt2 = Asset::mpt("00000001B5F762798A53D543A014CAF8B297CFF8F2F937E8").unwrap();
        let usd = Asset::token("USD", "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe").unwrap();
        for (a, b, id) in [
            (
                &mpt,
                &Asset::xrp(),
                "35E60BFF6FFB5DA64851F85529A4AD21DCE2F52216033C5FF19D6B6CD1D66A58",
            ),
            (
                &Asset::xrp(),
                &mpt,
                "35E60BFF6FFB5DA64851F85529A4AD21DCE2F52216033C5FF19D6B6CD1D66A58",
            ),
            (
                &mpt,
                &usd,
                "CC7C63472530979D2754287C561FB395F7F197931022D83D94BC3864FBF885BF",
            ),
            (
                &mpt,
                &mpt2,
                "FB25D090299975784793F31F4FFAB3C56D3CDF3B1C118A83454320A30589FCE3",
            ),
            (
                &Asset::xrp(),
                &usd,
                "FB7275EDC1C45EA2C6C1BB7D312D1EC35367EF11A2BD3C666636260F45A4A3A1",
            ),
        ] {
            assert_eq!(keylet::amm(a, b).to_string(), id, "{a} / {b}");
            assert_eq!(keylet::amm(b, a).to_string(), id, "{b} / {a}");
        }
        // The MPT book forms differ from each other and from the token form.
        let books = [
            keylet::book_base(&usd, &mpt, None),
            keylet::book_base(&mpt, &usd, None),
            keylet::book_base(&mpt, &mpt2, None),
            keylet::book_base(&usd, &Asset::xrp(), None),
            keylet::book_base(&usd, &Asset::xrp(), Some(&Hash256([7; 32]))),
        ];
        for (i, a) in books.iter().enumerate() {
            assert!(books.iter().skip(i + 1).all(|b| b != a));
        }
    }

    /// rippled's ID is the hash of its own re-serialization: a signed blob
    /// with two fields swapped (which rippled still reads) has the ID of the
    /// canonical one, not the hash of the bytes as sent.
    #[test]
    fn a_reordered_blob_has_the_canonical_id() {
        let canonical = "120000220000000024000000016140000000000F424068400000000000000C7321030D58EB48B4420B1F7B9DF55087E0E29FEF0E8468F9A6825B01CA2C361042D43574473045022100BC95504DC72DDBDAA0F5EAA973EC07E057FD9A3E7500AC3CF07454C68219985E02200B0992C47857A867F5664BB6F74E62F086A59A0C31848E0FB3819127E8EC0A1281148049717CC948789F32F267ADC2582484E3DFA6988314B5F762798A53D543A014CAF8B297CFF8F2F937E8";
        let reordered = canonical.replacen(
            "1200002200000000240000000161",
            "1200002400000001220000000061",
            1,
        );
        assert_ne!(reordered, canonical);
        let id = hash_signed_tx_blob(canonical).unwrap();
        assert_eq!(id, transaction_id(&hex::decode(canonical).unwrap()));
        assert_eq!(hash_signed_tx_blob(&reordered).unwrap(), id);
        assert_ne!(transaction_id(&hex::decode(&reordered).unwrap()), id);
    }

    /// rippled 3.4.1 `ledger_entry` answers (entryNotFound carries the index
    /// it computed), 2026-10-23, and a mainnet order-book directory.
    #[test]
    fn new_keylets_match_rippled() {
        const A: &str = "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh";
        const B: &str = "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe";
        const C: &str = "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1";
        assert_eq!(
            s(keylet::deposit_preauth_credentials(A, &[(B, "4B5943")]).unwrap()),
            "1FAD74A795A2148FE7FD370F37DBFD2D7D33A20236182B7450E37EE5368BC698"
        );
        for creds in [[(C, "AA"), (B, "4B5943")], [(B, "4B5943"), (C, "AA")]] {
            assert_eq!(
                s(keylet::deposit_preauth_credentials(A, &creds).unwrap()),
                "3769E2AD8BC6BCD48242A1FF7DBFE667A5CD78376B9704A0E4744BD3D81DB382"
            );
        }
        let xrp_bridge = XChainBridge::new(A, Asset::xrp(), B, Asset::xrp());
        assert_eq!(
            s(keylet::bridge(&xrp_bridge, A).unwrap()),
            "20C736B81A2632BE6A0FCE130FC3649334A041B79C6017896709F39B6059DB92"
        );
        assert_eq!(
            s(keylet::bridge(&xrp_bridge, B).unwrap()),
            "5CE45F9906FC077A90654A76C4B60302CC2F75ACE80F8DC8BCA7482AE782EA74"
        );
        assert!(keylet::bridge(&xrp_bridge, C).is_err());
        let token_bridge = XChainBridge::new(
            A,
            Asset::token("USD", C).unwrap(),
            B,
            Asset::token("USD", B).unwrap(),
        );
        let mpt = Asset::mpt("000004C463C52827307480341125DA0577DEFC38405B0E3E").unwrap();
        assert!(keylet::bridge(&XChainBridge::new(A, mpt, B, Asset::xrp()), A).is_err());
        assert_eq!(
            s(keylet::bridge(&token_bridge, A).unwrap()),
            "75705E90AEF08673970F9A5D1F7CB2EFA26426CAEACB3AB7DBB04724E2CAED04"
        );
        assert_eq!(
            s(keylet::xchain_owned_claim_id(&token_bridge, 5).unwrap()),
            "9A2056C0B047D9BA8E00A0171AF1746B6CDCCDB028D56F3BEDF7298F752B003D"
        );
        assert_eq!(
            s(keylet::xchain_owned_create_account_claim_id(&xrp_bridge, 7).unwrap()),
            "AB149AE49054FE238765E056A93DB965828BAA245BC8B09F4491E097743A5B5A"
        );
        assert_eq!(
            s(keylet::sponsorship(A, B).unwrap()),
            "2AACE00AD0C7A845AF761136F6CC1D2269652F556DC1B558D352CBE52198556F"
        );
        // Mainnet DirectoryNode (tests/fixtures/mainnet_ledger_objects.jsonl):
        // TakerPays BGHOUSE, TakerGets XRP, ExchangeRate 59038d7ea4c68000.
        let line = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/mainnet_ledger_objects.jsonl"
        ))
        .unwrap();
        let dir: Value = line
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .find(|v| {
                v["LedgerEntryType"] == "DirectoryNode" && v.get("TakerPaysCurrency").is_some()
            })
            .unwrap();
        let issuer = crate::address::encode_account_id(
            &<[u8; 20]>::try_from(hex::decode(dir["TakerPaysIssuer"].as_str().unwrap()).unwrap())
                .unwrap(),
        );
        let quality = u64::from_str_radix(dir["ExchangeRate"].as_str().unwrap(), 16).unwrap();
        assert_eq!(
            s(keylet::book_directory(
                &Asset::token(dir["TakerPaysCurrency"].as_str().unwrap(), &issuer).unwrap(),
                &Asset::xrp(),
                None,
                quality
            )),
            dir["RootIndex"].as_str().unwrap()
        );
        assert!(s(keylet::nftoken_page_min(A).unwrap()).ends_with(&"0".repeat(24)));
        assert!(s(keylet::nftoken_page_max(A).unwrap()).ends_with(&"F".repeat(24)));
    }
}
