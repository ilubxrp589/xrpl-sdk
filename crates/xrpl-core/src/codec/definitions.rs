//! The codec's definitions: which number each transaction type, ledger entry
//! type, field and result has on the wire. They come from a server's
//! `server_definitions` answer, and they differ between networks.
//!
//! # Numbering profiles
//!
//! The same name can have different numbers on different networks, and the
//! same number different names. XRPLF's post-quantum work uses two
//! numberings (`rippled-uov-spec.md` section H, at the commits named below):
//!
//! | Item | Develop (the default) | AlphaNet | `xrplf/uov` |
//! |---|---|---|---|
//! | key-publishing transaction | `PQKeySet` 96 | `PQKeySet` **242** | `PublicKeySet` 96 |
//! | published-key entry | `PQPublicKey` 0x0092 | `PQPublicKey` **0x0214** | `PublishedKey` 0x0092 |
//! | key fields (UInt8, Hash160, Blob ×3) | 23, 5, 51-53 | **247, 254, 245-247** | 23, 5, 51-53 (renamed) |
//! | unresolved reference | `terNO_PQ_KEY` −80 | `terNO_PQ_KEY` **−1** | `terNO_PUBLISHED_KEY` −80 |
//! | `SetManifest` / `Manifest` entry | 97 / 0x004D | **253 / 0x021A** | 97 / 0x004D |
//! | `ManifestID` / `Manifest` field | 43 / 40 | **239 / 240** | 43 / 40, plus `MasterKeyForm` 54, `SigningKeyForm` 55 |
//! | manifest results (tel, tef ×3) | −382, −171…−169 | **−301, −103…−105** | as develop |
//! | UInt64 fields in base 10 ([`Definitions::uint64_base_ten`]) | rippled 3.5.0's five | the five and **`VoteLockedAmount`** (253) | as develop |
//!
//! A [`Definitions`] holds one numbering. Three are bundled:
//!
//! - [`Definitions::develop`], the default and what the SDK always spoke:
//!   `rippled` 3.5.0's `server_definitions` with the post-quantum items of
//!   XRPLF's `xrplf/quantum` at `683bd971f0` (ML-DSA-44 `PQKeySet`, on-chain
//!   manifests). Mainnet, Testnet and Devnet use these numbers for every item
//!   they have.
//! - [`Definitions::alphanet`]: AlphaNet's own `server_definitions` answer,
//!   read from `https://alphanet.rpc.xrplf.org` on 2026-12-22 at 02:46Z and
//!   stored as it came (hash `2E6A6538…4065`). AlphaNet runs XRPLF's `xrpld`
//!   `c755b98` (`3.5.0-alphanet.3+c755b98`, since about 2026-12-18), with
//!   the `ConfidentialTransferLattice` amendment; `NetworkID` 24100. Against
//!   the answer of `5f17c29` it only adds: the fields `PreviousKeyExpiration`
//!   (UInt32 186) and `PreviousPublicKey` (Blob 244), the transactions
//!   `QuantumRecover` (198), `PaymentChannelRotate` (199) and
//!   `ConfidentialMPTMigrate` (254), and the result `tefKEY_RETIRED` (-106)
//!   ([`ALPHANET_KNOWN_DEFINITIONS`] keeps the hashes of both builds). (Until
//!   2026-12-14 these were its 2026-12-08 answer, `3E5A4A09…8E2B`, of
//!   `3d9b1ab`: the same numbers, without `ConfidentialAdds` and with the
//!   EC optionality of the confidential transactions.)
//! - [`Definitions::uov_develop`]: XRPLF's develop-track UOV branch,
//!   `xrplf/uov` @`666fc1d9d2`: the develop numbers with that branch's names
//!   (`PublicKeySet`, `PublishedKey`, `KeyForm`, …). It is derived here from
//!   the develop definitions and that branch's macros, not read from a server.
//!
//! [`Definitions::from_server_definitions`] reads any server's answer, as
//! xrpl.js's `XrplDefinitions` does, and checks it against the hash it
//! carries.
//!
//! # Which definitions a function uses
//!
//! [`Definitions`]' own methods ([`encode`](Definitions::encode),
//! [`decode`](Definitions::decode), [`encode_for_signing`](Definitions::encode_for_signing),
//! [`encode_for_multisigning`](Definitions::encode_for_multisigning)) use
//! those definitions. Every other function of the SDK that encodes or decodes
//! (signing, verifying, hashing, the `pq_key_set` and `manifest` helpers) uses
//! the **active** definitions: the develop ones, unless the call is made
//! inside [`Definitions::scope`]. The free functions of this module
//! ([`lookup_field_def`], [`transaction_type_code`], …) always answer from the
//! develop definitions, as they always did.
//!
//! # Wrong numbers fail
//!
//! A transaction whose `NetworkID` belongs to a network with another
//! numbering is refused, never encoded with the wrong numbers
//! ([`CoreError::WrongDefinitions`](crate::CoreError::WrongDefinitions)): an
//! AlphaNet transaction (`NetworkID` 24100) under the develop definitions, or
//! a transaction without AlphaNet's `NetworkID` under AlphaNet's. Decoding
//! refuses the first case too. A name a set of definitions does not hold is
//! [`CoreError::UnknownField`](crate::CoreError::UnknownField), as before, and
//! so is a field code.
//!
//! ```
//! use serde_json::json;
//! use xrpl_core::codec::definitions::Definitions;
//! use xrpl_core::codec::encode_transaction_json;
//!
//! let tx = json!({"TransactionType": "PQKeySet", "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh",
//!     "PQKeyID": "AB".repeat(20), "Fee": "10", "Sequence": 1, "NetworkID": 24100});
//! // AlphaNet's numbers: PQKeySet is 242 (12 00 F2) and PQKeyID is Hash160 254 (00 11 FE).
//! let blob = Definitions::alphanet().encode(&tx)?;
//! assert_eq!(blob[..3], [0x12, 0x00, 0xF2]);
//! assert!(blob.windows(3).any(|w| w == [0x00, 0x11, 0xFE]));
//! // The develop numbers would write 96: an AlphaNet transaction is refused instead.
//! assert!(encode_transaction_json(&tx).is_err());
//! // Inside a scope, every function of the SDK uses AlphaNet's numbers.
//! let same = Definitions::alphanet().scope(|| encode_transaction_json(&tx))?;
//! assert_eq!(same, blob);
//! # Ok::<(), xrpl_core::CoreError>(())
//! ```

use crate::CoreError;
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock};

/// Parsed field definition from definitions.json.
///
/// ```
/// use xrpl_core::codec::lookup_field_def;
///
/// let def = lookup_field_def("TxnSignature").expect("rippled defines TxnSignature");
/// assert_eq!((def.name.as_str(), def.type_code, def.field_code), ("TxnSignature", 7, 4));
/// assert!(def.is_vl_encoded && def.is_serialized);
/// // A signature does not sign itself.
/// assert!(!def.is_signing);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldDef {
    /// The name.
    pub name: String,
    /// The type's code.
    pub type_code: u16,
    /// The field's code within its type.
    pub field_code: u16,
    /// Whether the value has a length prefix.
    pub is_vl_encoded: bool,
    /// Whether the field is serialized.
    pub is_serialized: bool,
    /// Whether signatures cover the field.
    pub is_signing: bool,
}

/// UInt64 fields rippled's JSON writes in base 10 (`kSmdBaseTen` in
/// sfields.macro); every other UInt64 is hex. `server_definitions` does not
/// say which, so the lists are kept by hand, and each [`Definitions`] holds
/// one ([`Definitions::uint64_base_ten`]): this one for the develop and
/// `xrplf/uov` definitions, and for a server's that are not AlphaNet's.
///
/// At rippled 3.5.0 it is exactly these five (`sfields.macro:157-165`):
/// `grep kSmdBaseTen include/xrpl/protocol/detail/sfields.macro` when the
/// definitions move to a new release. `xrplf/alphanet-uov-falcon`
/// @`8b755aec22` flags the same five and no other (`sfields.macro:155-163`).
const UINT64_BASE_TEN: &[&str] = &[
    "MaximumAmount",
    "OutstandingAmount",
    "MPTAmount",
    "LockedAmount",
    "ConfidentialOutstandingAmount",
];

/// AlphaNet's UInt64 fields in base 10: the five of rippled 3.5.0 and
/// `VoteLockedAmount` (UInt64 253, ConfidentialVoting).
///
/// AlphaNet runs the `alphanet` compose `f55c277147`, whose tree is that of
/// `3d9b1abff8` (`3.5.0-alphanet.3+3d9b1ab`). Its `sfields.macro` flags the
/// five `kSmdBaseTen` (`:156-164`) and `VoteLockedAmount` (`:501`); its other
/// UInt64s of its own are hex: `BallotWeight` 254 (`:500`),
/// `ActiveLiquidity` 252 (`:543`), `PositionLiquidity` 251 (`:544`),
/// `LiquidityGross` 250 (`:545`), `LiquidityNet` 249 (`:546`), `Shares` 248
/// (`:549`) and `Strike` 247 (`:729`). Its `xrpld` writes a UInt64 in base 10
/// by that flag (`STInteger.cpp:212`) and reads one so (`STParsedJSON.cpp:483`).
/// Re-checked at `5f17c29` (the build of the `42FEACC3…` answer,
/// 2026-12-14): the same six (`sfields.macro:157-165`, `:502`); the lattice
/// amendment adds no UInt64. `c755b98` (the bundled `2E6A6538…` answer,
/// 2026-12-21) adds no UInt64 either.
const ALPHANET_UINT64_BASE_TEN: &[&str] = &[
    "MaximumAmount",
    "OutstandingAmount",
    "MPTAmount",
    "LockedAmount",
    "ConfidentialOutstandingAmount",
    "VoteLockedAmount",
];

/// The UInt64 fields in base 10 of a numbering of `profile`: AlphaNet's for
/// AlphaNet, rippled 3.5.0's for every other.
fn uint64_base_ten_for(profile: Option<Profile>) -> &'static [&'static str] {
    match profile {
        Some(Profile::AlphaNet) => ALPHANET_UINT64_BASE_TEN,
        _ => UINT64_BASE_TEN,
    }
}

/// rippled 3.5.0's `server_definitions` result, as embedded in this crate,
/// with the post-quantum protocol of XRPLF's `xrplf/quantum` branch at
/// `683bd971f0` added to it:
///
/// - the transactions `PQKeySet` (96) and `SetManifest` (97)
///   (`include/xrpl/protocol/detail/transactions.macro:1090, 1104`);
/// - the ledger entries `Manifest` (0x004D) and `PQPublicKey` (0x0092)
///   (`ledger_entries.macro:643, 671`);
/// - the fields `PQPublicKeyType` (UInt8 23), `PQKeyID` (Hash160 5),
///   `ManifestID` (Hash256 43), `PQPublicKeyData` (Blob 51), `PQPublicKey`
///   (Blob 52), `PQKeySignature` (Blob 53, **not** a signing field) and
///   `Manifest` (STObject 40) (`sfields.macro:33, 174, 226, 340-342, 424`);
/// - the results `telMANIFEST_FEE_MISMATCH` (−382), `tefPAST_MANIFEST_SEQ`
///   (−171), `tefREVOKED_MANIFEST` (−170), `tefMANIFEST_KEY_IN_USE` (−169),
///   `terINSUF_RESERVE` (−81) and `terNO_PQ_KEY` (−80) (`TER.h`).
///
/// Those entries were copied from the `server_definitions` answer of an
/// `xrpld` built from that commit. Nothing else of that branch was added.
/// None of them takes a number 3.5.0 uses (3.5.0's new items stop below
/// them: `ProposalID` Hash256 42, Blobs 47-50, `ProposedTransaction`
/// STObject 39). `xrplf/quantum` at `ab285170bf`, which merged the 3.5.0
/// release, gives the same number and flags for each of the 714 items its
/// `server_definitions` shares with these, and has none these lack
/// (2026-12-09); it lacks only the 33 items of the XChain bridge, which
/// XRPLF's develop removed and the 3.5.0 release still has. The additions
/// change no existing code, field or bytes: a network without the new
/// transactions never sends them. These are [`Definitions::develop`].
///
/// ```
/// use xrpl_core::codec::definitions::DEFINITIONS_JSON;
///
/// let definitions: serde_json::Value = serde_json::from_str(DEFINITIONS_JSON)?;
/// assert_eq!(definitions["TRANSACTION_TYPES"]["Payment"], 0);
/// assert_eq!(definitions["TYPES"]["AccountID"], 8);
/// assert_eq!(definitions["TRANSACTION_TYPES"]["PQKeySet"], 96);
/// assert_eq!(definitions["LEDGER_ENTRY_TYPES"]["PQPublicKey"], 0x92);
/// # Ok::<(), serde_json::Error>(())
/// ```
pub const DEFINITIONS_JSON: &str = include_str!("definitions.json");

/// AlphaNet's `server_definitions` result as the server sent it, read-only
/// from `https://alphanet.rpc.xrplf.org` on 2026-12-22 at 02:46Z (the
/// `status` member left out, every other byte kept: keys sorted, compact).
/// Its `hash` is `2E6A6538037E37F408722A0553C1A120C6E38DFBB927886E1B99A0D1C1824065`,
/// AlphaNet running `xrpld` `c755b98`, and it is the SHA-512Half of the rest
/// of the object as `xrpld` writes it (`ServerDefinitions.cpp:359-363` at
/// `xrplf/alphanet-uov-falcon` `8b755aec22`, unchanged since), which
/// [`Definitions::alphanet`] checks. These are [`Definitions::alphanet`].
///
/// Against the answer bundled before (`42FEACC3…AEA7`, `5f17c29`,
/// 2026-12-14), every change is an addition, from three of XRPLF's public
/// branches: `PreviousKeyExpiration` (UInt32 186) and `PreviousPublicKey`
/// (Blob 244), both on `PayChannel`, and the transaction
/// `PaymentChannelRotate` (199: `Channel`, `PublicKey`)
/// (`xrplf/paychan-key-move` `502f5027a2`); `QuantumRecover` (198: `Owner`,
/// `ZKProof`) and `tefKEY_RETIRED` (-106) (`xrplf/quantum-sunset`
/// `49dc7caf65`); `ConfidentialMPTMigrate` (254: `MPTokenIssuanceID`,
/// `HolderEncryptionKey`, `HolderEncryptedAmount`, `IssuerEncryptedAmount`,
/// `ZKProof`) (`xrplf/confidential-balance-move` `fb83da2288`). No number
/// or field moved. The amendments of the three (`PaymentChannelRotate`,
/// `QuantumSunset`, `ConfidentialMPTMigration`) are supported and not
/// enabled on AlphaNet.
///
/// Before that (`3E5A4A09…8E2B`, 2026-12-08), the `5f17c29` answer added the
/// field `ConfidentialAdds` (UInt8 245, on `MPToken`), and the lattice
/// optionality of the confidential transactions: `ConfidentialMPTConvert`'s
/// EC fields, `ConfidentialMPTConvertBack`'s and `ConfidentialMPTSend`'s
/// commitments optional, three optional fields on
/// `ConfidentialMPTMergeInbox` and `ZKProof` on `MPTokenIssuanceSet`.
///
/// ```
/// use xrpl_core::codec::definitions::ALPHANET_DEFINITIONS_JSON;
///
/// let definitions: serde_json::Value = serde_json::from_str(ALPHANET_DEFINITIONS_JSON)?;
/// assert_eq!(definitions["TRANSACTION_TYPES"]["PQKeySet"], 242);
/// assert_eq!(definitions["TRANSACTION_TYPES"]["QuantumRecover"], 198);
/// assert_eq!(definitions["LEDGER_ENTRY_TYPES"]["PQPublicKey"], 0x0214);
/// assert_eq!(definitions["TRANSACTION_RESULTS"]["terNO_PQ_KEY"], -1);
/// assert_eq!(definitions["TRANSACTION_RESULTS"]["tefKEY_RETIRED"], -106);
/// # Ok::<(), serde_json::Error>(())
/// ```
pub const ALPHANET_DEFINITIONS_JSON: &str = include_str!("definitions_alphanet.json");

/// The `hash` of [`ALPHANET_DEFINITIONS_JSON`]: AlphaNet's `c755b98`.
pub const ALPHANET_DEFINITIONS_HASH: &str =
    "2E6A6538037E37F408722A0553C1A120C6E38DFBB927886E1B99A0D1C1824065";

/// The AlphaNet builds whose `server_definitions` the SDK knows, oldest
/// first: (`build_version`, `hash`). Each later answer only adds to the one
/// before it, so a transaction of an older build encodes the same under
/// [`Definitions::alphanet`]. A drill that checks which build it talks to
/// reads this list; the last entry is the bundled answer.
///
/// ```
/// use xrpl_core::codec::definitions::{ALPHANET_DEFINITIONS_HASH, ALPHANET_KNOWN_DEFINITIONS};
///
/// assert_eq!(ALPHANET_KNOWN_DEFINITIONS.last().map(|b| b.1), Some(ALPHANET_DEFINITIONS_HASH));
/// assert!(ALPHANET_KNOWN_DEFINITIONS.iter().any(|b| b.0 == "3.5.0-alphanet.3+5f17c29"));
/// ```
pub const ALPHANET_KNOWN_DEFINITIONS: [(&str, &str); 3] = [
    (
        "3.5.0-alphanet.3+3d9b1ab",
        "3E5A4A09365B9F7D3E2DC5186A946FF891F9E2566F2B308C769229EA1D8D8E2B",
    ),
    (
        "3.5.0-alphanet.3+5f17c29",
        "42FEACC3E793389C5C866D7F34DB4B4BF6486468591DFA4AC634C9F43E64AEA7",
    ),
    (
        "3.5.0-alphanet.3+c755b98",
        "2E6A6538037E37F408722A0553C1A120C6E38DFBB927886E1B99A0D1C1824065",
    ),
];

/// AlphaNet's network ID (its status feed and `server_info`, 2026-12-08):
/// above 1024, so every transaction there carries it in `NetworkID`.
pub const ALPHANET_NETWORK_ID: u32 = 24100;

/// The post-quantum rule set a numbering goes with: which key-publishing
/// transaction it has and under which names, which key type it publishes,
/// its fee, its ledger key spaces and its `Manifest` entry layout (the
/// `pq_key_set` and `manifest` modules apply them, with the `pq` feature).
///
/// ```
/// use xrpl_core::codec::definitions::{Definitions, Profile};
///
/// assert_eq!(Definitions::develop().profile(), Some(Profile::Quantum));
/// assert_eq!(Definitions::alphanet().profile(), Some(Profile::AlphaNet));
/// assert_eq!(Definitions::uov_develop().profile(), Some(Profile::UovDevelop));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Profile {
    /// XRPLF's `xrplf/quantum` @`683bd971f0` on the develop numbers: an
    /// ML-DSA-44 `PQKeySet` (96). The SDK's default.
    Quantum,
    /// AlphaNet: `xrplf/alphanet-uov-falcon` @`8b755aec22`, the "alphanet
    /// registry" numbers: a UOV `PQKeySet` (242).
    AlphaNet,
    /// XRPLF's `xrplf/uov` @`666fc1d9d2` on the develop numbers: a UOV
    /// `PublicKeySet` (96).
    UovDevelop,
}

impl Profile {
    /// The profile of the numbers `NetworkID` names, for the networks that
    /// have their own numbering: AlphaNet (24100). `None` for any other
    /// network.
    ///
    /// ```
    /// use xrpl_core::codec::definitions::Profile;
    ///
    /// assert_eq!(Profile::for_network_id(24100), Some(Profile::AlphaNet));
    /// assert_eq!(Profile::for_network_id(1), None); // Testnet: the develop numbers
    /// ```
    #[must_use]
    pub fn for_network_id(network_id: u32) -> Option<Profile> {
        (network_id == ALPHANET_NETWORK_ID).then_some(Profile::AlphaNet)
    }

    /// This profile's bundled definitions.
    #[must_use]
    pub fn definitions(self) -> &'static Definitions {
        match self {
            Profile::Quantum => Definitions::develop(),
            Profile::AlphaNet => Definitions::alphanet(),
            Profile::UovDevelop => Definitions::uov_develop(),
        }
    }

    /// The names of the key-publishing transaction, its fields, its ledger
    /// entry and its result.
    ///
    /// ```
    /// use xrpl_core::codec::definitions::Profile;
    ///
    /// assert_eq!(Profile::AlphaNet.key_publishing().transaction, "PQKeySet");
    /// assert_eq!(Profile::UovDevelop.key_publishing().key_field, "KeyForm");
    /// assert_eq!(Profile::UovDevelop.key_publishing().unresolved, "terNO_PUBLISHED_KEY");
    /// ```
    #[must_use]
    pub fn key_publishing(self) -> KeyPublishing {
        match self {
            Profile::Quantum | Profile::AlphaNet => KeyPublishing {
                transaction: "PQKeySet",
                key_field: "PQPublicKey",
                key_id_field: "PQKeyID",
                signature_field: "PQKeySignature",
                entry: "PQPublicKey",
                entry_type_field: "PQPublicKeyType",
                entry_data_field: "PQPublicKeyData",
                unresolved: "terNO_PQ_KEY",
            },
            Profile::UovDevelop => KeyPublishing {
                transaction: "PublicKeySet",
                key_field: "KeyForm",
                key_id_field: "KeyID",
                signature_field: "KeySignature",
                entry: "PublishedKey",
                entry_type_field: "PublicKeyType",
                entry_data_field: "PublicKeyData",
                unresolved: "terNO_PUBLISHED_KEY",
            },
        }
    }

    /// The type byte of the keys this profile publishes (and resolves
    /// references to): 2, ML-DSA-44, for [`Quantum`](Profile::Quantum)
    /// (`PQPublicKey.h:51-53` at `683bd971f0`, which refuses type 1); 1, UOV,
    /// for AlphaNet (`PQPublicKey.h:79-80` at `8b755aec22`, which knows no
    /// other) and [`UovDevelop`](Profile::UovDevelop) (`UOVKey.h:58` at
    /// `666fc1d9d2`).
    #[must_use]
    pub fn published_key_type(self) -> u8 {
        match self {
            Profile::Quantum => 2,
            Profile::AlphaNet | Profile::UovDevelop => 1,
        }
    }

    /// The amendment the published keys need: `Quantum` or `QuantumUOV`.
    #[must_use]
    pub fn key_amendment(self) -> &'static str {
        match self {
            Profile::Quantum => "Quantum",
            Profile::AlphaNet | Profile::UovDevelop => "QuantumUOV",
        }
    }

    /// What a key-publishing transaction pays beyond its base cost, in drops,
    /// at `base_fee` drops per base fee for a key form of `key_form_len`
    /// bytes (saturating):
    ///
    /// - [`Quantum`](Profile::Quantum) and [`UovDevelop`](Profile::UovDevelop):
    ///   ⌊`base_fee` × `key_form_len` / 10⌋ (`PQKeySet.cpp:46-61` at
    ///   `683bd971f0`; `PublicKeySet.cpp:36, 48-60` at `666fc1d9d2`);
    /// - AlphaNet: one drop per byte, `key_form_len`, whatever the base fee
    ///   (`PQKeySet::calculateBaseFee`, `PQKeySet.cpp:51-60` at `8b755aec22`).
    ///
    /// At a 10-drop base fee the two agree (46,593 drops for a UOV key form);
    /// at any other base they differ. A server then scales the whole fee by
    /// its load, as for any transaction.
    ///
    /// ```
    /// use xrpl_core::codec::definitions::Profile;
    ///
    /// assert_eq!(Profile::AlphaNet.publication_fee_drops(10, 46_593), 46_593);
    /// assert_eq!(Profile::UovDevelop.publication_fee_drops(10, 46_593), 46_593);
    /// assert_eq!(Profile::AlphaNet.publication_fee_drops(12, 46_593), 46_593);
    /// assert_eq!(Profile::UovDevelop.publication_fee_drops(12, 46_593), 55_911);
    /// assert_eq!(Profile::Quantum.publication_fee_drops(10, 1314), 1314);
    /// ```
    #[must_use]
    pub fn publication_fee_drops(self, base_fee: u64, key_form_len: usize) -> u64 {
        let len = u64::try_from(key_form_len).unwrap_or(u64::MAX);
        match self {
            Profile::AlphaNet => len,
            Profile::Quantum | Profile::UovDevelop => {
                let extra = u128::from(base_fee).saturating_mul(u128::from(len)) / 10;
                u64::try_from(extra).unwrap_or(u64::MAX)
            }
        }
    }

    /// The space byte of the published-key entry's ledger key:
    /// SHA-512Half(`00` ‖ space ‖ key id). `'k'` (0x6B) on the develop
    /// numbers (`Indexes.cpp:120` at `683bd971f0` and `666fc1d9d2`); `'8'`
    /// (0x38) on AlphaNet (`Indexes.cpp:120` at `8b755aec22`).
    #[must_use]
    pub fn published_key_space(self) -> u8 {
        match self {
            Profile::AlphaNet => b'8',
            Profile::Quantum | Profile::UovDevelop => b'k',
        }
    }

    /// The space byte of a `Manifest` entry's ledger key: SHA-512Half(`00` ‖
    /// space ‖ the 33-byte key). `'M'` (0x4D) on the develop numbers
    /// (`Indexes.cpp:119` at `683bd971f0` and `666fc1d9d2`); `'&'` (0x26) on
    /// AlphaNet (`Indexes.cpp:119` at `8b755aec22`).
    #[must_use]
    pub fn manifest_space(self) -> u8 {
        match self {
            Profile::AlphaNet => b'&',
            Profile::Quantum | Profile::UovDevelop => b'M',
        }
    }

    /// The active definitions' profile ([`Definitions::active`]).
    #[must_use]
    pub fn active() -> Option<Profile> {
        Definitions::active().profile()
    }
}

/// The names a [`Profile`] gives its key-publishing transaction, its fields,
/// its ledger entry and the result of an unresolved reference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct KeyPublishing {
    /// The transaction: `PQKeySet` or `PublicKeySet`.
    pub transaction: &'static str,
    /// Its key form field (publish): `PQPublicKey` or `KeyForm`.
    pub key_field: &'static str,
    /// Its key id field (delete): `PQKeyID` or `KeyID`.
    pub key_id_field: &'static str,
    /// Its proof-of-possession field, not a signing field: `PQKeySignature`
    /// or `KeySignature`.
    pub signature_field: &'static str,
    /// The ledger entry: `PQPublicKey` or `PublishedKey`.
    pub entry: &'static str,
    /// The entry's key type field: `PQPublicKeyType` or `PublicKeyType`.
    pub entry_type_field: &'static str,
    /// The entry's key data field: `PQPublicKeyData` or `PublicKeyData`.
    pub entry_data_field: &'static str,
    /// The result of a reference that names no entry: `terNO_PQ_KEY` or
    /// `terNO_PUBLISHED_KEY`.
    pub unresolved: &'static str,
}

/// A result that the post-quantum transactions and signatures by reference
/// can end with, by what it means. Its name and its code depend on the
/// numbering ([`name`](Self::name), [`code`](Self::code)):
///
/// | | develop (`Quantum`) | AlphaNet | `xrplf/uov` (`UovDevelop`) |
/// |---|---|---|---|
/// | [`NoPublishedKey`](Self::NoPublishedKey) | `terNO_PQ_KEY` −80 | `terNO_PQ_KEY` −1 | `terNO_PUBLISHED_KEY` −80 |
/// | [`InsufficientReserve`](Self::InsufficientReserve) | `terINSUF_RESERVE` −81 | — | `terINSUF_RESERVE` −81 |
/// | [`ManifestFeeMismatch`](Self::ManifestFeeMismatch) | `telMANIFEST_FEE_MISMATCH` −382 | −301 | −382 |
/// | [`PastManifestSequence`](Self::PastManifestSequence) | `tefPAST_MANIFEST_SEQ` −171 | −103 | −171 |
/// | [`RevokedManifest`](Self::RevokedManifest) | `tefREVOKED_MANIFEST` −170 | −104 | −170 |
/// | [`ManifestKeyInUse`](Self::ManifestKeyInUse) | `tefMANIFEST_KEY_IN_USE` −169 | −105 | −169 |
///
/// (`TER.h:55, 189-191, 241-243` and `TER.cpp:142-144, 163, 237-238` at
/// `683bd971f0`, `8b755aec22` and `666fc1d9d2`.) A `ter` result is not
/// final: `xrpld` holds the transaction and tries it again in later
/// ledgers, so `terNO_PQ_KEY` applies once someone publishes the key.
///
/// ```
/// use xrpl_core::codec::definitions::{PqResult, Profile};
///
/// let unresolved = PqResult::NoPublishedKey;
/// assert_eq!(unresolved.name(Profile::Quantum), Some("terNO_PQ_KEY"));
/// assert_eq!(unresolved.code(Profile::AlphaNet), Some(-1));
/// assert_eq!(unresolved.name(Profile::UovDevelop), Some("terNO_PUBLISHED_KEY"));
/// assert_eq!(PqResult::from_name("tefPAST_MANIFEST_SEQ"), Some(PqResult::PastManifestSequence));
/// assert_eq!(PqResult::InsufficientReserve.code(Profile::AlphaNet), None);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PqResult {
    /// A signature names a key by its account reference and no
    /// published-key entry holds it: the signature is not checked and the
    /// transaction not applied, until the key is published
    /// (`STTx.cpp:479-482`, `Transactor.cpp:989-1020` at `683bd971f0`).
    NoPublishedKey,
    /// The master key's account cannot hold the owner reserve of the two
    /// `Manifest` entries a `SetManifest` makes (develop numbers only:
    /// `SetManifest.cpp:369` at `683bd971f0`; AlphaNet's entries hold no
    /// reserve).
    InsufficientReserve,
    /// A `SetManifest`'s fee is not, or cannot be confirmed as, the canonical
    /// one for the server's fee settings (`SetManifest::checkFee`,
    /// `SetManifest.cpp:507-537` at `683bd971f0`): an envelope that passed a
    /// server's ingress, met in an open ledger whose fee settings differ.
    /// `submit` (and a relay) refuses another fee before that, at ingress:
    /// `invalidTransaction`, "fails local checks: Fee is not the canonical
    /// SetManifest fee for this server's open ledger"
    /// (`checkManifestIngressFee`, `OnChainManifests.cpp:129-179` at
    /// `683bd971f0`; `:48-95` at `8b755aec22`).
    ManifestFeeMismatch,
    /// The manifest's sequence is not newer than the one in the ledger.
    PastManifestSequence,
    /// The manifest is for a revoked master key.
    RevokedManifest,
    /// A key the manifest names is in use by another manifest.
    ManifestKeyInUse,
}

impl PqResult {
    /// Every value, in the order of the table above.
    pub const ALL: [PqResult; 6] = [
        PqResult::NoPublishedKey,
        PqResult::InsufficientReserve,
        PqResult::ManifestFeeMismatch,
        PqResult::PastManifestSequence,
        PqResult::RevokedManifest,
        PqResult::ManifestKeyInUse,
    ];

    /// Its name under `profile`'s numbering, or `None` where that numbering
    /// has no such result.
    #[must_use]
    pub fn name(self, profile: Profile) -> Option<&'static str> {
        match (self, profile) {
            (PqResult::NoPublishedKey, Profile::UovDevelop) => Some("terNO_PUBLISHED_KEY"),
            (PqResult::NoPublishedKey, _) => Some("terNO_PQ_KEY"),
            (PqResult::InsufficientReserve, Profile::AlphaNet) => None,
            (PqResult::InsufficientReserve, _) => Some("terINSUF_RESERVE"),
            (PqResult::ManifestFeeMismatch, _) => Some("telMANIFEST_FEE_MISMATCH"),
            (PqResult::PastManifestSequence, _) => Some("tefPAST_MANIFEST_SEQ"),
            (PqResult::RevokedManifest, _) => Some("tefREVOKED_MANIFEST"),
            (PqResult::ManifestKeyInUse, _) => Some("tefMANIFEST_KEY_IN_USE"),
        }
    }

    /// Its code under `profile`'s numbering, read from that profile's
    /// bundled definitions ([`Profile::definitions`]), or `None` where it
    /// has no such result.
    #[must_use]
    pub fn code(self, profile: Profile) -> Option<i32> {
        let name = self.name(profile)?;
        profile.definitions().transaction_result_code(name).ok()
    }

    /// The result a name stands for, under any numbering (`terNO_PQ_KEY`
    /// and `terNO_PUBLISHED_KEY` are both [`NoPublishedKey`](Self::NoPublishedKey)).
    #[must_use]
    pub fn from_name(name: &str) -> Option<PqResult> {
        Some(match name {
            "terNO_PQ_KEY" | "terNO_PUBLISHED_KEY" => PqResult::NoPublishedKey,
            "terINSUF_RESERVE" => PqResult::InsufficientReserve,
            "telMANIFEST_FEE_MISMATCH" => PqResult::ManifestFeeMismatch,
            "tefPAST_MANIFEST_SEQ" => PqResult::PastManifestSequence,
            "tefREVOKED_MANIFEST" => PqResult::RevokedManifest,
            "tefMANIFEST_KEY_IN_USE" => PqResult::ManifestKeyInUse,
            _ => return None,
        })
    }

    /// The result a code stands for under `profile`'s numbering.
    ///
    /// ```
    /// use xrpl_core::codec::definitions::{PqResult, Profile};
    ///
    /// assert_eq!(PqResult::from_code(Profile::AlphaNet, -1), Some(PqResult::NoPublishedKey));
    /// assert_eq!(PqResult::from_code(Profile::Quantum, -1), None); // −80 under the develop numbers
    /// ```
    #[must_use]
    pub fn from_code(profile: Profile, code: i32) -> Option<PqResult> {
        PqResult::ALL
            .into_iter()
            .find(|r| r.code(profile) == Some(code))
    }

    /// What `xrpld` says it means (`TER.cpp` at `683bd971f0`; AlphaNet's
    /// text for [`NoPublishedKey`](Self::NoPublishedKey) names UOV keys).
    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            PqResult::NoPublishedKey => "The key that the signature references is not in the ledger.",
            PqResult::InsufficientReserve => {
                "The account cannot hold the reserve of this entry; it may succeed once it holds more XRP."
            }
            PqResult::ManifestFeeMismatch => {
                "Unsigned SetManifest fee is not, or cannot be confirmed as, canonical for this \
                 server's ledger fee settings."
            }
            PqResult::PastManifestSequence => {
                "The submitted manifest's sequence is not newer than the current."
            }
            PqResult::RevokedManifest => "The submitted manifest is for a revoked master key.",
            PqResult::ManifestKeyInUse => {
                "A key the submitted manifest names is already in use by another manifest."
            }
        }
    }
}

/// One numbering: what each transaction type, ledger entry type, field and
/// result is called and numbered on a network. Cheap to clone (shared).
/// See the [module documentation](self).
///
/// ```
/// use xrpl_core::codec::definitions::Definitions;
///
/// let develop = Definitions::develop();
/// let alphanet = Definitions::alphanet();
/// assert_eq!(develop.transaction_type_code("PQKeySet")?, 96);
/// assert_eq!(alphanet.transaction_type_code("PQKeySet")?, 242);
/// assert_eq!(alphanet.transaction_result_code("terNO_PQ_KEY")?, -1);
/// let field = alphanet.field("PQKeySignature").expect("AlphaNet defines it");
/// assert_eq!((field.type_code, field.field_code, field.is_signing), (7, 247, false));
/// assert_eq!(alphanet.hash(), Some(xrpl_core::codec::definitions::ALPHANET_DEFINITIONS_HASH));
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
#[derive(Clone)]
pub struct Definitions(Arc<Tables>);

struct Tables {
    name: String,
    hash: Option<String>,
    network_id: Option<u32>,
    profile: Option<Profile>,
    transaction_types: HashMap<String, u16>,
    transaction_type_names: HashMap<u16, String>,
    ledger_entry_types: HashMap<String, u16>,
    ledger_entry_type_names: HashMap<u16, String>,
    results: HashMap<String, i32>,
    result_names: HashMap<i32, String>,
    fields: HashMap<String, FieldDef>,
    fields_by_id: HashMap<(u16, u16), FieldDef>,
    uint64_base_ten: &'static [&'static str],
}

impl core::fmt::Debug for Definitions {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Definitions")
            .field("name", &self.0.name)
            .field("hash", &self.0.hash)
            .field("network_id", &self.0.network_id)
            .field("profile", &self.0.profile)
            .field("fields", &self.0.fields.len())
            .finish()
    }
}

/// A name → number section (`TRANSACTION_TYPES`, `LEDGER_ENTRY_TYPES`,
/// `TYPES`): the non-negative entries that fit 16 bits (`Invalid` is −1).
fn codes(defs: &Value, section: &str) -> Result<HashMap<String, u16>, CoreError> {
    let object = defs
        .get(section)
        .and_then(Value::as_object)
        .ok_or_else(|| CoreError::CodecError(format!("definitions without {section}")))?;
    Ok(object
        .iter()
        .filter_map(|(name, value)| Some((name.clone(), u16::try_from(value.as_i64()?).ok()?)))
        .collect())
}

fn reversed<K: Clone + Eq + core::hash::Hash, V: Clone + Eq + core::hash::Hash>(
    map: &HashMap<K, V>,
) -> HashMap<V, K> {
    map.iter().map(|(k, v)| (v.clone(), k.clone())).collect()
}

impl Tables {
    /// The tables of a definitions object (`TYPES`, `FIELDS`,
    /// `TRANSACTION_TYPES`, `LEDGER_ENTRY_TYPES`, `TRANSACTION_RESULTS`).
    fn parse(defs: &Value, name: &str, hash: Option<String>) -> Result<Tables, CoreError> {
        let types = codes(defs, "TYPES")?;
        let transaction_types = codes(defs, "TRANSACTION_TYPES")?;
        let ledger_entry_types = codes(defs, "LEDGER_ENTRY_TYPES")?;
        let results: HashMap<String, i32> = defs
            .get("TRANSACTION_RESULTS")
            .and_then(Value::as_object)
            .ok_or_else(|| CoreError::CodecError("definitions without TRANSACTION_RESULTS".into()))?
            .iter()
            .filter_map(|(n, v)| Some((n.clone(), i32::try_from(v.as_i64()?).ok()?)))
            .collect();
        let entries = defs
            .get("FIELDS")
            .and_then(Value::as_array)
            .ok_or_else(|| CoreError::CodecError("definitions without FIELDS".into()))?;
        let mut fields = HashMap::new();
        let mut fields_by_id: HashMap<(u16, u16), FieldDef> = HashMap::new();
        for entry in entries {
            let (Some(field_name), Some(props)) = (
                entry.get(0).and_then(Value::as_str),
                entry
                    .get(1)
                    .filter(|_| entry.as_array().is_some_and(|a| a.len() == 2)),
            ) else {
                continue;
            };
            let (Some(&type_code), Some(field_code)) = (
                props
                    .get("type")
                    .and_then(Value::as_str)
                    .and_then(|t| types.get(t)),
                props
                    .get("nth")
                    .and_then(Value::as_i64)
                    .and_then(|n| u16::try_from(n).ok()),
            ) else {
                continue;
            };
            let flag = |key: &str| props.get(key).and_then(Value::as_bool).unwrap_or(false);
            let def = FieldDef {
                name: field_name.to_string(),
                type_code,
                field_code,
                is_vl_encoded: flag("isVLEncoded"),
                is_serialized: flag("isSerialized"),
                is_signing: flag("isSigningField"),
            };
            if def.is_serialized {
                if let Some(other) = fields_by_id.get(&(type_code, field_code)) {
                    // Two fields with one code would decode as either.
                    return Err(CoreError::CodecError(format!(
                        "definitions give {} and {field_name} the same code (type {type_code}, nth {field_code})",
                        other.name
                    )));
                }
            }
            fields_by_id.insert((type_code, field_code), def.clone());
            fields.insert(field_name.to_string(), def);
        }
        let transaction_type_names = reversed(&transaction_types);
        let profile = detect_profile(&transaction_types);
        Ok(Tables {
            name: name.to_string(),
            hash,
            network_id: None,
            profile,
            transaction_type_names,
            transaction_types,
            ledger_entry_type_names: reversed(&ledger_entry_types),
            ledger_entry_types,
            result_names: reversed(&results),
            results,
            fields,
            fields_by_id,
            uint64_base_ten: uint64_base_ten_for(profile),
        })
    }
}

/// The profile a numbering's key-publishing transaction says: `PublicKeySet`
/// (`xrplf/uov`), `PQKeySet` 242 (AlphaNet) or 96 (`xrplf/quantum`), else
/// none.
fn detect_profile(transaction_types: &HashMap<String, u16>) -> Option<Profile> {
    if transaction_types.contains_key("PublicKeySet") {
        return Some(Profile::UovDevelop);
    }
    match transaction_types.get("PQKeySet") {
        Some(242) => Some(Profile::AlphaNet),
        Some(96) => Some(Profile::Quantum),
        _ => None,
    }
}

/// `value` as `xrpld`'s `json::FastWriter` writes it: compact, the members of
/// each object in sorted order (`json::Value` keeps them in a `std::map`).
fn canonical_json(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push('{');
            for (i, key) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&Value::String(key.clone()).to_string());
                out.push(':');
                if let Some(v) = map.get(key) {
                    canonical_json(v, out);
                }
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                canonical_json(item, out);
            }
            out.push(']');
        }
        other => out.push_str(&other.to_string()),
    }
}

/// The hash `xrpld` gives a definitions object (`ServerDefinitions.cpp:359-363`
/// at `8b755aec22`): SHA-512Half of it, without `hash` and `status`, as
/// [`canonical_json`] writes it; upper-case hex.
fn definitions_hash(defs: &Map<String, Value>) -> String {
    let mut body = defs.clone();
    body.remove("hash");
    body.remove("status");
    let mut text = String::new();
    canonical_json(&Value::Object(body), &mut text);
    hex::encode_upper(crate::crypto::sha512_half(text.as_bytes()))
}

thread_local! {
    /// The definitions of the innermost [`Definitions::scope`] on this thread.
    static ACTIVE: RefCell<Option<Definitions>> = const { RefCell::new(None) };
}

/// A set of definitions that cannot fail to load (the embedded ones), or an
/// empty set if it somehow did, which every lookup then refuses.
fn bundled(json: &str, name: &str, hash: Option<&str>, network_id: Option<u32>) -> Definitions {
    let value: Value = serde_json::from_str(json).unwrap_or_default();
    let tables = Tables::parse(&value, name, hash.map(str::to_string)).unwrap_or_else(|_| Tables {
        name: name.to_string(),
        hash: None,
        network_id: None,
        profile: None,
        transaction_types: HashMap::new(),
        transaction_type_names: HashMap::new(),
        ledger_entry_types: HashMap::new(),
        ledger_entry_type_names: HashMap::new(),
        results: HashMap::new(),
        result_names: HashMap::new(),
        fields: HashMap::new(),
        fields_by_id: HashMap::new(),
        uint64_base_ten: UINT64_BASE_TEN,
    });
    Definitions(Arc::new(Tables {
        network_id,
        ..tables
    }))
}

static DEVELOP: LazyLock<Definitions> =
    LazyLock::new(|| bundled(DEFINITIONS_JSON, "develop", None, None));

static ALPHANET: LazyLock<Definitions> = LazyLock::new(|| {
    bundled(
        ALPHANET_DEFINITIONS_JSON,
        "alphanet",
        Some(ALPHANET_DEFINITIONS_HASH),
        Some(ALPHANET_NETWORK_ID),
    )
});

static UOV_DEVELOP: LazyLock<Definitions> = LazyLock::new(|| {
    let mut value: Value = serde_json::from_str(DEFINITIONS_JSON).unwrap_or_default();
    uov_develop_definitions(&mut value);
    let text = value.to_string();
    bundled(&text, "uov-develop", None, None)
});

/// The develop definitions rewritten as XRPLF's `xrplf/uov` @`666fc1d9d2`
/// names its items (same numbers; `transactions.macro:1090-1096`,
/// `ledger_entries.macro:643-680`, `sfields.macro:33, 174, 340-344`,
/// `TER.h:241-243`):
/// `PQKeySet` → `PublicKeySet`, `PQPublicKey` (entry) → `PublishedKey`,
/// `PQPublicKeyType` → `PublicKeyType`, `PQKeyID` → `KeyID`,
/// `PQPublicKeyData` → `PublicKeyData`, `PQPublicKey` (field) → `KeyForm`,
/// `PQKeySignature` → `KeySignature`, `terNO_PQ_KEY` → `terNO_PUBLISHED_KEY`
/// (−80); and two new fields, `MasterKeyForm` (Blob 54) and `SigningKeyForm`
/// (Blob 55), both signing fields, which a `Manifest` entry of a UOV key
/// holds. `terTICKET_RESERVED` (−82) is added too, as that branch has it.
fn uov_develop_definitions(defs: &mut Value) {
    fn rename(object: Option<&mut Map<String, Value>>, from: &str, to: &str) {
        if let Some(object) = object {
            if let Some(value) = object.remove(from) {
                object.insert(to.to_string(), value);
            }
        }
    }
    rename(
        defs.get_mut("TRANSACTION_TYPES")
            .and_then(Value::as_object_mut),
        "PQKeySet",
        "PublicKeySet",
    );
    rename(
        defs.get_mut("LEDGER_ENTRY_TYPES")
            .and_then(Value::as_object_mut),
        "PQPublicKey",
        "PublishedKey",
    );
    if let Some(results) = defs
        .get_mut("TRANSACTION_RESULTS")
        .and_then(Value::as_object_mut)
    {
        results.remove("terNO_PQ_KEY");
        results.insert("terNO_PUBLISHED_KEY".into(), Value::from(-80));
        results.insert("terTICKET_RESERVED".into(), Value::from(-82));
    }
    if let Some(fields) = defs.get_mut("FIELDS").and_then(Value::as_array_mut) {
        for entry in fields.iter_mut() {
            let Some(pair) = entry.as_array_mut() else {
                continue;
            };
            let Some(name) = pair.first_mut() else {
                continue;
            };
            let new = match name.as_str() {
                Some("PQPublicKeyType") => "PublicKeyType",
                Some("PQKeyID") => "KeyID",
                Some("PQPublicKeyData") => "PublicKeyData",
                Some("PQPublicKey") => "KeyForm",
                Some("PQKeySignature") => "KeySignature",
                _ => continue,
            };
            *name = Value::from(new);
        }
        for (name, nth) in [("MasterKeyForm", 54), ("SigningKeyForm", 55)] {
            fields.push(
                serde_json::json!([name, {"isSerialized": true, "isSigningField": true,
                "isVLEncoded": true, "nth": nth, "type": "Blob"}]),
            );
        }
    }
}

/// The pseudo-transactions: a server writes them, and they need no
/// `NetworkID` (`preflight0`).
const PSEUDO_TRANSACTIONS: &[&str] = &["EnableAmendment", "SetFee", "UNLModify"];

impl Definitions {
    /// The develop definitions ([`DEFINITIONS_JSON`]): the SDK's default.
    #[must_use]
    pub fn develop() -> &'static Definitions {
        &DEVELOP
    }

    /// AlphaNet's definitions ([`ALPHANET_DEFINITIONS_JSON`]), for
    /// [`ALPHANET_NETWORK_ID`]: every transaction encoded with them must carry
    /// `NetworkID` 24100.
    #[must_use]
    pub fn alphanet() -> &'static Definitions {
        &ALPHANET
    }

    /// The definitions of XRPLF's `xrplf/uov` @`666fc1d9d2`: the develop
    /// numbers under that branch's names, derived from the develop
    /// definitions (see the module documentation). No public network runs
    /// them yet.
    ///
    /// ```
    /// use xrpl_core::codec::definitions::Definitions;
    ///
    /// let uov = Definitions::uov_develop();
    /// assert_eq!(uov.transaction_type_code("PublicKeySet")?, 96);
    /// assert!(uov.transaction_type_code("PQKeySet").is_err());
    /// assert_eq!(uov.transaction_result_code("terNO_PUBLISHED_KEY")?, -80);
    /// let form = uov.field("SigningKeyForm").expect("xrplf/uov defines it");
    /// assert_eq!((form.type_code, form.field_code), (7, 55));
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    #[must_use]
    pub fn uov_develop() -> &'static Definitions {
        &UOV_DEVELOP
    }

    /// The definitions of a server's `server_definitions` answer, as xrpl.js
    /// builds an `XrplDefinitions` from one. `answer` may be the whole
    /// JSON-RPC response (`{"result": {…}}`), its `result`, or a bare
    /// definitions object. If it carries a `hash`, the definitions must hash
    /// to it as `xrpld` computes it (SHA-512Half of the compact,
    /// sorted-key JSON without `hash` and `status`;
    /// `ServerDefinitions.cpp:359-363` at `8b755aec22`), so an answer that
    /// was cut or altered is refused.
    ///
    /// The [`profile`](Self::profile) is read from the key-publishing
    /// transaction the definitions hold, and the UInt64 fields in base 10
    /// ([`uint64_base_ten`](Self::uint64_base_ten)) follow it: AlphaNet's
    /// for [`Profile::AlphaNet`], rippled 3.5.0's five for any other. A
    /// [`network_id`](Self::network_id) can be set with
    /// [`for_network`](Self::for_network).
    ///
    /// ```
    /// use xrpl_core::codec::definitions::{Definitions, Profile, ALPHANET_DEFINITIONS_JSON};
    ///
    /// let answer: serde_json::Value = serde_json::from_str(ALPHANET_DEFINITIONS_JSON)?;
    /// let defs = Definitions::from_server_definitions(&serde_json::json!({"result": answer}))?;
    /// assert_eq!(defs.profile(), Some(Profile::AlphaNet));
    /// assert_eq!(defs.transaction_type_code("SetManifest")?, 253);
    /// // One changed number, and the hash no longer matches.
    /// let mut altered = answer.clone();
    /// altered["TRANSACTION_TYPES"]["SetManifest"] = serde_json::json!(97);
    /// assert!(Definitions::from_server_definitions(&altered).is_err());
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`CoreError::WrongDefinitions`] if the answer does not hash to its
    /// `hash`; [`CoreError::CodecError`] for an answer without the five
    /// sections the codec needs, or one that gives two fields one code.
    pub fn from_server_definitions(answer: &Value) -> Result<Definitions, CoreError> {
        let defs = answer
            .get("result")
            .unwrap_or(answer)
            .as_object()
            .ok_or_else(|| {
                CoreError::CodecError("server_definitions is not a JSON object".into())
            })?;
        let hash = match defs.get("hash") {
            None => None,
            Some(claimed) => {
                let claimed = claimed.as_str().ok_or_else(|| {
                    CoreError::WrongDefinitions("server_definitions' hash is not a string".into())
                })?;
                let computed = definitions_hash(defs);
                if !computed.eq_ignore_ascii_case(claimed) {
                    return Err(CoreError::WrongDefinitions(format!(
                        "the server_definitions answer hashes to {computed}, not to the hash it \
                         carries ({claimed}): it was cut or altered"
                    )));
                }
                Some(computed)
            }
        };
        let tables = Tables::parse(&Value::Object(defs.clone()), "server", hash)?;
        Ok(Definitions(Arc::new(tables)))
    }

    /// These definitions, bound to `network_id`: every transaction encoded
    /// with them must then carry that `NetworkID`.
    ///
    /// ```
    /// use xrpl_core::codec::definitions::Definitions;
    ///
    /// let defs = Definitions::develop().clone().for_network(21337);
    /// let tx = serde_json::json!({"TransactionType": "AccountSet",
    ///     "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Fee": "10", "Sequence": 1});
    /// assert!(defs.encode(&tx).is_err()); // no NetworkID
    /// let mut tx = tx;
    /// tx["NetworkID"] = serde_json::json!(21337);
    /// assert!(defs.encode(&tx).is_ok());
    /// ```
    #[must_use]
    pub fn for_network(self, network_id: u32) -> Definitions {
        let t = &self.0;
        Definitions(Arc::new(Tables {
            name: t.name.clone(),
            hash: t.hash.clone(),
            network_id: Some(network_id),
            profile: t.profile,
            transaction_types: t.transaction_types.clone(),
            transaction_type_names: t.transaction_type_names.clone(),
            ledger_entry_types: t.ledger_entry_types.clone(),
            ledger_entry_type_names: t.ledger_entry_type_names.clone(),
            results: t.results.clone(),
            result_names: t.result_names.clone(),
            fields: t.fields.clone(),
            fields_by_id: t.fields_by_id.clone(),
            uint64_base_ten: t.uint64_base_ten,
        }))
    }

    /// `"develop"`, `"alphanet"`, `"uov-develop"`, or `"server"` for
    /// definitions read with [`from_server_definitions`](Self::from_server_definitions).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// The server's hash of these definitions, when they came from a server
    /// (AlphaNet's bundled ones included); `None` for the develop and
    /// `xrplf/uov` ones, which no server sent as they are.
    #[must_use]
    pub fn hash(&self) -> Option<&str> {
        self.0.hash.as_deref()
    }

    /// The network these definitions are bound to: AlphaNet's 24100, or
    /// one set by [`for_network`](Self::for_network).
    #[must_use]
    pub fn network_id(&self) -> Option<u32> {
        self.0.network_id
    }

    /// The post-quantum rule set these numbers go with (see [`Profile`]),
    /// if they have a key-publishing transaction.
    #[must_use]
    pub fn profile(&self) -> Option<Profile> {
        self.0.profile
    }

    /// The UInt64 fields these definitions read and write in base 10, as
    /// `xrpld`'s JSON does for the fields its `sfields.macro` flags
    /// `kSmdBaseTen`; every other UInt64 is hex. `server_definitions` does
    /// not carry the flag, so the list goes with the numbering: rippled
    /// 3.5.0's five (`sfields.macro:157-165`; `xrplf/alphanet-uov-falcon`
    /// @`8b755aec22` has the same five, `:155-163`), and on AlphaNet
    /// ([`Profile::AlphaNet`]) those and `VoteLockedAmount` (UInt64 253;
    /// `sfields.macro:501` of AlphaNet's build, the `alphanet` compose
    /// `f55c277147` = `3d9b1ab`).
    ///
    /// ```
    /// use serde_json::json;
    /// use xrpl_core::codec::definitions::Definitions;
    ///
    /// let alphanet = Definitions::alphanet();
    /// assert!(alphanet.uint64_base_ten().contains(&"VoteLockedAmount"));
    /// assert_eq!(Definitions::develop().uint64_base_ten().len(), 5);
    /// // "100" is decimal there: 0x64, in UInt64 253 (30 FD).
    /// let entry = json!({"VoteLockedAmount": "100"});
    /// let bytes = alphanet.encode(&entry)?;
    /// assert_eq!(bytes, [0x30, 0xFD, 0, 0, 0, 0, 0, 0, 0, 0x64]);
    /// assert_eq!(alphanet.decode(&bytes)?, entry);
    /// // The develop numbers have no such field.
    /// assert!(Definitions::develop().encode(&entry).is_err());
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    #[must_use]
    pub fn uint64_base_ten(&self) -> &[&str] {
        self.0.uint64_base_ten
    }

    /// Whether these definitions read and write the UInt64 `field_name` in
    /// base 10.
    pub(crate) fn is_uint64_base_ten(&self, field_name: &str) -> bool {
        self.0.uint64_base_ten.contains(&field_name)
    }

    /// The field named `name`.
    #[must_use]
    pub fn field(&self, name: &str) -> Option<&FieldDef> {
        self.0.fields.get(name)
    }

    /// The field with type code `type_code` and field code `field_code`.
    #[must_use]
    pub fn field_by_id(&self, type_code: u16, field_code: u16) -> Option<&FieldDef> {
        self.0.fields_by_id.get(&(type_code, field_code))
    }

    /// The code of the transaction type `name`.
    ///
    /// # Errors
    ///
    /// [`CoreError::CodecError`] for a name these definitions do not hold.
    pub fn transaction_type_code(&self, name: &str) -> Result<u16, CoreError> {
        self.0.transaction_types.get(name).copied().ok_or_else(|| {
            CoreError::CodecError(format!(
                "unknown transaction type: {name} (in the {} definitions)",
                self.0.name
            ))
        })
    }

    /// The name of the transaction type `code`.
    #[must_use]
    pub fn transaction_type_name(&self, code: u16) -> Option<&str> {
        self.0.transaction_type_names.get(&code).map(String::as_str)
    }

    /// The code of the ledger entry type `name`.
    ///
    /// # Errors
    ///
    /// [`CoreError::CodecError`] for a name these definitions do not hold.
    pub fn ledger_entry_type_code(&self, name: &str) -> Result<u16, CoreError> {
        self.0.ledger_entry_types.get(name).copied().ok_or_else(|| {
            CoreError::CodecError(format!(
                "unknown ledger entry type: {name} (in the {} definitions)",
                self.0.name
            ))
        })
    }

    /// The name of the ledger entry type `code`.
    #[must_use]
    pub fn ledger_entry_type_name(&self, code: u16) -> Option<&str> {
        self.0
            .ledger_entry_type_names
            .get(&code)
            .map(String::as_str)
    }

    /// The code of the transaction result `name`.
    ///
    /// # Errors
    ///
    /// [`CoreError::CodecError`] for a name these definitions do not hold.
    pub fn transaction_result_code(&self, name: &str) -> Result<i32, CoreError> {
        self.0.results.get(name).copied().ok_or_else(|| {
            CoreError::CodecError(format!(
                "unknown transaction result: {name} (in the {} definitions)",
                self.0.name
            ))
        })
    }

    /// The name of the transaction result `code`.
    #[must_use]
    pub fn transaction_result_name(&self, code: i32) -> Option<&str> {
        self.0.result_names.get(&code).map(String::as_str)
    }

    /// Run `f` with these as the active definitions on this thread: every
    /// function of the SDK that encodes or decodes inside `f` uses them
    /// (signing, verifying, hashing, the `pq_key_set` and `manifest`
    /// helpers). Scopes nest; the previous definitions come back when `f`
    /// returns or panics.
    ///
    /// `f` is synchronous. An `async` signing function of the SDK reads the
    /// active definitions when it is called, not when its future runs, so a
    /// future made inside a scope keeps its definitions wherever it is polled.
    ///
    /// ```
    /// use xrpl_core::codec::definitions::Definitions;
    ///
    /// assert_eq!(Definitions::active().name(), "develop");
    /// Definitions::alphanet().scope(|| {
    ///     assert_eq!(Definitions::active().name(), "alphanet");
    ///     Definitions::develop().scope(|| assert_eq!(Definitions::active().name(), "develop"));
    ///     assert_eq!(Definitions::active().name(), "alphanet");
    /// });
    /// assert_eq!(Definitions::active().name(), "develop");
    /// ```
    pub fn scope<R>(&self, f: impl FnOnce() -> R) -> R {
        struct Restore(Option<Definitions>);
        impl Drop for Restore {
            fn drop(&mut self) {
                let previous = self.0.take();
                ACTIVE.with(|active| *active.borrow_mut() = previous);
            }
        }
        let previous = ACTIVE.with(|active| active.replace(Some(self.clone())));
        let _restore = Restore(previous);
        f()
    }

    /// The definitions in force on this thread: those of the innermost
    /// [`scope`](Self::scope), else [`develop`](Self::develop).
    #[must_use]
    pub fn active() -> Definitions {
        ACTIVE
            .with(|active| active.borrow().clone())
            .unwrap_or_else(|| Definitions::develop().clone())
    }

    /// Whether these definitions are AlphaNet's: bound to its network, or
    /// with its hash or profile.
    fn is_for(&self, profile: Profile) -> bool {
        self.0.profile == Some(profile)
            || (profile == Profile::AlphaNet
                && (self.0.network_id == Some(ALPHANET_NETWORK_ID)
                    || self.0.hash.as_deref().is_some_and(|hash| {
                        ALPHANET_KNOWN_DEFINITIONS
                            .iter()
                            .any(|known| known.1 == hash)
                    })))
    }

    /// Refuse to write or read `obj` (a top-level transaction) with these
    /// definitions when its network numbers its items otherwise: its
    /// `NetworkID` names a network of another profile, or (writing, `strict`)
    /// these definitions are bound to a network and it does not carry its ID.
    pub(crate) fn check_network(
        &self,
        obj: &Map<String, Value>,
        strict: bool,
    ) -> Result<(), CoreError> {
        let Some(kind) = obj.get("TransactionType") else {
            return Ok(());
        };
        let network_id = obj.get("NetworkID").and_then(super::encode::read_uint32);
        if let Some(id) = network_id {
            if let Some(profile) = Profile::for_network_id(id) {
                if !self.is_for(profile) {
                    return Err(CoreError::WrongDefinitions(format!(
                        "the transaction's NetworkID is {id}, a network with its own numbering \
                         ({profile:?}); these are the {} definitions, which number some items \
                         otherwise. Use Definitions::alphanet() (or that network's \
                         server_definitions), or its scope",
                        self.0.name
                    )));
                }
            }
        }
        if let (true, Some(own)) = (strict, self.0.network_id) {
            let pseudo = kind
                .as_str()
                .is_some_and(|k| PSEUDO_TRANSACTIONS.contains(&k));
            if network_id != Some(own) && !(pseudo && network_id.is_none()) {
                return Err(CoreError::WrongDefinitions(format!(
                    "these are the {} definitions, for network {own}, and the transaction does \
                     not carry NetworkID {own}",
                    self.0.name
                )));
            }
        }
        Ok(())
    }

    /// Encode a transaction or ledger entry (JSON) with these definitions:
    /// [`encode_transaction_json`](super::encode_transaction_json) with these
    /// numbers.
    ///
    /// # Errors
    ///
    /// As `encode_transaction_json`, and [`CoreError::WrongDefinitions`] for
    /// a transaction of another numbering's network (see the module
    /// documentation).
    pub fn encode(&self, json: &Value) -> Result<Vec<u8>, CoreError> {
        super::encode::encode_with(self, json)
    }

    /// Decode a transaction or ledger entry with these definitions:
    /// [`decode_transaction_binary`](super::decode_transaction_binary) with
    /// these numbers.
    ///
    /// ```
    /// use xrpl_core::codec::definitions::Definitions;
    ///
    /// let tx = serde_json::json!({"TransactionType": "PQKeySet", "NetworkID": 24100,
    ///     "Account": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "PQKeyID": "CD".repeat(20),
    ///     "Fee": "10", "Sequence": 3});
    /// let alphanet = Definitions::alphanet();
    /// assert_eq!(alphanet.decode(&alphanet.encode(&tx)?)?, tx);
    /// // The develop numbers cannot read it: 242 is no transaction type there,
    /// // and its NetworkID belongs to AlphaNet.
    /// assert!(Definitions::develop().decode(&alphanet.encode(&tx)?).is_err());
    /// # Ok::<(), xrpl_core::CoreError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// As `decode_transaction_binary`, and [`CoreError::WrongDefinitions`]
    /// for a transaction whose `NetworkID` belongs to a network of another
    /// numbering.
    pub fn decode(&self, bytes: &[u8]) -> Result<Value, CoreError> {
        super::decode::decode_with(self, bytes)
    }

    /// What a single signature covers, with these definitions: as
    /// [`encode_for_signing`](super::encode_for_signing).
    ///
    /// # Errors
    ///
    /// As [`encode`](Self::encode).
    pub fn encode_for_signing(&self, tx: &Value) -> Result<Vec<u8>, CoreError> {
        super::encode::encode_for_signing_with(self, tx)
    }

    /// What one multi-signer signs, with these definitions: as
    /// [`encode_for_multisigning`](super::encode_for_multisigning).
    ///
    /// # Errors
    ///
    /// As [`encode`](Self::encode), and those of `encode_for_multisigning`.
    pub fn encode_for_multisigning(
        &self,
        tx: &Value,
        signing_account: &str,
    ) -> Result<Vec<u8>, CoreError> {
        super::encode::encode_for_multisigning_with(self, tx, signing_account)
    }
}

/// Look up a field definition by name, in the develop definitions
/// ([`Definitions::field`] for others).
///
/// ```
/// use xrpl_core::codec::lookup_field_def;
///
/// let account = lookup_field_def("Account").expect("rippled defines Account");
/// assert_eq!((account.type_code, account.field_code), (8, 1));
/// assert!(lookup_field_def("Acount").is_none());
/// ```
pub fn lookup_field_def(name: &str) -> Option<&'static FieldDef> {
    Definitions::develop().field(name)
}

/// Look up a field definition by (type_code, field_code), in the develop
/// definitions ([`Definitions::field_by_id`] for others).
///
/// ```
/// use xrpl_core::codec::lookup_field_def_by_id;
///
/// let field = lookup_field_def_by_id(2, 27).expect("rippled defines (2, 27)");
/// assert_eq!(field.name, "LastLedgerSequence");
/// ```
pub fn lookup_field_def_by_id(type_code: u16, field_code: u16) -> Option<&'static FieldDef> {
    Definitions::develop().field_by_id(type_code, field_code)
}

/// Convert transaction type name to numeric code, in the develop
/// definitions ([`Definitions::transaction_type_code`] for others).
///
/// ```
/// use xrpl_core::codec::transaction_type_code;
///
/// assert_eq!(transaction_type_code("Payment")?, 0);
/// assert_eq!(transaction_type_code("TrustSet")?, 20);
/// assert!(transaction_type_code("Paymnet").is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::CodecError`] for a name the definitions do not hold.
pub fn transaction_type_code(name: &str) -> Result<u16, CoreError> {
    Definitions::develop().transaction_type_code(name)
}

/// Convert ledger entry type name to numeric code, in the develop
/// definitions ([`Definitions::ledger_entry_type_code`] for others).
///
/// ```
/// use xrpl_core::codec::definitions::ledger_entry_type_code;
///
/// assert_eq!(ledger_entry_type_code("AccountRoot")?, 0x61); // 'a'
/// assert_eq!(ledger_entry_type_code("Offer")?, 0x6F); // 'o'
/// assert!(ledger_entry_type_code("Payment").is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::CodecError`] for a name the definitions do not hold.
pub fn ledger_entry_type_code(name: &str) -> Result<u16, CoreError> {
    Definitions::develop().ledger_entry_type_code(name)
}

/// Granular permission names → PermissionValue codes.
/// These are specific sub-transaction permissions defined in XLS-74d.
static GRANULAR_PERMISSIONS: LazyLock<HashMap<&'static str, u32>> = LazyLock::new(|| {
    let mut m = HashMap::new();
    m.insert("TrustlineAuthorize", 65537);
    m.insert("TrustlineFreeze", 65538);
    m.insert("TrustlineUnfreeze", 65539);
    m.insert("AccountDomainSet", 65540);
    m.insert("AccountEmailHashSet", 65541);
    m.insert("AccountMessageKeySet", 65542);
    m.insert("AccountTransferRateSet", 65543);
    m.insert("AccountTickSizeSet", 65544);
    m.insert("PaymentMint", 65545);
    m.insert("PaymentBurn", 65546);
    m.insert("MPTokenIssuanceLock", 65547);
    m.insert("MPTokenIssuanceUnlock", 65548);
    m
});

/// The granular permission named by a PermissionValue code, if it is one.
///
/// ```
/// use xrpl_core::codec::definitions::granular_permission_name;
///
/// assert_eq!(granular_permission_name(65537), Some("TrustlineAuthorize"));
/// // 1 is a whole transaction type (Payment), not a granular permission.
/// assert_eq!(granular_permission_name(1), None);
/// ```
pub fn granular_permission_name(code: u32) -> Option<&'static str> {
    GRANULAR_PERMISSIONS
        .iter()
        .find(|(_, &c)| c == code)
        .map(|(&name, _)| name)
}

/// Resolve a PermissionValue string to its u32 code, in the develop
/// definitions. Checks granular permissions first, then falls back to
/// transaction type + 1.
///
/// ```
/// use xrpl_core::codec::definitions::permission_value_code;
///
/// assert_eq!(permission_value_code("TrustlineAuthorize")?, 65537);
/// assert_eq!(permission_value_code("Payment")?, 1); // Payment is type 0
/// assert!(permission_value_code("Nothing").is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::CodecError`] if `name` is neither a granular permission
/// nor a transaction type.
pub fn permission_value_code(name: &str) -> Result<u32, CoreError> {
    permission_value_code_with(Definitions::develop(), name)
}

/// [`permission_value_code`] with `defs`' transaction types.
pub(crate) fn permission_value_code_with(defs: &Definitions, name: &str) -> Result<u32, CoreError> {
    if let Some(&code) = GRANULAR_PERMISSIONS.get(name) {
        return Ok(code);
    }
    // Transaction type names use code + 1
    if let Ok(tt_code) = defs.transaction_type_code(name) {
        return Ok(u32::from(tt_code) + 1);
    }
    Err(CoreError::CodecError(format!(
        "unknown PermissionValue: {name}"
    )))
}

/// The code of a transaction result (engine result), as `rippled` 3.5.0
/// defines it (the develop definitions; [`Definitions::transaction_result_code`]
/// for others): `tesSUCCESS` is 0, the `tec` codes (failed, in a ledger, fee
/// charged) run from 100, and the others (never in a ledger) are negative.
///
/// ```
/// use xrpl_core::codec::definitions::transaction_result_code;
///
/// assert_eq!(transaction_result_code("tesSUCCESS")?, 0);
/// assert_eq!(transaction_result_code("tecPATH_DRY")?, 128);
/// assert_eq!(transaction_result_code("tefPAST_SEQ")?, -190);
/// assert!(transaction_result_code("tesNOTHING").is_err());
/// # Ok::<(), xrpl_core::CoreError>(())
/// ```
///
/// # Errors
///
/// [`CoreError::CodecError`] if `rippled` defines no result named `name`.
pub fn transaction_result_code(name: &str) -> Result<i32, CoreError> {
    Definitions::develop().transaction_result_code(name)
}

/// The name of a transaction result code (`0` is `tesSUCCESS`), if `rippled`
/// 3.5.0 defines one (the develop definitions;
/// [`Definitions::transaction_result_name`] for others).
///
/// ```
/// use xrpl_core::codec::definitions::transaction_result_name;
///
/// assert_eq!(transaction_result_name(0), Some("tesSUCCESS"));
/// assert_eq!(transaction_result_name(128), Some("tecPATH_DRY"));
/// assert_eq!(transaction_result_name(99), None);
/// ```
pub fn transaction_result_name(code: i32) -> Option<&'static str> {
    Definitions::develop().transaction_result_name(code)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn loads_transaction_types() {
        assert_eq!(transaction_type_code("Payment").unwrap(), 0);
        assert_eq!(transaction_type_code("OfferCreate").unwrap(), 7);
        assert_eq!(transaction_type_code("TrustSet").unwrap(), 20);
        assert_eq!(transaction_type_code("AMMCreate").unwrap(), 35);
    }

    #[test]
    fn loads_field_definitions() {
        let account = lookup_field_def("Account").unwrap();
        assert_eq!(account.type_code, 8);
        assert_eq!(account.field_code, 1);
        assert!(account.is_vl_encoded);
        assert!(account.is_serialized);

        let fee = lookup_field_def("Fee").unwrap();
        assert_eq!(fee.type_code, 6);
        assert_eq!(fee.field_code, 8);
    }

    #[test]
    fn lookup_by_id_works() {
        let f = lookup_field_def_by_id(1, 2).unwrap();
        assert_eq!(f.name, "TransactionType");
    }

    #[test]
    fn field_count_reasonable() {
        // Should have hundreds of fields
        assert!(Definitions::develop().0.fields.len() > 100);
        assert!(Definitions::alphanet().0.fields.len() > 500);
    }

    /// The bundled AlphaNet answer hashes to its hash, as xrpld computes it.
    #[test]
    fn alphanet_definitions_hash_to_their_hash() {
        let value: Value = serde_json::from_str(ALPHANET_DEFINITIONS_JSON).unwrap();
        let object = value.as_object().unwrap();
        assert_eq!(object["hash"], ALPHANET_DEFINITIONS_HASH);
        assert_eq!(definitions_hash(object), ALPHANET_DEFINITIONS_HASH);
        let parsed = Definitions::from_server_definitions(&value).unwrap();
        assert_eq!(parsed.hash(), Some(ALPHANET_DEFINITIONS_HASH));
        assert_eq!(parsed.profile(), Some(Profile::AlphaNet));
        assert_eq!(
            Definitions::alphanet().0.fields.len(),
            parsed.0.fields.len()
        );
    }

    /// Every bundled set parses whole (no empty fallback).
    #[test]
    fn bundled_definitions_parse() {
        for defs in [
            Definitions::develop(),
            Definitions::alphanet(),
            Definitions::uov_develop(),
        ] {
            assert!(defs.0.fields.len() > 100, "{}", defs.name());
            assert!(defs.transaction_type_code("Payment").is_ok());
        }
        let develop: Value = serde_json::from_str(DEFINITIONS_JSON).unwrap();
        assert!(Tables::parse(&develop, "develop", None).is_ok());
    }

    /// Two serialized fields with one code are refused.
    #[test]
    fn a_duplicate_code_is_refused() {
        let defs = serde_json::json!({"TYPES": {"UInt8": 16}, "TRANSACTION_TYPES": {},
            "LEDGER_ENTRY_TYPES": {}, "TRANSACTION_RESULTS": {}, "FIELDS": [
            ["A", {"isSerialized": true, "isSigningField": true, "isVLEncoded": false, "nth": 1, "type": "UInt8"}],
            ["B", {"isSerialized": true, "isSigningField": true, "isVLEncoded": false, "nth": 1, "type": "UInt8"}]]});
        assert!(Definitions::from_server_definitions(&defs).is_err());
    }

    /// `VoteLockedAmount` (UInt64 253) is read and written in base 10 under
    /// AlphaNet's numbering, as AlphaNet's build flags it `kSmdBaseTen`
    /// (`sfields.macro:501` of the `alphanet` compose `f55c277147` =
    /// `3d9b1ab`), and is unknown under the develop one. A server's AlphaNet
    /// answer gets AlphaNet's list, any other answer rippled 3.5.0's, and
    /// `for_network` keeps the list.
    #[test]
    fn vote_locked_amount_is_base_ten_on_alphanet_only() {
        let entry = serde_json::json!({"VoteLockedAmount": "100"});
        let alphanet = Definitions::alphanet();
        assert_eq!(alphanet.uint64_base_ten(), ALPHANET_UINT64_BASE_TEN);
        let bytes = alphanet.encode(&entry).unwrap();
        assert_eq!(bytes, [0x30, 0xFD, 0, 0, 0, 0, 0, 0, 0, 0x64]);
        assert_eq!(alphanet.decode(&bytes).unwrap(), entry);
        assert_eq!(
            alphanet
                .decode(&[0x30, 0xFD, 0, 0, 0, 0, 0, 0, 1, 0])
                .unwrap(),
            serde_json::json!({"VoteLockedAmount": "256"})
        );
        // BallotWeight (UInt64 254), AlphaNet's too, is hex.
        let weight = serde_json::json!({"BallotWeight": "100"});
        assert_eq!(
            alphanet.encode(&weight).unwrap(),
            [0x30, 0xFE, 0, 0, 0, 0, 0, 0, 1, 0]
        );

        let develop = Definitions::develop();
        assert_eq!(develop.uint64_base_ten(), UINT64_BASE_TEN);
        assert!(develop.field("VoteLockedAmount").is_none());
        assert!(matches!(
            develop.encode(&entry),
            Err(CoreError::UnknownField(_))
        ));
        assert!(matches!(
            develop.decode(&bytes),
            Err(CoreError::UnknownField(_))
        ));
        let uov = Definitions::uov_develop();
        assert!(uov.field("VoteLockedAmount").is_none());
        assert_eq!(uov.uint64_base_ten(), UINT64_BASE_TEN);

        let answer: Value = serde_json::from_str(ALPHANET_DEFINITIONS_JSON).unwrap();
        let server = Definitions::from_server_definitions(&answer).unwrap();
        assert_eq!(server.profile(), Some(Profile::AlphaNet));
        assert_eq!(server.uint64_base_ten(), ALPHANET_UINT64_BASE_TEN);
        assert_eq!(server.encode(&entry).unwrap(), bytes);
        let answer: Value = serde_json::from_str(DEFINITIONS_JSON).unwrap();
        let server = Definitions::from_server_definitions(&answer).unwrap();
        assert_eq!(server.profile(), Some(Profile::Quantum));
        assert_eq!(server.uint64_base_ten(), UINT64_BASE_TEN);

        let bound = alphanet.clone().for_network(ALPHANET_NETWORK_ID);
        assert_eq!(bound.uint64_base_ten(), ALPHANET_UINT64_BASE_TEN);
        let bound = develop.clone().for_network(21337);
        assert_eq!(bound.uint64_base_ten(), UINT64_BASE_TEN);
    }

    #[test]
    fn scope_restores_after_a_panic() {
        let result = std::panic::catch_unwind(|| {
            Definitions::alphanet().scope(|| panic!("inside the scope"));
        });
        assert!(result.is_err());
        assert_eq!(Definitions::active().name(), "develop");
    }
}
