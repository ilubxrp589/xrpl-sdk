"""One-time extraction of the lattice proofs of AlphaNet's drill of 2026-12-11.

usage: python3 -I extract_drill.py <drill record .json> <out.json>

The drill record holds each transaction as AlphaNet's public RPC returned it
(`tx` with its metadata, validated). For each transaction with a lattice proof
this writes what xrpld's transactor hands the verifier, taken from the
transaction and from the ledger state before it, the way xrpld reads it:

- register (MPTokenIssuanceSet, a first ConfidentialMPTConvert): the key in
  the transaction;
- send: the three keys (sender's and destination's MPToken, the issuance's),
  the sender's ConfidentialBalanceSpending and ConfidentialBalanceVersion
  before the transaction (its PreviousFields, or its FinalFields when they did
  not change), and Sender ‖ Destination ‖ Issuer EncryptedAmount;
- convertback: the holder's key, spending and version before the
  transaction, and MPTAmount.

The context hashes are not written: the crate's tests compute them with
`xrpl_lattice::context` from the account, issuance, sequence, destination and
version written here. Every byte string is kept as the ledger shows it
(uppercase hex).
"""
import hashlib, json, sys

src, out = sys.argv[1], sys.argv[2]
ALPHABET = "rpshnaf39wBUDNEGHJKLM4PQRST7VWXYZ2bcdeCg65jkm8oFqi1tuvAxyz"


def account_id(address):
    """The 20-byte account ID of a classic address (checksum checked)."""
    n = 0
    for ch in address:
        n = n * 58 + ALPHABET.index(ch)
    raw = n.to_bytes(25, "big")
    assert raw[0] == 0, address
    body, check = raw[:21], raw[21:]
    assert hashlib.sha256(hashlib.sha256(body).digest()).digest()[:4] == check, address
    return body[1:].hex().upper()


def mptoken_before(tx, owner):
    """The fields of `owner`'s MPToken before `tx`: FinalFields overlaid with
    PreviousFields (the values that changed)."""
    for node in tx["meta"]["AffectedNodes"]:
        for kind, entry in node.items():
            if entry.get("LedgerEntryType") != "MPToken" or kind != "ModifiedNode":
                continue
            final = entry["FinalFields"]
            if final["Account"] != owner:
                continue
            before = dict(final)
            before.update(entry.get("PreviousFields", {}))
            return before
    raise SystemExit("no MPToken of %s in %s" % (owner, tx["hash"]))


raw = open(src, "rb").read()
record = json.loads(raw)
issuance = record["issuance"]
txs = record["transactions"]
steps = [s for s in record["steps"] if s["result"] == "tesSUCCESS"]

issuer_key = None
vectors = []
for step in steps:
    tx = txs[step["hash"]]
    assert tx["validated"] is True and tx["meta"]["TransactionResult"] == "tesSUCCESS"
    assert tx["hash"] == step["hash"]
    ty = tx["TransactionType"]
    if "ZKProof" not in tx:
        continue
    assert "TicketSequence" not in tx
    v = {
        "step": step["name"],
        "tx_hash": tx["hash"],
        "ledger_index": tx["ledger_index"],
        "transaction_type": ty,
        "account": account_id(tx["Account"]),
        "issuance": tx["MPTokenIssuanceID"],
        "sequence": tx["Sequence"],
    }
    assert tx["MPTokenIssuanceID"] == issuance
    if ty == "MPTokenIssuanceSet":
        v["relation"] = "register"
        v["key"] = tx["IssuerEncryptionKey"]
        issuer_key = tx["IssuerEncryptionKey"]
    elif ty == "ConfidentialMPTConvert":
        assert "HolderEncryptionKey" in tx
        v["relation"] = "register"
        v["key"] = tx["HolderEncryptionKey"]
    elif ty == "ConfidentialMPTSend":
        sender = mptoken_before(tx, tx["Account"])
        dest = mptoken_before(tx, tx["Destination"])
        assert issuer_key is not None
        v["relation"] = "send"
        v["destination"] = account_id(tx["Destination"])
        v["version"] = sender.get("ConfidentialBalanceVersion", 0)
        v["sender_key"] = sender["HolderEncryptionKey"]
        v["destination_key"] = dest["HolderEncryptionKey"]
        v["issuer_key"] = issuer_key
        v["spending"] = sender["ConfidentialBalanceSpending"]
        v["encryption"] = (tx["SenderEncryptedAmount"] + tx["DestinationEncryptedAmount"]
                           + tx["IssuerEncryptedAmount"])
    elif ty == "ConfidentialMPTConvertBack":
        holder = mptoken_before(tx, tx["Account"])
        v["relation"] = "convertback"
        v["version"] = holder.get("ConfidentialBalanceVersion", 0)
        v["key"] = holder["HolderEncryptionKey"]
        v["spending"] = holder["ConfidentialBalanceSpending"]
        v["amount"] = int(tx["MPTAmount"])
        for node in tx["meta"]["AffectedNodes"]:
            e = node.get("ModifiedNode", {})
            if e.get("LedgerEntryType") == "MPTokenIssuance":
                assert e["FinalFields"]["IssuerEncryptionKey"] == issuer_key
    else:
        raise SystemExit("unexpected proof in a " + ty)
    v["proof"] = tx["ZKProof"]
    vectors.append(v)

doc = {
    "source": "AlphaNet (NetworkID 24100), the lattice drill of 2026-12-11: validated "
              "transactions and metadata as its public RPC returned them",
    "issuance": issuance,
    "record_sha256": hashlib.sha256(raw).hexdigest(),
    "note": "byte strings are uppercase hex, as on the ledger; contexts are computed by the tests",
    "vectors": vectors,
}
with open(out, "w") as f:
    json.dump(doc, f, indent=1)
    f.write("\n")
for v in vectors:
    print(v["step"], v["relation"], len(v["proof"]) // 2, "proof bytes")
