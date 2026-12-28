#!/usr/bin/env python3
"""Swap the official deployment manifest to the independent v2 stack.

Dry-run by default: prints every replacement it would make. With --apply it
rewrites deployment/testnet.json, web/src/data/testnet.json, README.md and
BUIDL.md from the v1 -> v2 mapping (contracts by name, transactions by label,
accounts by key, muxed address, hashes in full and short forms, ledgers).

After --apply you MUST re-run, in order:
    python3 tools/check.py
    python3 tools/security_check.py
    node tools/web_runtime_check.mjs
    cd web && npm run build
and only push when all are green. Secrets are never read by this script.
"""
import json
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def load(p):
    with open(p) as f:
        return json.load(f)


def tx_map(old, new):
    pairs = {}

    def walk(o, n, path=""):
        if isinstance(o, dict) and isinstance(n, dict):
            if "hash" in o and "hash" in n:
                pairs[o["hash"]] = n["hash"]
                if "ledger" in o and "ledger" in n and o["ledger"] and n["ledger"]:
                    pairs[f"ledger:{o['ledger']}"] = str(n["ledger"])
            for k in o:
                if k in n:
                    walk(o[k], n[k], path + "/" + k)
        elif isinstance(o, list) and isinstance(n, list):
            by_label_o = {x.get("label"): x for x in o if isinstance(x, dict) and "label" in x}
            by_label_n = {x.get("label"): x for x in n if isinstance(x, dict) and "label" in x}
            for label in by_label_o:
                if label in by_label_n:
                    walk(by_label_o[label], by_label_n[label], path + "/" + label)

    walk(old, new)
    return pairs


def main():
    apply = "--apply" in sys.argv
    old = load(os.path.join(ROOT, "deployment", "testnet.json"))
    new = load(os.path.join(ROOT, "deployment", "testnet-v2.json"))

    pairs = {}
    for name, c in old["contracts"].items():
        pairs[c["contract_id"]] = new["contracts"][name]["contract_id"]
    for key, addr in old["accounts"].items():
        if key in new["accounts"]:
            pairs[addr] = new["accounts"][key]
    old_mux = old["scenarios"]["scenario_2_instant_redemption_cap84_muxed"].get("muxed_address")
    new_mux = new["scenarios"]["scenario_2_instant_redemption_cap84_muxed"].get("muxed_address")
    if old_mux and new_mux:
        pairs[old_mux] = new_mux
    hashes = tx_map(old, new)
    ledgers = {k[7:]: v for k, v in hashes.items() if k.startswith("ledger:")}
    hashes = {k: v for k, v in hashes.items() if not k.startswith("ledger:")}
    for h, nh in list(hashes.items()):
        pairs[h] = nh
        pairs[f"{h[:8]}…{h[-5:]}"] = f"{nh[:8]}…{nh[-5:]}"

    print(f"mapping: {len(pairs)} string pairs, {len(ledgers)} ledger pairs")
    print(f"vault: {old['contracts']['clearexit_vault']['contract_id']} -> {new['contracts']['clearexit_vault']['contract_id']}")

    targets = ["README.md", "BUIDL.md"]
    for rel in targets:
        path = os.path.join(ROOT, rel)
        text = open(path).read()
        changed = 0
        for o, n in sorted(pairs.items(), key=lambda kv: -len(kv[0])):
            c = text.count(o)
            if c:
                changed += c
                text = text.replace(o, n)
        for o, n in ledgers.items():
            c = len(re.findall(rf"(?<![0-9]){o}(?![0-9])", text))
            if c:
                changed += c
                text = re.sub(rf"(?<![0-9]){o}(?![0-9])", n, text)
        print(f"{rel}: {changed} replacements")
        if apply:
            open(path, "w").write(text)

    if apply:
        for dest in ["deployment/testnet.json", "web/src/data/testnet.json"]:
            with open(os.path.join(ROOT, dest), "w") as f:
                json.dump(new, f, indent=2)
        print("manifests swapped. Now run the three auditors and the web build before pushing.")
    else:
        print("dry-run only. Re-run with --apply to perform the swap.")


if __name__ == "__main__":
    main()
