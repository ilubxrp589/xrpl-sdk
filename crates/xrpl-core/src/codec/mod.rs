//! The XRP Ledger's binary format. [`encode_transaction_json`] and
//! [`decode_transaction_binary`] convert between `rippled`'s JSON and its
//! canonical binary form, for transactions and ledger entries alike. Field
//! and type definitions come from `rippled` 3.5.0's `server_definitions`,
//! plus the post-quantum transactions, entries and fields of XRPLF's
//! `xrplf/quantum` branch ([`definitions::DEFINITIONS_JSON`]); a field they
//! do not hold is an error, as in `rippled`.
//!
//! Networks that number their items otherwise (AlphaNet) have their own
//! [`Definitions`]: see [`definitions`] for the numbering profiles, how to
//! read any server's `server_definitions`, and [`Definitions::scope`].

/// Amount encoding.
pub mod amount;
/// Binary → JSON.
pub mod decode;
/// Field and type definitions, from `rippled` 3.5.0's `server_definitions`
/// (the default) and other networks' (numbering profiles).
pub mod definitions;
/// JSON → binary.
pub mod encode;
/// Field IDs and length prefixes.
pub mod field;
mod number;

pub use decode::decode_transaction_binary;
pub use definitions::{
    lookup_field_def, lookup_field_def_by_id, transaction_type_code, Definitions,
};
pub use encode::{encode_for_multisigning, encode_for_signing, encode_transaction_json};
pub use field::{decode_vl, encode_vl, FieldId};
