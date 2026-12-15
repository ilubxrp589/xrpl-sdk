// @generated from rippled 3.5.0's server_definitions (LEDGER_ENTRY_FORMATS) by
// crates/xrpl-core/scripts/gen_ledger_objects.py: one struct per ledger entry type, its fields as
// rippled lists them, and each type's ledger entry flags (LEDGER_ENTRY_FLAGS) as a flags type.
// Regenerate: python3 gen_ledger_objects.py <server_definitions.json> <this file>
// Required fields are plain; optional and default ones (omitted from JSON at their default) are
// Option. UInt64, Blob and Number stay the strings rippled writes; objects and arrays stay JSON.

#![allow(clippy::upper_case_acronyms)]

use crate::flags::flags_type;
use crate::types::{AccountId, Amount, Hash128, Hash160, Hash192, Hash256};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `AMM` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::ledger_object::AMM;
///
/// let entry: AMM = serde_json::from_value(json!({
///     "LedgerEntryType": "AMM",
///     "Account": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1",
///     "LPTokenBalance": {
///         "currency": "03930D02208264E2E40EC1B0C09E4DB96EE197B1",
///         "issuer": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1",
///         "value": "1000"
///     },
///     "Asset": {"currency": "XRP"},
///     "Asset2": {"currency": "USD", "issuer": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe"},
///     "Flags": 0, "OwnerNode": "0"
/// }))?;
/// assert_eq!(entry.asset2["currency"], "USD");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AMM {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that sends the transaction or owns the entry (`Account`: a classic address). Required.
    #[serde(rename = "Account")]
    pub account: AccountId,
    /// The trading fee, in 1/100,000 (1000 = 1%) (`TradingFee`: a number). Optional.
    #[serde(
        rename = "TradingFee",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub trading_fee: Option<u16>,
    /// `VoteSlots`: a list. Optional.
    #[serde(rename = "VoteSlots", default, skip_serializing_if = "Option::is_none")]
    pub vote_slots: Option<Vec<Value>>,
    /// `AuctionSlot`: an object. Optional.
    #[serde(
        rename = "AuctionSlot",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub auction_slot: Option<Value>,
    /// `LPTokenBalance`: XRP in drops, a token, or an MPT. Required.
    #[serde(rename = "LPTokenBalance")]
    pub lp_token_balance: Amount,
    /// The pool's first asset (`Asset`: an asset: XRP, a token or an MPT). Required.
    #[serde(rename = "Asset")]
    pub asset: Value,
    /// The pool's second asset (`Asset2`: an asset: XRP, a token or an MPT). Required.
    #[serde(rename = "Asset2")]
    pub asset2: Value,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Optional.
    #[serde(
        rename = "PreviousTxnID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_txn_id: Option<Hash256>,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Optional.
    #[serde(
        rename = "PreviousTxnLgrSeq",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_txn_lgr_seq: Option<u32>,
}

flags_type!(
    /// The flags of a [`AccountRoot`] entry (`Flags`).
    ///
    /// ```
    /// use xrpl_core::flags::Flags;
    /// use xrpl_core::types::ledger_object::AccountRootFlags;
    ///
    /// let flags = AccountRootFlags::PASSWORD_SPENT | AccountRootFlags::REQUIRE_DEST_TAG;
    /// assert!(flags.contains(AccountRootFlags::REQUIRE_DEST_TAG));
    /// assert_eq!(u32::from(flags), 0x0003_0000);
    /// ```
    AccountRootFlags {
        /// `lsfPasswordSpent`: The account has used its one free regular-key change (a SetRegularKey signed with the master key costs no fee until then).
        PASSWORD_SPENT = 0x00010000,
        /// `lsfRequireDestTag`: Payments to the account must carry a DestinationTag (`asfRequireDest`).
        REQUIRE_DEST_TAG = 0x00020000,
        /// `lsfRequireAuth`: The account must authorize each trust line that holds its tokens (`asfRequireAuth`).
        REQUIRE_AUTH = 0x00040000,
        /// `lsfDisallowXRP`: The account asks not to be sent XRP (`asfDisallowXRP`; advisory, not enforced).
        DISALLOW_XRP = 0x00080000,
        /// `lsfDisableMaster`: The master key cannot sign for the account (`asfDisableMaster`).
        DISABLE_MASTER = 0x00100000,
        /// `lsfNoFreeze`: The account has given up freezing its tokens, for good (`asfNoFreeze`).
        NO_FREEZE = 0x00200000,
        /// `lsfGlobalFreeze`: All tokens the account issues are frozen (`asfGlobalFreeze`).
        GLOBAL_FREEZE = 0x00400000,
        /// `lsfDefaultRipple`: New trust lines to the account allow rippling by default (`asfDefaultRipple`).
        DEFAULT_RIPPLE = 0x00800000,
        /// `lsfDepositAuth`: Only preauthorized accounts may send the account funds (`asfDepositAuth`).
        DEPOSIT_AUTH = 0x01000000,
        /// `lsfDisallowIncomingNFTokenOffer`: Others may not make NFT offers to the account (`asfDisallowIncomingNFTokenOffer`).
        DISALLOW_INCOMING_NFTOKEN_OFFER = 0x04000000,
        /// `lsfDisallowIncomingCheck`: Others may not create checks to the account (`asfDisallowIncomingCheck`).
        DISALLOW_INCOMING_CHECK = 0x08000000,
        /// `lsfDisallowIncomingPayChan`: Others may not open payment channels to the account (`asfDisallowIncomingPayChan`).
        DISALLOW_INCOMING_PAY_CHAN = 0x10000000,
        /// `lsfDisallowIncomingTrustline`: Others may not open trust lines to the account (`asfDisallowIncomingTrustline`).
        DISALLOW_INCOMING_TRUSTLINE = 0x20000000,
        /// `lsfAllowTrustLineLocking`: The account's tokens may be locked in escrow (`asfAllowTrustLineLocking`).
        ALLOW_TRUST_LINE_LOCKING = 0x40000000,
        /// `lsfAllowTrustLineClawback`: The account may claw back the tokens it issues (`asfAllowTrustLineClawback`).
        ALLOW_TRUST_LINE_CLAWBACK = 0x80000000,
    }
);

/// `AccountRoot` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::flags::Flags;
/// use xrpl_core::types::Amount;
/// use xrpl_core::types::ledger_object::{AccountRoot, AccountRootFlags};
///
/// let entry: AccountRoot = serde_json::from_value(json!({
///     "LedgerEntryType": "AccountRoot",
///     "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Sequence": 5,
///     "Balance": "1000000000",
///     "OwnerCount": 0,
///     "Flags": 8388608, "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.balance, Amount::Xrp(1_000_000_000));
/// assert!(entry.flags.contains(AccountRootFlags::DEFAULT_RIPPLE));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct AccountRoot {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: AccountRootFlags,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that sends the transaction or owns the entry (`Account`: a classic address). Required.
    #[serde(rename = "Account")]
    pub account: AccountId,
    /// The sequence number (`Sequence`: a number). Required.
    #[serde(rename = "Sequence")]
    pub sequence: u32,
    /// The balance (`Balance`: XRP in drops, a token, or an MPT). Required.
    #[serde(rename = "Balance")]
    pub balance: Amount,
    /// How many entries the account owns (each needs reserve) (`OwnerCount`: a number). Required.
    #[serde(rename = "OwnerCount")]
    pub owner_count: u32,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
    /// `AccountTxnID`: 256 bits, hex. Optional.
    #[serde(
        rename = "AccountTxnID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub account_txn_id: Option<Hash256>,
    /// The regular key pair's account; absent to remove it (`RegularKey`: a classic address). Optional.
    #[serde(
        rename = "RegularKey",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub regular_key: Option<AccountId>,
    /// The MD5 of an email address, for an avatar (`EmailHash`: 128 bits, hex). Optional.
    #[serde(rename = "EmailHash", default, skip_serializing_if = "Option::is_none")]
    pub email_hash: Option<Hash128>,
    /// `WalletLocator`: 256 bits, hex. Optional.
    #[serde(
        rename = "WalletLocator",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub wallet_locator: Option<Hash256>,
    /// `WalletSize`: a number. Optional.
    #[serde(
        rename = "WalletSize",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub wallet_size: Option<u32>,
    /// A public key for sending the account encrypted messages (`MessageKey`: bytes, hex). Optional.
    #[serde(
        rename = "MessageKey",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub message_key: Option<String>,
    /// The fee on transfers of the account's tokens, in billionths over 1,000,000,000 (`TransferRate`: a number). Optional.
    #[serde(
        rename = "TransferRate",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub transfer_rate: Option<u32>,
    /// A domain the account claims, hex (ASCII, lower case) (`Domain`: bytes, hex). Optional.
    #[serde(rename = "Domain", default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<String>,
    /// Significant digits for offers of the account's tokens (3–15; 0 clears) (`TickSize`: a number). Optional.
    #[serde(rename = "TickSize", default, skip_serializing_if = "Option::is_none")]
    pub tick_size: Option<u8>,
    /// How many tickets to create (`TicketCount`: a number). Optional.
    #[serde(
        rename = "TicketCount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub ticket_count: Option<u32>,
    /// An account allowed to mint NFTs for this one (`NFTokenMinter`: a classic address). Optional.
    #[serde(
        rename = "NFTokenMinter",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub nf_token_minter: Option<AccountId>,
    /// `MintedNFTokens`: a number. Optional.
    #[serde(
        rename = "MintedNFTokens",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub minted_nf_tokens: Option<u32>,
    /// `BurnedNFTokens`: a number. Optional.
    #[serde(
        rename = "BurnedNFTokens",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub burned_nf_tokens: Option<u32>,
    /// `FirstNFTokenSequence`: a number. Optional.
    #[serde(
        rename = "FirstNFTokenSequence",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub first_nf_token_sequence: Option<u32>,
    /// `SponsoredOwnerCount`: a number. Optional.
    #[serde(
        rename = "SponsoredOwnerCount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub sponsored_owner_count: Option<u32>,
    /// `SponsoringOwnerCount`: a number. Optional.
    #[serde(
        rename = "SponsoringOwnerCount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub sponsoring_owner_count: Option<u32>,
    /// `SponsoringAccountCount`: a number. Optional.
    #[serde(
        rename = "SponsoringAccountCount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub sponsoring_account_count: Option<u32>,
    /// `AMMID`: 256 bits, hex. Optional.
    #[serde(rename = "AMMID", default, skip_serializing_if = "Option::is_none")]
    pub amm_id: Option<Hash256>,
    /// `VaultID`: 256 bits, hex. Optional.
    #[serde(rename = "VaultID", default, skip_serializing_if = "Option::is_none")]
    pub vault_id: Option<Hash256>,
    /// `LoanBrokerID`: 256 bits, hex. Optional.
    #[serde(
        rename = "LoanBrokerID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub loan_broker_id: Option<Hash256>,
}

/// `Amendments` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::ledger_object::Amendments;
///
/// let entry: Amendments = serde_json::from_value(json!({
///     "LedgerEntryType": "Amendments",
///     "Amendments": ["42426C4D4F1009EE67080A9B7965B44656D7714D104A72F9B4369F97ABF044EE"],
///     "Flags": 0
/// }))?;
/// assert_eq!(entry.amendments.map(|ids| ids.len()), Some(1));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Amendments {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// `Amendments`: a list of 256-bit IDs. Optional.
    #[serde(
        rename = "Amendments",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub amendments: Option<Vec<Hash256>>,
    /// `Majorities`: a list. Optional.
    #[serde(
        rename = "Majorities",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub majorities: Option<Vec<Value>>,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Optional.
    #[serde(
        rename = "PreviousTxnID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_txn_id: Option<Hash256>,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Optional.
    #[serde(
        rename = "PreviousTxnLgrSeq",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_txn_lgr_seq: Option<u32>,
}

/// `Bridge` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::Amount;
/// use xrpl_core::types::ledger_object::Bridge;
///
/// let entry: Bridge = serde_json::from_value(json!({
///     "LedgerEntryType": "Bridge",
///     "Account": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "SignatureReward": "100",
///     "XChainBridge": {
///         "LockingChainDoor": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///         "LockingChainIssue": {"currency": "XRP"},
///         "IssuingChainDoor": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///         "IssuingChainIssue": {"currency": "XRP"}
///     },
///     "XChainClaimID": "0",
///     "XChainAccountCreateCount": "1",
///     "XChainAccountClaimCount": "0",
///     "Flags": 0, "OwnerNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.signature_reward, Amount::Xrp(100));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Bridge {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that sends the transaction or owns the entry (`Account`: a classic address). Required.
    #[serde(rename = "Account")]
    pub account: AccountId,
    /// `SignatureReward`: XRP in drops, a token, or an MPT. Required.
    #[serde(rename = "SignatureReward")]
    pub signature_reward: Amount,
    /// `MinAccountCreateAmount`: XRP in drops, a token, or an MPT. Optional.
    #[serde(
        rename = "MinAccountCreateAmount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub min_account_create_amount: Option<Amount>,
    /// `XChainBridge`: a cross-chain bridge. Required.
    #[serde(rename = "XChainBridge")]
    pub x_chain_bridge: Value,
    /// `XChainClaimID`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Required.
    #[serde(rename = "XChainClaimID")]
    pub x_chain_claim_id: String,
    /// `XChainAccountCreateCount`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Required.
    #[serde(rename = "XChainAccountCreateCount")]
    pub x_chain_account_create_count: String,
    /// `XChainAccountClaimCount`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Required.
    #[serde(rename = "XChainAccountClaimCount")]
    pub x_chain_account_claim_count: String,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
}

/// `Check` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::ledger_object::Check;
///
/// let entry: Check = serde_json::from_value(json!({
///     "LedgerEntryType": "Check",
///     "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "SendMax": "1000000",
///     "Sequence": 5,
///     "Flags": 0, "OwnerNode": "0", "DestinationNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.destination.to_string(), "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Check {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that sends the transaction or owns the entry (`Account`: a classic address). Required.
    #[serde(rename = "Account")]
    pub account: AccountId,
    /// The account that receives it (`Destination`: a classic address). Required.
    #[serde(rename = "Destination")]
    pub destination: AccountId,
    /// The most the sender will spend, in any currency (`SendMax`: XRP in drops, a token, or an MPT). Required.
    #[serde(rename = "SendMax")]
    pub send_max: Amount,
    /// The sequence number (`Sequence`: a number). Required.
    #[serde(rename = "Sequence")]
    pub sequence: u32,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// `DestinationNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Required.
    #[serde(rename = "DestinationNode")]
    pub destination_node: String,
    /// When it expires (ledger time: seconds since 2000-01-01) (`Expiration`: a number). Optional.
    #[serde(
        rename = "Expiration",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub expiration: Option<u32>,
    /// An ID of the sender's choosing, such as an invoice number (`InvoiceID`: 256 bits, hex). Optional.
    #[serde(rename = "InvoiceID", default, skip_serializing_if = "Option::is_none")]
    pub invoice_id: Option<Hash256>,
    /// A tag the sender uses to tell its own payments apart (`SourceTag`: a number). Optional.
    #[serde(rename = "SourceTag", default, skip_serializing_if = "Option::is_none")]
    pub source_tag: Option<u32>,
    /// A tag the destination uses to tell its senders apart (`DestinationTag`: a number). Optional.
    #[serde(
        rename = "DestinationTag",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub destination_tag: Option<u32>,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
}

flags_type!(
    /// The flags of a [`Credential`] entry (`Flags`).
    ///
    /// ```
    /// use xrpl_core::flags::Flags;
    /// use xrpl_core::types::ledger_object::CredentialFlags;
    ///
    /// let flags = CredentialFlags::ACCEPTED;
    /// assert!(flags.contains(CredentialFlags::ACCEPTED));
    /// assert!(!CredentialFlags::empty().contains(flags));
    /// assert_eq!(u32::from(flags), 0x0001_0000);
    /// ```
    CredentialFlags {
        /// `lsfAccepted`: The subject has accepted the credential.
        ACCEPTED = 0x00010000,
    }
);

/// `Credential` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::flags::Flags;
/// use xrpl_core::types::ledger_object::{Credential, CredentialFlags};
///
/// let entry: Credential = serde_json::from_value(json!({
///     "LedgerEntryType": "Credential",
///     "Subject": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "Issuer": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "CredentialType": "4B5943",
///     "Flags": 65536, "IssuerNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.subject.to_string(), "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe");
/// assert!(entry.flags.contains(CredentialFlags::ACCEPTED));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Credential {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: CredentialFlags,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account a credential is about (`Subject`: a classic address). Required.
    #[serde(rename = "Subject")]
    pub subject: AccountId,
    /// The issuer (`Issuer`: a classic address). Required.
    #[serde(rename = "Issuer")]
    pub issuer: AccountId,
    /// The credential's type, hex (`CredentialType`: bytes, hex). Required.
    #[serde(rename = "CredentialType")]
    pub credential_type: String,
    /// When it expires (ledger time: seconds since 2000-01-01) (`Expiration`: a number). Optional.
    #[serde(
        rename = "Expiration",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub expiration: Option<u32>,
    /// A URI, hex (`URI`: bytes, hex). Optional.
    #[serde(rename = "URI", default, skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
    /// `IssuerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Required.
    #[serde(rename = "IssuerNode")]
    pub issuer_node: String,
    /// `SubjectNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Optional.
    #[serde(
        rename = "SubjectNode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub subject_node: Option<String>,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
}

/// `DID` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::ledger_object::DID;
///
/// let entry: DID = serde_json::from_value(json!({
///     "LedgerEntryType": "DID",
///     "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "URI": "68747470733A2F2F6578616D706C652E636F6D2F6974656D2E6A736F6E",
///     "Flags": 0, "OwnerNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(
///     entry.uri.as_deref(),
///     Some("68747470733A2F2F6578616D706C652E636F6D2F6974656D2E6A736F6E")
/// );
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DID {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that sends the transaction or owns the entry (`Account`: a classic address). Required.
    #[serde(rename = "Account")]
    pub account: AccountId,
    /// The DID document, hex (`DIDDocument`: bytes, hex). Optional.
    #[serde(
        rename = "DIDDocument",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub did_document: Option<String>,
    /// A URI, hex (`URI`: bytes, hex). Optional.
    #[serde(rename = "URI", default, skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
    /// Data, hex (`Data`: bytes, hex). Optional.
    #[serde(rename = "Data", default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
}

/// `Delegate` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::ledger_object::Delegate;
///
/// let entry: Delegate = serde_json::from_value(json!({
///     "LedgerEntryType": "Delegate",
///     "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Authorize": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "Permissions": [{"Permission": {"PermissionValue": "Payment"}}],
///     "Flags": 0, "OwnerNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.authorize.to_string(), "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Delegate {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that sends the transaction or owns the entry (`Account`: a classic address). Required.
    #[serde(rename = "Account")]
    pub account: AccountId,
    /// The account to authorize (`Authorize`: a classic address). Required.
    #[serde(rename = "Authorize")]
    pub authorize: AccountId,
    /// The transaction types or granular permissions to grant (`Permissions`: a list). Required.
    #[serde(rename = "Permissions")]
    pub permissions: Vec<Value>,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// `DestinationNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Optional.
    #[serde(
        rename = "DestinationNode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub destination_node: Option<String>,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
}

/// `DepositPreauth` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::ledger_object::DepositPreauth;
///
/// let entry: DepositPreauth = serde_json::from_value(json!({
///     "LedgerEntryType": "DepositPreauth",
///     "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Authorize": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "Flags": 0, "OwnerNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(
///     entry.authorize.map(|id| id.to_string()).as_deref(),
///     Some("rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe")
/// );
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DepositPreauth {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that sends the transaction or owns the entry (`Account`: a classic address). Required.
    #[serde(rename = "Account")]
    pub account: AccountId,
    /// The account to authorize (`Authorize`: a classic address). Optional.
    #[serde(rename = "Authorize", default, skip_serializing_if = "Option::is_none")]
    pub authorize: Option<AccountId>,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
    /// Credentials to authorize (`AuthorizeCredentials`: a list). Optional.
    #[serde(
        rename = "AuthorizeCredentials",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub authorize_credentials: Option<Vec<Value>>,
}

flags_type!(
    /// The flags of a [`DirectoryNode`] entry (`Flags`).
    ///
    /// ```
    /// use xrpl_core::flags::Flags;
    /// use xrpl_core::types::ledger_object::DirectoryNodeFlags;
    ///
    /// let flags = DirectoryNodeFlags::NFTOKEN_BUY_OFFERS;
    /// assert!(flags.contains(DirectoryNodeFlags::NFTOKEN_BUY_OFFERS));
    /// assert!(!DirectoryNodeFlags::empty().contains(flags));
    /// assert_eq!(u32::from(flags), 0x0000_0001);
    /// ```
    DirectoryNodeFlags {
        /// `lsfNFTokenBuyOffers`: The directory lists buy offers for an NFT.
        NFTOKEN_BUY_OFFERS = 0x00000001,
        /// `lsfNFTokenSellOffers`: The directory lists sell offers for an NFT.
        NFTOKEN_SELL_OFFERS = 0x00000002,
    }
);

/// `DirectoryNode` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::flags::Flags;
/// use xrpl_core::types::ledger_object::{DirectoryNode, DirectoryNodeFlags};
///
/// let entry: DirectoryNode = serde_json::from_value(json!({
///     "LedgerEntryType": "DirectoryNode",
///     "Indexes": ["D50092E5B3F02AC1145272FFB88F22C8D8CF82EE330E10EBFDC29E7A0635660C"],
///     "RootIndex": "00000299BD60630F6C37B91FB1FDA6979E59D19E9D42C2DBF39ABBEF66F6FBB8",
///     "NFTokenID": "00081388DC1AB4937C899037B2FDFC3CB20F6F64E73120BB5F8AA66A00000228",
///     "Flags": 1
/// }))?;
/// assert_eq!(entry.indexes.len(), 1);
/// assert!(entry.flags.contains(DirectoryNodeFlags::NFTOKEN_BUY_OFFERS));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DirectoryNode {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: DirectoryNodeFlags,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that owns the entry (`Owner`: a classic address). Optional.
    #[serde(rename = "Owner", default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<AccountId>,
    /// `TakerPaysCurrency`: 160 bits, hex. Optional.
    #[serde(
        rename = "TakerPaysCurrency",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub taker_pays_currency: Option<Hash160>,
    /// `TakerPaysIssuer`: 160 bits, hex. Optional.
    #[serde(
        rename = "TakerPaysIssuer",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub taker_pays_issuer: Option<Hash160>,
    /// `TakerPaysMPT`: 192 bits, hex. Optional.
    #[serde(
        rename = "TakerPaysMPT",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub taker_pays_mpt: Option<Hash192>,
    /// `TakerGetsCurrency`: 160 bits, hex. Optional.
    #[serde(
        rename = "TakerGetsCurrency",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub taker_gets_currency: Option<Hash160>,
    /// `TakerGetsIssuer`: 160 bits, hex. Optional.
    #[serde(
        rename = "TakerGetsIssuer",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub taker_gets_issuer: Option<Hash160>,
    /// `TakerGetsMPT`: 192 bits, hex. Optional.
    #[serde(
        rename = "TakerGetsMPT",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub taker_gets_mpt: Option<Hash192>,
    /// `ExchangeRate`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Optional.
    #[serde(
        rename = "ExchangeRate",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub exchange_rate: Option<String>,
    /// `Indexes`: a list of 256-bit IDs. Required.
    #[serde(rename = "Indexes")]
    pub indexes: Vec<Hash256>,
    /// `RootIndex`: 256 bits, hex. Required.
    #[serde(rename = "RootIndex")]
    pub root_index: Hash256,
    /// `IndexNext`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Optional.
    #[serde(rename = "IndexNext", default, skip_serializing_if = "Option::is_none")]
    pub index_next: Option<String>,
    /// `IndexPrevious`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Optional.
    #[serde(
        rename = "IndexPrevious",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub index_previous: Option<String>,
    /// An NFT's ID (`NFTokenID`: 256 bits, hex). Optional.
    #[serde(rename = "NFTokenID", default, skip_serializing_if = "Option::is_none")]
    pub nf_token_id: Option<Hash256>,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Optional.
    #[serde(
        rename = "PreviousTxnID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_txn_id: Option<Hash256>,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Optional.
    #[serde(
        rename = "PreviousTxnLgrSeq",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_txn_lgr_seq: Option<u32>,
    /// A permissioned domain's ID (`DomainID`: 256 bits, hex). Optional.
    #[serde(rename = "DomainID", default, skip_serializing_if = "Option::is_none")]
    pub domain_id: Option<Hash256>,
}

/// `Escrow` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::ledger_object::Escrow;
///
/// let entry: Escrow = serde_json::from_value(json!({
///     "LedgerEntryType": "Escrow",
///     "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "Amount": "1000000",
///     "Flags": 0, "OwnerNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.destination.to_string(), "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Escrow {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that sends the transaction or owns the entry (`Account`: a classic address). Required.
    #[serde(rename = "Account")]
    pub account: AccountId,
    /// The sequence number (`Sequence`: a number). Optional.
    #[serde(rename = "Sequence", default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<u32>,
    /// The account that receives it (`Destination`: a classic address). Required.
    #[serde(rename = "Destination")]
    pub destination: AccountId,
    /// How much (`Amount`: XRP in drops, a token, or an MPT). Required.
    #[serde(rename = "Amount")]
    pub amount: Amount,
    /// A PREIMAGE-SHA-256 crypto-condition that must be fulfilled (`Condition`: bytes, hex). Optional.
    #[serde(rename = "Condition", default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
    /// The time after which it can be cancelled (ledger time) (`CancelAfter`: a number). Optional.
    #[serde(
        rename = "CancelAfter",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub cancel_after: Option<u32>,
    /// The time after which it can be finished (ledger time) (`FinishAfter`: a number). Optional.
    #[serde(
        rename = "FinishAfter",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub finish_after: Option<u32>,
    /// `Bytecode`: bytes, hex. Optional.
    #[serde(rename = "Bytecode", default, skip_serializing_if = "Option::is_none")]
    pub bytecode: Option<String>,
    /// Data, hex (`Data`: bytes, hex). Optional.
    #[serde(rename = "Data", default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    /// A tag the sender uses to tell its own payments apart (`SourceTag`: a number). Optional.
    #[serde(rename = "SourceTag", default, skip_serializing_if = "Option::is_none")]
    pub source_tag: Option<u32>,
    /// A tag the destination uses to tell its senders apart (`DestinationTag`: a number). Optional.
    #[serde(
        rename = "DestinationTag",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub destination_tag: Option<u32>,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
    /// `DestinationNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Optional.
    #[serde(
        rename = "DestinationNode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub destination_node: Option<String>,
    /// The fee on transfers of the account's tokens, in billionths over 1,000,000,000 (`TransferRate`: a number). Optional.
    #[serde(
        rename = "TransferRate",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub transfer_rate: Option<u32>,
    /// `IssuerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Optional.
    #[serde(
        rename = "IssuerNode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub issuer_node: Option<String>,
}

/// `FeeSettings` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::Amount;
/// use xrpl_core::types::ledger_object::FeeSettings;
///
/// let entry: FeeSettings = serde_json::from_value(json!({
///     "LedgerEntryType": "FeeSettings",
///     "BaseFeeDrops": "10",
///     "ReserveBaseDrops": "1000000",
///     "ReserveIncrementDrops": "200000",
///     "Flags": 0
/// }))?;
/// assert_eq!(entry.reserve_base_drops, Some(Amount::Xrp(1_000_000)));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct FeeSettings {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// `BaseFee`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Optional.
    #[serde(rename = "BaseFee", default, skip_serializing_if = "Option::is_none")]
    pub base_fee: Option<String>,
    /// `ReferenceFeeUnits`: a number. Optional.
    #[serde(
        rename = "ReferenceFeeUnits",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub reference_fee_units: Option<u32>,
    /// `ReserveBase`: a number. Optional.
    #[serde(
        rename = "ReserveBase",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub reserve_base: Option<u32>,
    /// `ReserveIncrement`: a number. Optional.
    #[serde(
        rename = "ReserveIncrement",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub reserve_increment: Option<u32>,
    /// The reference transaction cost, in drops (`BaseFeeDrops`: XRP in drops, a token, or an MPT). Optional.
    #[serde(
        rename = "BaseFeeDrops",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub base_fee_drops: Option<Amount>,
    /// The account reserve, in drops (`ReserveBaseDrops`: XRP in drops, a token, or an MPT). Optional.
    #[serde(
        rename = "ReserveBaseDrops",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub reserve_base_drops: Option<Amount>,
    /// The reserve per owned entry, in drops (`ReserveIncrementDrops`: XRP in drops, a token, or an MPT). Optional.
    #[serde(
        rename = "ReserveIncrementDrops",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub reserve_increment_drops: Option<Amount>,
    /// `GasLimit`: a number. Optional.
    #[serde(rename = "GasLimit", default, skip_serializing_if = "Option::is_none")]
    pub gas_limit: Option<u32>,
    /// `BytecodeSizeLimit`: a number. Optional.
    #[serde(
        rename = "BytecodeSizeLimit",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub bytecode_size_limit: Option<u32>,
    /// `GasPrice`: a number. Optional.
    #[serde(rename = "GasPrice", default, skip_serializing_if = "Option::is_none")]
    pub gas_price: Option<u32>,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Optional.
    #[serde(
        rename = "PreviousTxnID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_txn_id: Option<Hash256>,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Optional.
    #[serde(
        rename = "PreviousTxnLgrSeq",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_txn_lgr_seq: Option<u32>,
}

/// `LedgerHashes` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::ledger_object::LedgerHashes;
///
/// let entry: LedgerHashes = serde_json::from_value(json!({
///     "LedgerEntryType": "LedgerHashes",
///     "Hashes": ["5A76D6976A3598E3DAD0B1B177F10C8032EAEEDA0A084F8C8B9419C1416D73D1"],
///     "Flags": 0
/// }))?;
/// assert_eq!(entry.hashes.len(), 1);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LedgerHashes {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// `FirstLedgerSequence`: a number. Optional.
    #[serde(
        rename = "FirstLedgerSequence",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub first_ledger_sequence: Option<u32>,
    /// `LastLedgerSequence`: a number. Optional.
    #[serde(
        rename = "LastLedgerSequence",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub last_ledger_sequence: Option<u32>,
    /// `Hashes`: a list of 256-bit IDs. Required.
    #[serde(rename = "Hashes")]
    pub hashes: Vec<Hash256>,
}

flags_type!(
    /// The flags of a [`Loan`] entry (`Flags`).
    ///
    /// ```
    /// use xrpl_core::flags::Flags;
    /// use xrpl_core::types::ledger_object::LoanFlags;
    ///
    /// let flags = LoanFlags::LOAN_DEFAULT;
    /// assert!(flags.contains(LoanFlags::LOAN_DEFAULT));
    /// assert!(!LoanFlags::empty().contains(flags));
    /// assert_eq!(u32::from(flags), 0x0001_0000);
    /// ```
    LoanFlags {
        /// `lsfLoanDefault`: The loan has defaulted.
        LOAN_DEFAULT = 0x00010000,
        /// `lsfLoanImpaired`: The loan is impaired.
        LOAN_IMPAIRED = 0x00020000,
        /// `lsfLoanOverpayment`: The loan accepts overpayments.
        LOAN_OVERPAYMENT = 0x00040000,
    }
);

/// `Loan` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::flags::Flags;
/// use xrpl_core::types::ledger_object::{Loan, LoanFlags};
///
/// let entry: Loan = serde_json::from_value(json!({
///     "LedgerEntryType": "Loan",
///     "LoanBrokerID": "30BF70FA03BF434831FF6BB9574F7A455A0513AC8DC6F01A10C9A3E77B58029F",
///     "LoanSequence": 1,
///     "Borrower": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "StartDate": 843321657,
///     "PaymentInterval": 2592000,
///     "PeriodicPayment": "1000",
///     "Flags": 262144, "PreviousTxnLgrSeq": 92436010, "OwnerNode": "0", "LoanBrokerNode": "0",
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(
///     entry.loan_broker_id.to_string(),
///     "30BF70FA03BF434831FF6BB9574F7A455A0513AC8DC6F01A10C9A3E77B58029F"
/// );
/// assert!(entry.flags.contains(LoanFlags::LOAN_OVERPAYMENT));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Loan {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: LoanFlags,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// `LoanBrokerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Required.
    #[serde(rename = "LoanBrokerNode")]
    pub loan_broker_node: String,
    /// `LoanBrokerID`: 256 bits, hex. Required.
    #[serde(rename = "LoanBrokerID")]
    pub loan_broker_id: Hash256,
    /// `LoanSequence`: a number. Required.
    #[serde(rename = "LoanSequence")]
    pub loan_sequence: u32,
    /// `Borrower`: a classic address. Required.
    #[serde(rename = "Borrower")]
    pub borrower: AccountId,
    /// `LoanOriginationFee`: a decimal number, as a string. Optional.
    #[serde(
        rename = "LoanOriginationFee",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub loan_origination_fee: Option<String>,
    /// `LoanServiceFee`: a decimal number, as a string. Optional.
    #[serde(
        rename = "LoanServiceFee",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub loan_service_fee: Option<String>,
    /// `LatePaymentFee`: a decimal number, as a string. Optional.
    #[serde(
        rename = "LatePaymentFee",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub late_payment_fee: Option<String>,
    /// `ClosePaymentFee`: a decimal number, as a string. Optional.
    #[serde(
        rename = "ClosePaymentFee",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub close_payment_fee: Option<String>,
    /// `OverpaymentFee`: a number. Optional.
    #[serde(
        rename = "OverpaymentFee",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub overpayment_fee: Option<u32>,
    /// `InterestRate`: a number. Optional.
    #[serde(
        rename = "InterestRate",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub interest_rate: Option<u32>,
    /// `LateInterestRate`: a number. Optional.
    #[serde(
        rename = "LateInterestRate",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub late_interest_rate: Option<u32>,
    /// `CloseInterestRate`: a number. Optional.
    #[serde(
        rename = "CloseInterestRate",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub close_interest_rate: Option<u32>,
    /// `OverpaymentInterestRate`: a number. Optional.
    #[serde(
        rename = "OverpaymentInterestRate",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub overpayment_interest_rate: Option<u32>,
    /// `StartDate`: a number. Required.
    #[serde(rename = "StartDate")]
    pub start_date: u32,
    /// `PaymentInterval`: a number. Required.
    #[serde(rename = "PaymentInterval")]
    pub payment_interval: u32,
    /// `GracePeriod`: a number. Optional.
    #[serde(
        rename = "GracePeriod",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub grace_period: Option<u32>,
    /// `PreviousPaymentDueDate`: a number. Optional.
    #[serde(
        rename = "PreviousPaymentDueDate",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_payment_due_date: Option<u32>,
    /// `NextPaymentDueDate`: a number. Optional.
    #[serde(
        rename = "NextPaymentDueDate",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub next_payment_due_date: Option<u32>,
    /// `PaymentRemaining`: a number. Optional.
    #[serde(
        rename = "PaymentRemaining",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub payment_remaining: Option<u32>,
    /// `PeriodicPayment`: a decimal number, as a string. Required.
    #[serde(rename = "PeriodicPayment")]
    pub periodic_payment: String,
    /// `PrincipalOutstanding`: a decimal number, as a string. Optional.
    #[serde(
        rename = "PrincipalOutstanding",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub principal_outstanding: Option<String>,
    /// `TotalValueOutstanding`: a decimal number, as a string. Optional.
    #[serde(
        rename = "TotalValueOutstanding",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub total_value_outstanding: Option<String>,
    /// `ManagementFeeOutstanding`: a decimal number, as a string. Optional.
    #[serde(
        rename = "ManagementFeeOutstanding",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub management_fee_outstanding: Option<String>,
    /// `LoanScale`: a signed number. Optional.
    #[serde(rename = "LoanScale", default, skip_serializing_if = "Option::is_none")]
    pub loan_scale: Option<i32>,
}

flags_type!(
    /// The flags of a [`LoanBroker`] entry (`Flags`).
    ///
    /// ```
    /// use xrpl_core::flags::Flags;
    /// use xrpl_core::types::ledger_object::LoanBrokerFlags;
    ///
    /// let flags = LoanBrokerFlags::LOAN_BROKER_PRIVATE;
    /// assert!(flags.contains(LoanBrokerFlags::LOAN_BROKER_PRIVATE));
    /// assert!(!LoanBrokerFlags::empty().contains(flags));
    /// assert_eq!(u32::from(flags), 0x0001_0000);
    /// ```
    LoanBrokerFlags {
        /// `lsfLoanBrokerPrivate`: A private loan broker (`tfLoanBrokerPrivate`): only members of its permissioned domain (`DomainID`) may borrow from it.
        LOAN_BROKER_PRIVATE = 0x00010000,
    }
);

/// `LoanBroker` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::flags::Flags;
/// use xrpl_core::types::ledger_object::{LoanBroker, LoanBrokerFlags};
///
/// let entry: LoanBroker = serde_json::from_value(json!({
///     "LedgerEntryType": "LoanBroker",
///     "Sequence": 5,
///     "VaultID": "1C09AD34A51B4B01A2C6675E748087AC85DBDD9247AC2D42D8CF3CA9F7AE8B3B",
///     "Account": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1",
///     "Owner": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "LoanSequence": 1,
///     "Flags": 65536, "PreviousTxnLgrSeq": 92436010, "OwnerNode": "0", "VaultNode": "0",
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(
///     entry.vault_id.to_string(),
///     "1C09AD34A51B4B01A2C6675E748087AC85DBDD9247AC2D42D8CF3CA9F7AE8B3B"
/// );
/// assert!(entry.flags.contains(LoanBrokerFlags::LOAN_BROKER_PRIVATE));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct LoanBroker {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: LoanBrokerFlags,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
    /// The sequence number (`Sequence`: a number). Required.
    #[serde(rename = "Sequence")]
    pub sequence: u32,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// `VaultNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Required.
    #[serde(rename = "VaultNode")]
    pub vault_node: String,
    /// `VaultID`: 256 bits, hex. Required.
    #[serde(rename = "VaultID")]
    pub vault_id: Hash256,
    /// The account that sends the transaction or owns the entry (`Account`: a classic address). Required.
    #[serde(rename = "Account")]
    pub account: AccountId,
    /// The account that owns the entry (`Owner`: a classic address). Required.
    #[serde(rename = "Owner")]
    pub owner: AccountId,
    /// `LoanSequence`: a number. Required.
    #[serde(rename = "LoanSequence")]
    pub loan_sequence: u32,
    /// Data, hex (`Data`: bytes, hex). Optional.
    #[serde(rename = "Data", default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    /// `ManagementFeeRate`: a number. Optional.
    #[serde(
        rename = "ManagementFeeRate",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub management_fee_rate: Option<u16>,
    /// How many entries the account owns (each needs reserve) (`OwnerCount`: a number). Optional.
    #[serde(
        rename = "OwnerCount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub owner_count: Option<u32>,
    /// `DebtTotal`: a decimal number, as a string. Optional.
    #[serde(rename = "DebtTotal", default, skip_serializing_if = "Option::is_none")]
    pub debt_total: Option<String>,
    /// `DebtMaximum`: a decimal number, as a string. Optional.
    #[serde(
        rename = "DebtMaximum",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub debt_maximum: Option<String>,
    /// `CoverAvailable`: a decimal number, as a string. Optional.
    #[serde(
        rename = "CoverAvailable",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub cover_available: Option<String>,
    /// `CoverRateMinimum`: a number. Optional.
    #[serde(
        rename = "CoverRateMinimum",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub cover_rate_minimum: Option<u32>,
    /// `CoverRateLiquidation`: a number. Optional.
    #[serde(
        rename = "CoverRateLiquidation",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub cover_rate_liquidation: Option<u32>,
    /// A permissioned domain's ID (`DomainID`: 256 bits, hex). Optional.
    #[serde(rename = "DomainID", default, skip_serializing_if = "Option::is_none")]
    pub domain_id: Option<Hash256>,
}

flags_type!(
    /// The flags of a [`MPToken`] entry (`Flags`).
    ///
    /// ```
    /// use xrpl_core::flags::Flags;
    /// use xrpl_core::types::ledger_object::MPTokenFlags;
    ///
    /// let flags = MPTokenFlags::MPT_LOCKED | MPTokenFlags::MPT_AUTHORIZED;
    /// assert!(flags.contains(MPTokenFlags::MPT_AUTHORIZED));
    /// assert_eq!(u32::from(flags), 0x0000_0003);
    /// ```
    MPTokenFlags {
        /// `lsfMPTLocked`: Locked: the tokens cannot move.
        MPT_LOCKED = 0x00000001,
        /// `lsfMPTAuthorized`: The issuer has authorized the holder.
        MPT_AUTHORIZED = 0x00000002,
        /// `lsfMPTAMM`: The holder is an AMM.
        MPTAMM = 0x00000004,
    }
);

/// `MPToken` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::flags::Flags;
/// use xrpl_core::types::ledger_object::{MPToken, MPTokenFlags};
///
/// let entry: MPToken = serde_json::from_value(json!({
///     "LedgerEntryType": "MPToken",
///     "Account": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "MPTokenIssuanceID": "000004C463C52827307480341125DA0577DEFC38405B0E3E",
///     "MPTAmount": "100",
///     "Flags": 2, "OwnerNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.mpt_amount.as_deref(), Some("100"));
/// assert!(entry.flags.contains(MPTokenFlags::MPT_AUTHORIZED));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MPToken {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: MPTokenFlags,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that sends the transaction or owns the entry (`Account`: a classic address). Required.
    #[serde(rename = "Account")]
    pub account: AccountId,
    /// The MPT issuance's ID (`MPTokenIssuanceID`: 192 bits, hex). Required.
    #[serde(rename = "MPTokenIssuanceID")]
    pub mp_token_issuance_id: Hash192,
    /// `MPTAmount`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Optional.
    #[serde(rename = "MPTAmount", default, skip_serializing_if = "Option::is_none")]
    pub mpt_amount: Option<String>,
    /// `LockedAmount`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Optional.
    #[serde(
        rename = "LockedAmount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub locked_amount: Option<String>,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
    /// `ConfidentialBalanceInbox`: bytes, hex. Optional.
    #[serde(
        rename = "ConfidentialBalanceInbox",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub confidential_balance_inbox: Option<String>,
    /// `ConfidentialBalanceSpending`: bytes, hex. Optional.
    #[serde(
        rename = "ConfidentialBalanceSpending",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub confidential_balance_spending: Option<String>,
    /// `ConfidentialBalanceVersion`: a number. Optional.
    #[serde(
        rename = "ConfidentialBalanceVersion",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub confidential_balance_version: Option<u32>,
    /// `ConfidentialAdds` (UInt8 245, AlphaNet's `ConfidentialTransferLattice`;
    /// the `lattice` feature): how many fresh ciphertexts the holder's
    /// balances have taken since their last refresh, at most t = 23. Optional.
    #[cfg(feature = "lattice")]
    #[cfg_attr(docsrs, doc(cfg(feature = "lattice")))]
    #[serde(
        rename = "ConfidentialAdds",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub confidential_adds: Option<u8>,
    /// `IssuerEncryptedBalance`: bytes, hex. Optional.
    #[serde(
        rename = "IssuerEncryptedBalance",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub issuer_encrypted_balance: Option<String>,
    /// `AuditorEncryptedBalance`: bytes, hex. Optional.
    #[serde(
        rename = "AuditorEncryptedBalance",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub auditor_encrypted_balance: Option<String>,
    /// `IssuerKeyMirrorEpoch`: a number. Optional.
    #[serde(
        rename = "IssuerKeyMirrorEpoch",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub issuer_key_mirror_epoch: Option<u32>,
    /// `AuditorKeyMirrorEpoch`: a number. Optional.
    #[serde(
        rename = "AuditorKeyMirrorEpoch",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub auditor_key_mirror_epoch: Option<u32>,
    /// `IssuerMirrorEncryptionKey`: bytes, hex. Optional.
    #[serde(
        rename = "IssuerMirrorEncryptionKey",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub issuer_mirror_encryption_key: Option<String>,
    /// `HolderEncryptionKey`: bytes, hex. Optional.
    #[serde(
        rename = "HolderEncryptionKey",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub holder_encryption_key: Option<String>,
    /// `RecoveryKey`: bytes, hex. Optional.
    #[serde(
        rename = "RecoveryKey",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub recovery_key: Option<String>,
}

flags_type!(
    /// The flags of a [`MPTokenIssuance`] entry (`Flags`).
    ///
    /// ```
    /// use xrpl_core::flags::Flags;
    /// use xrpl_core::types::ledger_object::MPTokenIssuanceFlags;
    ///
    /// let flags = MPTokenIssuanceFlags::MPT_LOCKED | MPTokenIssuanceFlags::MPT_CAN_LOCK;
    /// assert!(flags.contains(MPTokenIssuanceFlags::MPT_CAN_LOCK));
    /// assert_eq!(u32::from(flags), 0x0000_0003);
    /// ```
    MPTokenIssuanceFlags {
        /// `lsfMPTLocked`: Locked: the tokens cannot move.
        MPT_LOCKED = 0x00000001,
        /// `lsfMPTCanLock`: The issuer may lock the tokens, for one holder or all.
        MPT_CAN_LOCK = 0x00000002,
        /// `lsfMPTRequireAuth`: Holders must be authorized by the issuer.
        MPT_REQUIRE_AUTH = 0x00000004,
        /// `lsfMPTCanEscrow`: The tokens may be put in escrow.
        MPT_CAN_ESCROW = 0x00000008,
        /// `lsfMPTCanTrade`: The tokens may be traded on the DEX.
        MPT_CAN_TRADE = 0x00000010,
        /// `lsfMPTCanTransfer`: The tokens may be sent between holders, not only to and from the issuer.
        MPT_CAN_TRANSFER = 0x00000020,
        /// `lsfMPTCanClawback`: The issuer may claw the tokens back.
        MPT_CAN_CLAWBACK = 0x00000040,
        /// `lsfMPTCanHoldConfidentialBalance`: Holders may keep confidential balances of the token.
        MPT_CAN_HOLD_CONFIDENTIAL_BALANCE = 0x00000080,
    }
);

/// `MPTokenIssuance` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::flags::Flags;
/// use xrpl_core::types::ledger_object::{MPTokenIssuance, MPTokenIssuanceFlags};
///
/// let entry: MPTokenIssuance = serde_json::from_value(json!({
///     "LedgerEntryType": "MPTokenIssuance",
///     "Issuer": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Sequence": 5,
///     "OutstandingAmount": "1000",
///     "Flags": 32, "OwnerNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.outstanding_amount, "1000");
/// assert!(entry.flags.contains(MPTokenIssuanceFlags::MPT_CAN_TRANSFER));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct MPTokenIssuance {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: MPTokenIssuanceFlags,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The issuer (`Issuer`: a classic address). Required.
    #[serde(rename = "Issuer")]
    pub issuer: AccountId,
    /// The sequence number (`Sequence`: a number). Required.
    #[serde(rename = "Sequence")]
    pub sequence: u32,
    /// The fee on secondary sales, in 1/100,000 (5000 = 5%); for tokens, see `TransferRate` (`TransferFee`: a number). Optional.
    #[serde(
        rename = "TransferFee",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub transfer_fee: Option<u16>,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// Decimal places: an MPT amount of 12345 at scale 2 is 123.45 (`AssetScale`: a number). Optional.
    #[serde(
        rename = "AssetScale",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub asset_scale: Option<u8>,
    /// The most of the MPT that can ever exist, in its smallest unit (`MaximumAmount`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Optional.
    #[serde(
        rename = "MaximumAmount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub maximum_amount: Option<String>,
    /// `OutstandingAmount`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Required.
    #[serde(rename = "OutstandingAmount")]
    pub outstanding_amount: String,
    /// `LockedAmount`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Optional.
    #[serde(
        rename = "LockedAmount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub locked_amount: Option<String>,
    /// Metadata, hex (XLS-89 JSON) (`MPTokenMetadata`: bytes, hex). Optional.
    #[serde(
        rename = "MPTokenMetadata",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub mp_token_metadata: Option<String>,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
    /// A permissioned domain's ID (`DomainID`: 256 bits, hex). Optional.
    #[serde(rename = "DomainID", default, skip_serializing_if = "Option::is_none")]
    pub domain_id: Option<Hash256>,
    /// `ImmutableFlags`: a number. Optional.
    #[serde(
        rename = "ImmutableFlags",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub immutable_flags: Option<u32>,
    /// `ReferenceHolding`: 256 bits, hex. Optional.
    #[serde(
        rename = "ReferenceHolding",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub reference_holding: Option<Hash256>,
    /// `IssuerEncryptionKey`: bytes, hex. Optional.
    #[serde(
        rename = "IssuerEncryptionKey",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub issuer_encryption_key: Option<String>,
    /// `AuditorEncryptionKey`: bytes, hex. Optional.
    #[serde(
        rename = "AuditorEncryptionKey",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub auditor_encryption_key: Option<String>,
    /// `IssuerKeyEpoch`: a number. Optional.
    #[serde(
        rename = "IssuerKeyEpoch",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub issuer_key_epoch: Option<u32>,
    /// `AuditorKeyEpoch`: a number. Optional.
    #[serde(
        rename = "AuditorKeyEpoch",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub auditor_key_epoch: Option<u32>,
    /// `InitialIssuerEncryptionKey`: bytes, hex. Optional.
    #[serde(
        rename = "InitialIssuerEncryptionKey",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub initial_issuer_encryption_key: Option<String>,
    /// `ConfidentialOutstandingAmount`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Optional.
    #[serde(
        rename = "ConfidentialOutstandingAmount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub confidential_outstanding_amount: Option<String>,
}

flags_type!(
    /// The flags of a [`NFTokenOffer`] entry (`Flags`).
    ///
    /// ```
    /// use xrpl_core::flags::Flags;
    /// use xrpl_core::types::ledger_object::NFTokenOfferFlags;
    ///
    /// let flags = NFTokenOfferFlags::SELL_NFTOKEN;
    /// assert!(flags.contains(NFTokenOfferFlags::SELL_NFTOKEN));
    /// assert!(!NFTokenOfferFlags::empty().contains(flags));
    /// assert_eq!(u32::from(flags), 0x0000_0001);
    /// ```
    NFTokenOfferFlags {
        /// `lsfSellNFToken`: The offer sells the NFT (otherwise it is a buy offer).
        SELL_NFTOKEN = 0x00000001,
    }
);

/// `NFTokenOffer` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::flags::Flags;
/// use xrpl_core::types::Amount;
/// use xrpl_core::types::ledger_object::{NFTokenOffer, NFTokenOfferFlags};
///
/// let entry: NFTokenOffer = serde_json::from_value(json!({
///     "LedgerEntryType": "NFTokenOffer",
///     "Owner": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "NFTokenID": "00081388DC1AB4937C899037B2FDFC3CB20F6F64E73120BB5F8AA66A00000228",
///     "Amount": "1000000",
///     "Flags": 1, "OwnerNode": "0", "NFTokenOfferNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.amount, Amount::Xrp(1_000_000));
/// assert!(entry.flags.contains(NFTokenOfferFlags::SELL_NFTOKEN));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct NFTokenOffer {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: NFTokenOfferFlags,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that owns the entry (`Owner`: a classic address). Required.
    #[serde(rename = "Owner")]
    pub owner: AccountId,
    /// An NFT's ID (`NFTokenID`: 256 bits, hex). Required.
    #[serde(rename = "NFTokenID")]
    pub nf_token_id: Hash256,
    /// How much (`Amount`: XRP in drops, a token, or an MPT). Required.
    #[serde(rename = "Amount")]
    pub amount: Amount,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// `NFTokenOfferNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Required.
    #[serde(rename = "NFTokenOfferNode")]
    pub nf_token_offer_node: String,
    /// The account that receives it (`Destination`: a classic address). Optional.
    #[serde(
        rename = "Destination",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub destination: Option<AccountId>,
    /// When it expires (ledger time: seconds since 2000-01-01) (`Expiration`: a number). Optional.
    #[serde(
        rename = "Expiration",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub expiration: Option<u32>,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
}

/// `NFTokenPage` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::ledger_object::NFTokenPage;
///
/// let entry: NFTokenPage = serde_json::from_value(json!({
///     "LedgerEntryType": "NFTokenPage",
///     "NFTokens": [
///         {
///             "NFToken": {
///                 "NFTokenID": "00081388DC1AB4937C899037B2FDFC3CB20F6F64E73120BB5F8AA66A00000228",
///                 "URI": "68747470733A2F2F6578616D706C652E636F6D2F6974656D2E6A736F6E"
///             }
///         }
///     ],
///     "Flags": 0, "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.nf_tokens.len(), 1);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct NFTokenPage {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// `PreviousPageMin`: 256 bits, hex. Optional.
    #[serde(
        rename = "PreviousPageMin",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_page_min: Option<Hash256>,
    /// `NextPageMin`: 256 bits, hex. Optional.
    #[serde(
        rename = "NextPageMin",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub next_page_min: Option<Hash256>,
    /// `NFTokens`: a list. Required.
    #[serde(rename = "NFTokens")]
    pub nf_tokens: Vec<Value>,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
}

/// `NegativeUNL` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::ledger_object::NegativeUNL;
///
/// let entry: NegativeUNL = serde_json::from_value(json!({
///     "LedgerEntryType": "NegativeUNL",
///     "ValidatorToDisable": "ED01FA53FA5A7E77798F882ECE20B1ABC00BB358A9E55A202D0D0676BD0CE37A63",
///     "Flags": 0
/// }))?;
/// assert_eq!(
///     entry.validator_to_disable.as_deref(),
///     Some("ED01FA53FA5A7E77798F882ECE20B1ABC00BB358A9E55A202D0D0676BD0CE37A63")
/// );
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct NegativeUNL {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// `DisabledValidators`: a list. Optional.
    #[serde(
        rename = "DisabledValidators",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub disabled_validators: Option<Vec<Value>>,
    /// `ValidatorToDisable`: bytes, hex. Optional.
    #[serde(
        rename = "ValidatorToDisable",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub validator_to_disable: Option<String>,
    /// `ValidatorToReEnable`: bytes, hex. Optional.
    #[serde(
        rename = "ValidatorToReEnable",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub validator_to_re_enable: Option<String>,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Optional.
    #[serde(
        rename = "PreviousTxnID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_txn_id: Option<Hash256>,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Optional.
    #[serde(
        rename = "PreviousTxnLgrSeq",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub previous_txn_lgr_seq: Option<u32>,
}

flags_type!(
    /// The flags of a [`Offer`] entry (`Flags`).
    ///
    /// ```
    /// use xrpl_core::flags::Flags;
    /// use xrpl_core::types::ledger_object::OfferFlags;
    ///
    /// let flags = OfferFlags::PASSIVE | OfferFlags::SELL;
    /// assert!(flags.contains(OfferFlags::SELL));
    /// assert_eq!(u32::from(flags), 0x0003_0000);
    /// ```
    OfferFlags {
        /// `lsfPassive`: A passive offer: it does not consume offers that match it exactly.
        PASSIVE = 0x00010000,
        /// `lsfSell`: A sell offer: it exchanges all of TakerGets, even for more than TakerPays.
        SELL = 0x00020000,
        /// `lsfHybrid`: A hybrid offer: it trades in a permissioned domain's book and the open one.
        HYBRID = 0x00040000,
    }
);

/// `Offer` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::flags::Flags;
/// use xrpl_core::types::Amount;
/// use xrpl_core::types::ledger_object::{Offer, OfferFlags};
///
/// let entry: Offer = serde_json::from_value(json!({
///     "LedgerEntryType": "Offer",
///     "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Sequence": 5,
///     "TakerPays": "20000000",
///     "TakerGets": {
///         "currency": "USD",
///         "issuer": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///         "value": "10"
///     },
///     "BookDirectory": "5C8970D155D65DB8FF49B291D7EFFA4A09F9E8A68D9974B25A0E35FA931A0000",
///     "Flags": 65536, "BookNode": "0", "OwnerNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.taker_pays, Amount::Xrp(20_000_000));
/// assert!(entry.flags.contains(OfferFlags::PASSIVE));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Offer {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: OfferFlags,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that sends the transaction or owns the entry (`Account`: a classic address). Required.
    #[serde(rename = "Account")]
    pub account: AccountId,
    /// The sequence number (`Sequence`: a number). Required.
    #[serde(rename = "Sequence")]
    pub sequence: u32,
    /// What the offer wants in return (`TakerPays`: XRP in drops, a token, or an MPT). Required.
    #[serde(rename = "TakerPays")]
    pub taker_pays: Amount,
    /// What the offer gives (`TakerGets`: XRP in drops, a token, or an MPT). Required.
    #[serde(rename = "TakerGets")]
    pub taker_gets: Amount,
    /// The order book directory page holding the offer (`BookDirectory`: 256 bits, hex). Required.
    #[serde(rename = "BookDirectory")]
    pub book_directory: Hash256,
    /// Which page of the book directory lists the offer (`BookNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "BookNode")]
    pub book_node: String,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
    /// When it expires (ledger time: seconds since 2000-01-01) (`Expiration`: a number). Optional.
    #[serde(
        rename = "Expiration",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub expiration: Option<u32>,
    /// A permissioned domain's ID (`DomainID`: 256 bits, hex). Optional.
    #[serde(rename = "DomainID", default, skip_serializing_if = "Option::is_none")]
    pub domain_id: Option<Hash256>,
    /// `AdditionalBooks`: a list. Optional.
    #[serde(
        rename = "AdditionalBooks",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub additional_books: Option<Vec<Value>>,
}

/// `Oracle` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::ledger_object::Oracle;
///
/// let entry: Oracle = serde_json::from_value(json!({
///     "LedgerEntryType": "Oracle",
///     "Owner": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Provider": "70726F7669646572",
///     "PriceDataSeries": [
///         {
///             "PriceData": {
///                 "BaseAsset": "XRP",
///                 "QuoteAsset": "USD",
///                 "AssetPrice": "61A8",
///                 "Scale": 4
///             }
///         }
///     ],
///     "AssetClass": "63757272656E6379",
///     "LastUpdateTime": 1789671597,
///     "Flags": 0, "OwnerNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.last_update_time, 1_789_671_597);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Oracle {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that owns the entry (`Owner`: a classic address). Required.
    #[serde(rename = "Owner")]
    pub owner: AccountId,
    /// The oracle's number among its owner's oracles (`OracleDocumentID`: a number). Optional.
    #[serde(
        rename = "OracleDocumentID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub oracle_document_id: Option<u32>,
    /// The data provider, hex (`Provider`: bytes, hex). Required.
    #[serde(rename = "Provider")]
    pub provider: String,
    /// The prices (`PriceDataSeries`: a list). Required.
    #[serde(rename = "PriceDataSeries")]
    pub price_data_series: Vec<Value>,
    /// The kind of asset priced, hex (e.g. "currency") (`AssetClass`: bytes, hex). Required.
    #[serde(rename = "AssetClass")]
    pub asset_class: String,
    /// When the prices were last updated (Unix time) (`LastUpdateTime`: a number). Required.
    #[serde(rename = "LastUpdateTime")]
    pub last_update_time: u32,
    /// A URI, hex (`URI`: bytes, hex). Optional.
    #[serde(rename = "URI", default, skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
}

/// `PayChannel` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::ledger_object::PayChannel;
///
/// let entry: PayChannel = serde_json::from_value(json!({
///     "LedgerEntryType": "PayChannel",
///     "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Destination": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "Amount": "10000000",
///     "Balance": "1000000",
///     "PublicKey": "ED01FA53FA5A7E77798F882ECE20B1ABC00BB358A9E55A202D0D0676BD0CE37A63",
///     "SettleDelay": 86400,
///     "Flags": 0, "OwnerNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.settle_delay, 86400);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PayChannel {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that sends the transaction or owns the entry (`Account`: a classic address). Required.
    #[serde(rename = "Account")]
    pub account: AccountId,
    /// The account that receives it (`Destination`: a classic address). Required.
    #[serde(rename = "Destination")]
    pub destination: AccountId,
    /// The sequence number (`Sequence`: a number). Optional.
    #[serde(rename = "Sequence", default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<u32>,
    /// How much (`Amount`: XRP in drops, a token, or an MPT). Required.
    #[serde(rename = "Amount")]
    pub amount: Amount,
    /// The balance (`Balance`: XRP in drops, a token, or an MPT). Required.
    #[serde(rename = "Balance")]
    pub balance: Amount,
    /// A public key, hex (`PublicKey`: bytes, hex). Required.
    #[serde(rename = "PublicKey")]
    pub public_key: String,
    /// Seconds the source must wait before closing a channel with unclaimed XRP (`SettleDelay`: a number). Required.
    #[serde(rename = "SettleDelay")]
    pub settle_delay: u32,
    /// When it expires (ledger time: seconds since 2000-01-01) (`Expiration`: a number). Optional.
    #[serde(
        rename = "Expiration",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub expiration: Option<u32>,
    /// The time after which it can be cancelled (ledger time) (`CancelAfter`: a number). Optional.
    #[serde(
        rename = "CancelAfter",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub cancel_after: Option<u32>,
    /// A tag the sender uses to tell its own payments apart (`SourceTag`: a number). Optional.
    #[serde(rename = "SourceTag", default, skip_serializing_if = "Option::is_none")]
    pub source_tag: Option<u32>,
    /// A tag the destination uses to tell its senders apart (`DestinationTag`: a number). Optional.
    #[serde(
        rename = "DestinationTag",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub destination_tag: Option<u32>,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
    /// `DestinationNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Optional.
    #[serde(
        rename = "DestinationNode",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub destination_node: Option<String>,
}

/// `PermissionedDomain` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::ledger_object::PermissionedDomain;
///
/// let entry: PermissionedDomain = serde_json::from_value(json!({
///     "LedgerEntryType": "PermissionedDomain",
///     "Owner": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Sequence": 5,
///     "AcceptedCredentials": [
///         {
///             "Credential": {
///                 "Issuer": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///                 "CredentialType": "4B5943"
///             }
///         }
///     ],
///     "Flags": 0, "OwnerNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.accepted_credentials.len(), 1);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct PermissionedDomain {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that owns the entry (`Owner`: a classic address). Required.
    #[serde(rename = "Owner")]
    pub owner: AccountId,
    /// The sequence number (`Sequence`: a number). Required.
    #[serde(rename = "Sequence")]
    pub sequence: u32,
    /// The credentials the domain accepts (`AcceptedCredentials`: a list). Required.
    #[serde(rename = "AcceptedCredentials")]
    pub accepted_credentials: Vec<Value>,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
}

flags_type!(
    /// The flags of a [`RippleState`] entry (`Flags`).
    ///
    /// ```
    /// use xrpl_core::flags::Flags;
    /// use xrpl_core::types::ledger_object::RippleStateFlags;
    ///
    /// let flags = RippleStateFlags::LOW_RESERVE | RippleStateFlags::HIGH_RESERVE;
    /// assert!(flags.contains(RippleStateFlags::HIGH_RESERVE));
    /// assert_eq!(u32::from(flags), 0x0003_0000);
    /// ```
    RippleStateFlags {
        /// `lsfLowReserve`: The trust line counts toward the low account's owner reserve.
        LOW_RESERVE = 0x00010000,
        /// `lsfHighReserve`: The trust line counts toward the high account's owner reserve.
        HIGH_RESERVE = 0x00020000,
        /// `lsfLowAuth`: The low account has authorized the high account to hold its tokens.
        LOW_AUTH = 0x00040000,
        /// `lsfHighAuth`: The high account has authorized the low account to hold its tokens.
        HIGH_AUTH = 0x00080000,
        /// `lsfLowNoRipple`: The low account has disabled rippling through this line.
        LOW_NO_RIPPLE = 0x00100000,
        /// `lsfHighNoRipple`: The high account has disabled rippling through this line.
        HIGH_NO_RIPPLE = 0x00200000,
        /// `lsfLowFreeze`: The low account has frozen the line.
        LOW_FREEZE = 0x00400000,
        /// `lsfHighFreeze`: The high account has frozen the line.
        HIGH_FREEZE = 0x00800000,
        /// `lsfAMMNode`: The trust line belongs to an AMM.
        AMM_NODE = 0x01000000,
        /// `lsfLowDeepFreeze`: The low account has deep-frozen the line.
        LOW_DEEP_FREEZE = 0x02000000,
        /// `lsfHighDeepFreeze`: The high account has deep-frozen the line.
        HIGH_DEEP_FREEZE = 0x04000000,
    }
);

/// `RippleState` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::flags::Flags;
/// use xrpl_core::types::ledger_object::{RippleState, RippleStateFlags};
///
/// let entry: RippleState = serde_json::from_value(json!({
///     "LedgerEntryType": "RippleState",
///     "Balance": {"currency": "USD", "issuer": "rrrrrrrrrrrrrrrrrrrrBZbvji", "value": "10"},
///     "LowLimit": {
///         "currency": "USD",
///         "issuer": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///         "value": "100"
///     },
///     "HighLimit": {
///         "currency": "USD",
///         "issuer": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///         "value": "0"
///     },
///     "Flags": 65536, "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.low_limit.to_string(), "100 USD.rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh");
/// assert!(entry.flags.contains(RippleStateFlags::LOW_RESERVE));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct RippleState {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: RippleStateFlags,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The balance (`Balance`: XRP in drops, a token, or an MPT). Required.
    #[serde(rename = "Balance")]
    pub balance: Amount,
    /// The low account's limit (the lower account ID) (`LowLimit`: XRP in drops, a token, or an MPT). Required.
    #[serde(rename = "LowLimit")]
    pub low_limit: Amount,
    /// The high account's limit (the higher account ID) (`HighLimit`: XRP in drops, a token, or an MPT). Required.
    #[serde(rename = "HighLimit")]
    pub high_limit: Amount,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
    /// Which page of the low account's directory lists this line (`LowNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Optional.
    #[serde(rename = "LowNode", default, skip_serializing_if = "Option::is_none")]
    pub low_node: Option<String>,
    /// `LowQualityIn`: a number. Optional.
    #[serde(
        rename = "LowQualityIn",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub low_quality_in: Option<u32>,
    /// `LowQualityOut`: a number. Optional.
    #[serde(
        rename = "LowQualityOut",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub low_quality_out: Option<u32>,
    /// Which page of the high account's directory lists this line (`HighNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Optional.
    #[serde(rename = "HighNode", default, skip_serializing_if = "Option::is_none")]
    pub high_node: Option<String>,
    /// `HighQualityIn`: a number. Optional.
    #[serde(
        rename = "HighQualityIn",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub high_quality_in: Option<u32>,
    /// `HighQualityOut`: a number. Optional.
    #[serde(
        rename = "HighQualityOut",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub high_quality_out: Option<u32>,
    /// `HighSponsor`: a classic address. Optional.
    #[serde(
        rename = "HighSponsor",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub high_sponsor: Option<AccountId>,
    /// `LowSponsor`: a classic address. Optional.
    #[serde(
        rename = "LowSponsor",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub low_sponsor: Option<AccountId>,
}

flags_type!(
    /// The flags of a [`SignerList`] entry (`Flags`).
    ///
    /// ```
    /// use xrpl_core::flags::Flags;
    /// use xrpl_core::types::ledger_object::SignerListFlags;
    ///
    /// let flags = SignerListFlags::ONE_OWNER_COUNT;
    /// assert!(flags.contains(SignerListFlags::ONE_OWNER_COUNT));
    /// assert!(!SignerListFlags::empty().contains(flags));
    /// assert_eq!(u32::from(flags), 0x0001_0000);
    /// ```
    SignerListFlags {
        /// `lsfOneOwnerCount`: The signer list counts as one entry toward the owner reserve.
        ONE_OWNER_COUNT = 0x00010000,
    }
);

/// `SignerList` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::flags::Flags;
/// use xrpl_core::types::ledger_object::{SignerList, SignerListFlags};
///
/// let entry: SignerList = serde_json::from_value(json!({
///     "LedgerEntryType": "SignerList",
///     "SignerQuorum": 2,
///     "SignerEntries": [
///         {"SignerEntry": {"Account": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe", "SignerWeight": 1}},
///         {"SignerEntry": {"Account": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1", "SignerWeight": 1}}
///     ],
///     "SignerListID": 0,
///     "Flags": 65536, "OwnerNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.signer_quorum, 2);
/// assert!(entry.flags.contains(SignerListFlags::ONE_OWNER_COUNT));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct SignerList {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: SignerListFlags,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that owns the entry (`Owner`: a classic address). Optional.
    #[serde(rename = "Owner", default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<AccountId>,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// The total signer weight a multi-signature needs; 0 deletes the list (`SignerQuorum`: a number). Required.
    #[serde(rename = "SignerQuorum")]
    pub signer_quorum: u32,
    /// The signers and their weights (`SignerEntries`: a list). Required.
    #[serde(rename = "SignerEntries")]
    pub signer_entries: Vec<Value>,
    /// `SignerListID`: a number. Required.
    #[serde(rename = "SignerListID")]
    pub signer_list_id: u32,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
}

flags_type!(
    /// The flags of a [`Sponsorship`] entry (`Flags`).
    ///
    /// ```
    /// use xrpl_core::flags::Flags;
    /// use xrpl_core::types::ledger_object::SponsorshipFlags;
    ///
    /// let flags = SponsorshipFlags::SPONSORSHIP_REQUIRE_SIGN_FOR_FEE
    ///     | SponsorshipFlags::SPONSORSHIP_REQUIRE_SIGN_FOR_RESERVE;
    /// assert!(flags.contains(SponsorshipFlags::SPONSORSHIP_REQUIRE_SIGN_FOR_RESERVE));
    /// assert_eq!(u32::from(flags), 0x0003_0000);
    /// ```
    SponsorshipFlags {
        /// `lsfSponsorshipRequireSignForFee`: The sponsor must sign each transaction whose fee it pays.
        SPONSORSHIP_REQUIRE_SIGN_FOR_FEE = 0x00010000,
        /// `lsfSponsorshipRequireSignForReserve`: The sponsor must sign each transaction whose reserve it covers.
        SPONSORSHIP_REQUIRE_SIGN_FOR_RESERVE = 0x00020000,
    }
);

/// `Sponsorship` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::flags::Flags;
/// use xrpl_core::types::ledger_object::{Sponsorship, SponsorshipFlags};
///
/// let entry: Sponsorship = serde_json::from_value(json!({
///     "LedgerEntryType": "Sponsorship",
///     "Owner": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Sponsee": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "Flags": 65536, "PreviousTxnLgrSeq": 92436010, "OwnerNode": "0", "SponseeNode": "0",
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.sponsee.to_string(), "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe");
/// assert!(entry.flags.contains(SponsorshipFlags::SPONSORSHIP_REQUIRE_SIGN_FOR_FEE));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Sponsorship {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: SponsorshipFlags,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
    /// The account that owns the entry (`Owner`: a classic address). Required.
    #[serde(rename = "Owner")]
    pub owner: AccountId,
    /// `Sponsee`: a classic address. Required.
    #[serde(rename = "Sponsee")]
    pub sponsee: AccountId,
    /// `FeeAmount`: XRP in drops, a token, or an MPT. Optional.
    #[serde(rename = "FeeAmount", default, skip_serializing_if = "Option::is_none")]
    pub fee_amount: Option<Amount>,
    /// `MaxFee`: XRP in drops, a token, or an MPT. Optional.
    #[serde(rename = "MaxFee", default, skip_serializing_if = "Option::is_none")]
    pub max_fee: Option<Amount>,
    /// `RemainingOwnerCount`: a number. Optional.
    #[serde(
        rename = "RemainingOwnerCount",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub remaining_owner_count: Option<u32>,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// `SponseeNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Required.
    #[serde(rename = "SponseeNode")]
    pub sponsee_node: String,
}

/// `Ticket` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::ledger_object::Ticket;
///
/// let entry: Ticket = serde_json::from_value(json!({
///     "LedgerEntryType": "Ticket",
///     "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "TicketSequence": 7,
///     "Flags": 0, "OwnerNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.ticket_sequence, 7);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Ticket {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that sends the transaction or owns the entry (`Account`: a classic address). Required.
    #[serde(rename = "Account")]
    pub account: AccountId,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// `TicketSequence`: a number. Required.
    #[serde(rename = "TicketSequence")]
    pub ticket_sequence: u32,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
}

/// `TransactionProposal` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::ledger_object::TransactionProposal;
///
/// let entry: TransactionProposal = serde_json::from_value(json!({
///     "LedgerEntryType": "TransactionProposal",
///     "Owner": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "ProposedTransaction": {
///         "TransactionType": "Payment",
///         "Account": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///         "Destination": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1",
///         "Amount": "1000000",
///         "Fee": "12",
///         "Sequence": 0,
///         "TicketSequence": 7,
///         "SigningPubKey": ""
///     },
///     "Expiration": 843322252,
///     "Flags": 0, "PreviousTxnLgrSeq": 92436010, "OwnerNode": "0",
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.proposed_transaction["TicketSequence"], 7);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct TransactionProposal {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
    /// The account that owns the entry (`Owner`: a classic address). Required.
    #[serde(rename = "Owner")]
    pub owner: AccountId,
    /// `ProposedTransaction`: an object. Required.
    #[serde(rename = "ProposedTransaction")]
    pub proposed_transaction: Value,
    /// When it expires (ledger time: seconds since 2000-01-01) (`Expiration`: a number). Required.
    #[serde(rename = "Expiration")]
    pub expiration: u32,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
}

flags_type!(
    /// The flags of a [`Vault`] entry (`Flags`).
    ///
    /// ```
    /// use xrpl_core::flags::Flags;
    /// use xrpl_core::types::ledger_object::VaultFlags;
    ///
    /// let flags = VaultFlags::VAULT_PRIVATE;
    /// assert!(flags.contains(VaultFlags::VAULT_PRIVATE));
    /// assert!(!VaultFlags::empty().contains(flags));
    /// assert_eq!(u32::from(flags), 0x0001_0000);
    /// ```
    VaultFlags {
        /// `lsfVaultPrivate`: A private vault: only authorized accounts may deposit.
        VAULT_PRIVATE = 0x00010000,
    }
);

/// `Vault` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::flags::Flags;
/// use xrpl_core::types::ledger_object::{Vault, VaultFlags};
///
/// let entry: Vault = serde_json::from_value(json!({
///     "LedgerEntryType": "Vault",
///     "Sequence": 5,
///     "Owner": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "Account": "rU6K7V3Po4snVhBBaU29sesqs2qTQJWDw1",
///     "Asset": {"currency": "XRP"},
///     "ShareMPTID": "000000018049717CC948789F32F267ADC2582484E3DFA698",
///     "WithdrawalPolicy": 1,
///     "Flags": 65536, "PreviousTxnLgrSeq": 92436010, "OwnerNode": "0",
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.asset["currency"], "XRP");
/// assert!(entry.flags.contains(VaultFlags::VAULT_PRIVATE));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Vault {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: VaultFlags,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
    /// The sequence number (`Sequence`: a number). Required.
    #[serde(rename = "Sequence")]
    pub sequence: u32,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// The account that owns the entry (`Owner`: a classic address). Required.
    #[serde(rename = "Owner")]
    pub owner: AccountId,
    /// The account that sends the transaction or owns the entry (`Account`: a classic address). Required.
    #[serde(rename = "Account")]
    pub account: AccountId,
    /// Data, hex (`Data`: bytes, hex). Optional.
    #[serde(rename = "Data", default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
    /// The pool's first asset (`Asset`: an asset: XRP, a token or an MPT). Required.
    #[serde(rename = "Asset")]
    pub asset: Value,
    /// `AssetsTotal`: a decimal number, as a string. Optional.
    #[serde(
        rename = "AssetsTotal",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub assets_total: Option<String>,
    /// `AssetsAvailable`: a decimal number, as a string. Optional.
    #[serde(
        rename = "AssetsAvailable",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub assets_available: Option<String>,
    /// `AssetsMaximum`: a decimal number, as a string. Optional.
    #[serde(
        rename = "AssetsMaximum",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub assets_maximum: Option<String>,
    /// `LossUnrealized`: a decimal number, as a string. Optional.
    #[serde(
        rename = "LossUnrealized",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub loss_unrealized: Option<String>,
    /// `YieldUnrealized`: a decimal number, as a string. Optional.
    #[serde(
        rename = "YieldUnrealized",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub yield_unrealized: Option<String>,
    /// `AssetsDeployed`: a decimal number, as a string. Optional.
    #[serde(
        rename = "AssetsDeployed",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub assets_deployed: Option<String>,
    /// `ShareMPTID`: 192 bits, hex. Required.
    #[serde(rename = "ShareMPTID")]
    pub share_mpt_id: Hash192,
    /// `WithdrawalPolicy`: a number. Required.
    #[serde(rename = "WithdrawalPolicy")]
    pub withdrawal_policy: u8,
    /// `Scale`: a number. Optional.
    #[serde(rename = "Scale", default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u8>,
    /// `LEVersion`: a number. Optional.
    #[serde(rename = "LEVersion", default, skip_serializing_if = "Option::is_none")]
    pub le_version: Option<u8>,
    /// `VaultKind`: a number. Optional.
    #[serde(rename = "VaultKind", default, skip_serializing_if = "Option::is_none")]
    pub vault_kind: Option<u8>,
    /// `SubscriptionDate`: a number. Optional.
    #[serde(
        rename = "SubscriptionDate",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub subscription_date: Option<u32>,
    /// `RedemptionDate`: a number. Optional.
    #[serde(
        rename = "RedemptionDate",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub redemption_date: Option<u32>,
}

/// `XChainOwnedClaimID` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::ledger_object::XChainOwnedClaimID;
///
/// let entry: XChainOwnedClaimID = serde_json::from_value(json!({
///     "LedgerEntryType": "XChainOwnedClaimID",
///     "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///     "XChainBridge": {
///         "LockingChainDoor": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///         "LockingChainIssue": {"currency": "XRP"},
///         "IssuingChainDoor": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///         "IssuingChainIssue": {"currency": "XRP"}
///     },
///     "XChainClaimID": "1",
///     "OtherChainSource": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "XChainClaimAttestations": [],
///     "SignatureReward": "1000000",
///     "Flags": 0, "OwnerNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.x_chain_claim_id, "1");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct XChainOwnedClaimID {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that sends the transaction or owns the entry (`Account`: a classic address). Required.
    #[serde(rename = "Account")]
    pub account: AccountId,
    /// `XChainBridge`: a cross-chain bridge. Required.
    #[serde(rename = "XChainBridge")]
    pub x_chain_bridge: Value,
    /// `XChainClaimID`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Required.
    #[serde(rename = "XChainClaimID")]
    pub x_chain_claim_id: String,
    /// `OtherChainSource`: a classic address. Required.
    #[serde(rename = "OtherChainSource")]
    pub other_chain_source: AccountId,
    /// `XChainClaimAttestations`: a list. Required.
    #[serde(rename = "XChainClaimAttestations")]
    pub x_chain_claim_attestations: Vec<Value>,
    /// `SignatureReward`: XRP in drops, a token, or an MPT. Required.
    #[serde(rename = "SignatureReward")]
    pub signature_reward: Amount,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
}

/// `XChainOwnedCreateAccountClaimID` ledger entry.
///
/// ```
/// use serde_json::json;
/// use xrpl_core::types::ledger_object::XChainOwnedCreateAccountClaimID;
///
/// let entry: XChainOwnedCreateAccountClaimID = serde_json::from_value(json!({
///     "LedgerEntryType": "XChainOwnedCreateAccountClaimID",
///     "Account": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///     "XChainBridge": {
///         "LockingChainDoor": "rPT1Sjq2YGrBMTttX4GZHjKu9dyfzbpAYe",
///         "LockingChainIssue": {"currency": "XRP"},
///         "IssuingChainDoor": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
///         "IssuingChainIssue": {"currency": "XRP"}
///     },
///     "XChainAccountCreateCount": "1",
///     "XChainCreateAccountAttestations": [],
///     "Flags": 0, "OwnerNode": "0", "PreviousTxnLgrSeq": 92436010,
///     "PreviousTxnID": "ED3269BC0709DF99EBEE6B0320532389F655498356575A094ABB995A70431D99"
/// }))?;
/// assert_eq!(entry.x_chain_account_create_count, "1");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct XChainOwnedCreateAccountClaimID {
    /// The object's ID (rippled's `index`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<Hash256>,
    /// Flag bits (`Flags`: a number). Required.
    #[serde(rename = "Flags")]
    pub flags: u32,
    /// `Sponsor`: a classic address. Optional.
    #[serde(rename = "Sponsor", default, skip_serializing_if = "Option::is_none")]
    pub sponsor: Option<AccountId>,
    /// The account that sends the transaction or owns the entry (`Account`: a classic address). Required.
    #[serde(rename = "Account")]
    pub account: AccountId,
    /// `XChainBridge`: a cross-chain bridge. Required.
    #[serde(rename = "XChainBridge")]
    pub x_chain_bridge: Value,
    /// `XChainAccountCreateCount`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts). Required.
    #[serde(rename = "XChainAccountCreateCount")]
    pub x_chain_account_create_count: String,
    /// `XChainCreateAccountAttestations`: a list. Required.
    #[serde(rename = "XChainCreateAccountAttestations")]
    pub x_chain_create_account_attestations: Vec<Value>,
    /// Which page of the owner's directory lists this entry (`OwnerNode`: a 64-bit number as rippled writes it (hex; base 10 for MPT amounts)). Required.
    #[serde(rename = "OwnerNode")]
    pub owner_node: String,
    /// The last transaction that changed this entry (`PreviousTxnID`: 256 bits, hex). Required.
    #[serde(rename = "PreviousTxnID")]
    pub previous_txn_id: Hash256,
    /// The ledger of the last transaction that changed this entry (`PreviousTxnLgrSeq`: a number). Required.
    #[serde(rename = "PreviousTxnLgrSeq")]
    pub previous_txn_lgr_seq: u32,
}

/// Every ledger entry type rippled 3.5.0 defines, by `LedgerEntryType`.
///
/// ```
/// use xrpl_core::types::ledger_object::NAMES;
///
/// assert_eq!(NAMES.len(), 32);
/// assert!(NAMES.contains(&"AccountRoot"));
/// ```
pub const NAMES: &[&str] = &[
    "AMM",
    "AccountRoot",
    "Amendments",
    "Bridge",
    "Check",
    "Credential",
    "DID",
    "Delegate",
    "DepositPreauth",
    "DirectoryNode",
    "Escrow",
    "FeeSettings",
    "LedgerHashes",
    "Loan",
    "LoanBroker",
    "MPToken",
    "MPTokenIssuance",
    "NFTokenOffer",
    "NFTokenPage",
    "NegativeUNL",
    "Offer",
    "Oracle",
    "PayChannel",
    "PermissionedDomain",
    "RippleState",
    "SignerList",
    "Sponsorship",
    "Ticket",
    "TransactionProposal",
    "Vault",
    "XChainOwnedClaimID",
    "XChainOwnedCreateAccountClaimID",
];

macro_rules! each_entry_type {
    ($m:ident) => {
        $m!(
            AMM,
            AccountRoot,
            Amendments,
            Bridge,
            Check,
            Credential,
            DID,
            Delegate,
            DepositPreauth,
            DirectoryNode,
            Escrow,
            FeeSettings,
            LedgerHashes,
            Loan,
            LoanBroker,
            MPToken,
            MPTokenIssuance,
            NFTokenOffer,
            NFTokenPage,
            NegativeUNL,
            Offer,
            Oracle,
            PayChannel,
            PermissionedDomain,
            RippleState,
            SignerList,
            Sponsorship,
            Ticket,
            TransactionProposal,
            Vault,
            XChainOwnedClaimID,
            XChainOwnedCreateAccountClaimID
        );
    };
}
pub(super) use each_entry_type;
