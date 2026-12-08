#!/usr/bin/env python3
"""Record `tests/vectors/falcon_xrpld.json`: Falcon-512 answers of a real xrpld (the `falcon` feature's tests).

Two steps, run as they were on 2026-12-08:

  python3 -I record_falcon_xrpld.py collect --rpc http://127.0.0.1:15931 --version "$(xrpld --version)" --out raw.json
  python3 -I record_falcon_xrpld.py shape raw.json --sha256 <sha256 of the xrpld binary> \
      --out crates/xrpl-core/tests/vectors/falcon_xrpld.json

`collect` talks to an xrpld that runs STANDALONE and OFFLINE, one admin JSON-RPC port on 127.0.0.1, with
QuantumFalcon voted into its genesis ledger. The one used was built from XRPLF/rippled
xrplf/alphanet-uov-falcon @8b755aec22 and started as `xrpld --conf <cfg> -a --start` with this config
(paths are the operator's own):

  [server]
  port_rpc_admin_local
  [port_rpc_admin_local]
  port = 15931
  ip = 127.0.0.1
  admin = 127.0.0.1
  protocol = http
  [peer_private]
  1
  [node_size]
  tiny
  [node_db]
  type=NuDB
  path=<dir>/db/nudb
  [database_path]
  <dir>/db
  [debug_logfile]
  <dir>/debug.log
  [amendments]
  8D0892BD662880DCB4ADA5A4B5D42C8CB6773E9C2A88FBBE63CBAC55B8CDA72D QuantumFalcon
  [ssl_verify]
  0

For 100 fixed seeds (00..0F, FF..FF, then the first 16 bytes of SHA-512("falcon vector <i>") for i = 0..97):
  wallet_propose {seed_hex, key_type: falcon}
and for the first 8 of them:
  validation_create {secret: <seed>, key_type: falcon}
  sign {tx_json: <Payment>, seed: <seed>, key_type: falcon, offline: true}   (`secret` with `key_type` is refused)
  channel_authorize {channel_id, amount, seed: <seed>, key_type: falcon}

`shape` keeps every answer except the seeds' text forms (master_seed, master_key, validation_seed,
validation_key): the keys are throwaway, but a seed string must not reach a public repository, and
seed_hex is enough to derive them. The keys are test keys on a throwaway standalone ledger.
"""
import argparse
import collections
import hashlib
import json
import urllib.request

CHANNEL = "5DB01B7FFED6B67E6B0414DED11E051D2EE2B7619CE0EAA6286D67A3A4D5BDB3"


def rpc(url, method, params):
    body = json.dumps({"method": method, "params": [params]}).encode()
    req = urllib.request.Request(url, data=body, headers={"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=60) as r:
        resp = json.load(r)
    result = resp.get("result", resp)
    if result.get("status") != "success":
        raise SystemExit(f"{method} failed: {json.dumps(result)[:400]}")
    return result


def collect(a):
    seeds = [bytes(range(16)), bytes([0xFF] * 16)]
    seeds += [hashlib.sha512(f"falcon vector {i}".encode()).digest()[:16] for i in range(a.count - 2)]
    wallets = []
    for seed in seeds:
        r = rpc(a.rpc, "wallet_propose", {"seed_hex": seed.hex().upper(), "key_type": "falcon"})
        r.pop("status", None)
        r["seed_hex"] = seed.hex().upper()
        wallets.append(r)
    extras = []
    for i, w in enumerate(wallets[:8]):
        v = rpc(a.rpc, "validation_create", {"secret": w["master_seed"], "key_type": "falcon"})
        v.pop("status", None)
        tx = {"TransactionType": "Payment", "Account": w["account_id"],
              "Destination": "rHb9CJAWyB4rj91VRWn96DkukG4bwdtyTh", "Amount": str(1_000_000 + i),
              "Fee": "12", "Sequence": i + 1, "Flags": 0}
        s = rpc(a.rpc, "sign", {"tx_json": tx, "seed": w["master_seed"], "key_type": "falcon",
                                "offline": True})
        c = rpc(a.rpc, "channel_authorize", {"channel_id": CHANNEL, "amount": str(1_000_000 + i),
                                             "seed": w["master_seed"], "key_type": "falcon"})
        extras.append({"seed_hex": w["seed_hex"], "validation_create": v,
                       "sign": {"tx_json": tx, "tx_blob": s["tx_blob"], "hash": s["tx_json"]["hash"]},
                       "channel_authorize": {"channel_id": CHANNEL, "amount": str(1_000_000 + i),
                                             "signature": c["signature"]}})
    with open(a.out, "w") as f:
        json.dump({"xrpld_version": a.version, "wallets": wallets, "extras": extras}, f, indent=1)
        f.write("\n")
    print(f"{len(wallets)} wallets, {len(extras)} extras -> {a.out}")


def shape(a):
    od = collections.OrderedDict
    d = json.load(open(a.raw), object_pairs_hook=od)
    wallets = []
    for w in d["wallets"]:
        assert w["seed_hex"] == w["master_seed_hex"] and w["key_type"] == "falcon"
        wallets.append(od((k, w[k]) for k in ["seed_hex", "key_type", "account_id", "public_key",
                                               "public_key_hex"]))
    extras = []
    for e in d["extras"]:
        v = e["validation_create"]
        extras.append(od([
            ("seed_hex", e["seed_hex"]),
            ("validation_create", od((k, v[k]) for k in ["key_type", "validation_public_key",
                                                         "validation_private_key"])),
            ("sign", e["sign"]),
            ("channel_authorize", e["channel_authorize"]),
        ]))
    out = od()
    out["source"] = ("A standalone, offline xrpld (127.0.0.1 only) built from XRPLF/rippled "
                     "xrplf/alphanet-uov-falcon @8b755aec22 (the branch AlphaNet composes), with QuantumFalcon "
                     "enabled at genesis")
    out["xrpld_version"] = d["xrpld_version"]
    out["xrpld_sha256"] = a.sha256
    out["made"] = a.made
    out["about"] = (
        "Throwaway test keys. `wallets`: wallet_propose {seed_hex, key_type: falcon} for 100 seeds: 00..0F, "
        "FF..FF, and the first 16 bytes of SHA-512(\"falcon vector <i>\") for i = 0..97; the seed's text forms "
        "(master_seed, master_key) are left out. `extras`, for the first 8 seeds: validation_create {secret, "
        "key_type: falcon} (its node tokens of the same key; its validation_seed and validation_key left out), "
        "sign {tx_json, seed, key_type: falcon, offline: true} of a Payment, and channel_authorize {channel_id, "
        "amount, seed, key_type: falcon}. Every other value is xrpld's answer as it gave it.")
    out["wallets"] = wallets
    out["extras"] = extras
    with open(a.out, "w") as f:
        f.write(json.dumps(out, indent=1) + "\n")
    print(f"{len(wallets)} wallets, {len(extras)} extras -> {a.out}")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    c = sub.add_parser("collect")
    c.add_argument("--rpc", required=True)
    c.add_argument("--version", required=True)
    c.add_argument("--out", required=True)
    c.add_argument("--count", type=int, default=100)
    s = sub.add_parser("shape")
    s.add_argument("raw")
    s.add_argument("--sha256", required=True)
    s.add_argument("--made", default="2026-12-08")
    s.add_argument("--out", required=True)
    a = ap.parse_args()
    collect(a) if a.cmd == "collect" else shape(a)


if __name__ == "__main__":
    main()
