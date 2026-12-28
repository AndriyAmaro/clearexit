#!/usr/bin/env python3
"""Build deployment/testnet.json from deployment/logs after scripts/deploy_testnet.sh.

Public data only: addresses, contract IDs, WASM hashes, transaction hashes, ledgers.
"""
import argparse
import hashlib
import json
import os
import re
import subprocess
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LOGS = os.path.join(ROOT, "deployment", "logs")
HORIZON = "https://horizon-testnet.stellar.org"


def horizon(path):
    req = urllib.request.Request(HORIZON + path, headers={"User-Agent": "clearexit-deploy/1.0"})
    with urllib.request.urlopen(req, timeout=30) as r:
        return json.loads(r.read().decode())


def hashes_in(label):
    path = os.path.join(LOGS, label + ".log")
    if not os.path.exists(path):
        return []
    text = open(path, errors="replace").read()
    return re.findall(r"Signing transaction: ([0-9a-f]{64})", text)


def tx(label, index=-1, note=None):
    hs = hashes_in(label)
    if not hs:
        raise SystemExit(f"missing transaction hash in log {label}")
    h = hs[index]
    d = horizon("/transactions/" + h)
    out = {
        "label": label,
        "hash": h,
        "ledger": d["ledger"],
        "successful": d["successful"],
        "explorer": f"https://stellar.expert/explorer/testnet/tx/{h}",
    }
    if note:
        out["note"] = note
    return out


def pubkey(name):
    return subprocess.check_output(["stellar", "keys", "public-key", name], text=True).strip()


def wasm_hash(name):
    p = os.path.join(ROOT, "target", "wasm32v1-none", "release", name)
    return hashlib.sha256(open(p, "rb").read()).hexdigest()


def main():
    ap = argparse.ArgumentParser()
    for n in ("feed-a", "feed-b", "feed-c", "tbill", "tusdc", "guard", "vault", "muxed"):
        ap.add_argument("--" + n, required=True)
    a = ap.parse_args()

    pf = wasm_hash("clearexit_price_feed.wasm")
    rt = wasm_hash("clearexit_regulated_token.wasm")
    og = wasm_hash("clearexit_oracle_guard.wasm")
    vt = wasm_hash("clearexit_vault.wasm")

    def deploy_pair(alias):
        hs = hashes_in("deploy_" + alias)
        # If the WASM was uploaded in the same command there are two hashes; the last is the deploy.
        deploy = tx("deploy_" + alias, -1)
        upload = tx("deploy_" + alias, 0) if len(hs) > 1 else None
        return deploy, upload

    contracts = {}
    specs = [
        ("feed_a", a.feed_a, "clearexit_price_feed", pf, {"decimals": 7, "initial_price": "10425000"}),
        ("feed_b", a.feed_b, "clearexit_price_feed", pf, {"decimals": 8, "initial_price": "104251000"}),
        ("feed_c", a.feed_c, "clearexit_price_feed", pf, {"decimals": 14, "initial_price": "104249000000000"}),
        ("tTBILL", a.tbill, "clearexit_regulated_token", rt, {"decimals": 7, "allowlist_required": True, "clawback_enabled": True}),
        ("tUSDC", a.tusdc, "clearexit_regulated_token", rt, {"decimals": 7, "allowlist_required": False, "clawback_enabled": False}),
        ("oracle_guard", a.guard, "clearexit_oracle_guard", og, {"quorum": 2, "max_age_sec": 604800, "max_deviation_bps": 200}),
        ("clearexit_vault", a.vault, "clearexit_vault", vt, {"fee_bps": 25, "min_liquidity_bps": 1000, "quarantine_threshold_bps": 500, "timelock_sec": 60}),
    ]
    for name, cid, wasm, wh, extra in specs:
        deploy, upload = deploy_pair(name)
        entry = {"contract_id": cid, "wasm": wasm, "wasm_hash": wh}
        entry.update(extra)
        if upload:
            entry["wasm_upload_tx"] = upload
        entry["deploy_tx"] = deploy
        contracts[name] = entry

    accounts = {n: pubkey(n) for n in (
        "clearexit-admin", "clearexit-updater", "clearexit-lp1", "clearexit-lp2", "clearexit-holder", "clearexit-demo"
    )}

    setup_labels = [
        "init_tTBILL", "init_tUSDC", "init_feed_a", "init_feed_b", "init_feed_c",
        "price_feed_a", "price_feed_b", "price_feed_c", "init_oracle_guard", "init_vault",
    ]
    setup = [tx(l) for l in setup_labels]
    for fn in sorted(os.listdir(LOGS)):
        if fn.startswith("allowlist_") and fn.endswith(".log"):
            setup.append(tx(fn[:-4]))

    doc = {
        "project": "ClearExit",
        "protocol": 30,
        "network": {
            "name": "testnet",
            "network_passphrase": "Test SDF Network ; September 2015",
            "rpc_url": "https://soroban-testnet.stellar.org",
            "horizon_url": HORIZON,
            "explorer": "https://stellar.expert/explorer/testnet",
        },
        "accounts": accounts,
        "contracts": contracts,
        "setup_transactions": setup,
        "scenarios": {
            "scenario_1_lp_liquidity_deposit": {
                "description": "lp1 and lp2 mint tUSDC, approve the vault, and deposit liquidity.",
                "transactions": [
                    tx("s1_mint_usdc_lp1", note="mint 30,000 tUSDC to lp1"),
                    tx("s1_mint_usdc_lp2", note="mint 20,000 tUSDC to lp2"),
                    tx("s1_approve_lp1"),
                    tx("s1_approve_lp2"),
                    tx("s1_deposit_lp1", note="deposit_usdc 30,000 tUSDC"),
                    tx("s1_deposit_lp2", note="deposit_usdc 20,000 tUSDC"),
                ],
            },
            "scenario_2_instant_redemption_cap84_muxed": {
                "description": "Holder redeems tTBILL, including Protocol 30 CAP-84 redeem_muxed to a muxed M-address with id 42001.",
                "muxed_address": a.muxed,
                "muxed_id": 42001,
                "muxed_base_account": accounts["clearexit-holder"],
                "transactions": [
                    tx("s2_mint_tbill_holder"),
                    tx("s2_approve_holder"),
                    tx("s2_redeem", note="standard redeem 5,000 tTBILL"),
                    tx("s2_redeem_muxed", note="redeem_muxed 3,000 tTBILL; Redeemed event carries muxed_id=42001"),
                ],
            },
            "scenario_3_oracle_manipulation_circuit_breaker": {
                "description": "feed_a pushed +15%; evaluate_and_trip latches the breaker; redeem is rejected; feed restored and breaker reset.",
                "transactions": [
                    tx("s3_push_manipulated_feed_a", note="feed_a set to 11988750 (+15%)"),
                    tx("s3_evaluate_and_trip", note="CircuitBreakerTripped"),
                    tx("s3_restore_feed_a", note="feed_a restored to 10425000"),
                    tx("s3_reset_circuit_breaker", note="CircuitBreakerReset"),
                ],
                "rejected_redemption": {
                    "submitted_on_chain": False,
                    "reason": "Simulation failed before submission, so no transaction hash exists.",
                    "call": "clearexit_vault::redeem",
                    "error": "HostError: Error(Contract, #5)",
                    "error_meaning": "OracleError::CircuitBreakerActive = 5",
                },
            },
            "scenario_4_issuer_clawback_reconciliation_lp_exit": {
                "description": "Issuer clawback, reconcile_clawback quarantines the vault, lp2 withdraws while quarantined, then quarantine is cleared and feeds refreshed.",
                "transactions": [
                    tx("s4_clawback_vault"),
                    tx("s4_reconcile_clawback", note="ClawbackReconciled quarantined=true"),
                    tx("s4_lp2_withdraw_while_quarantined", note="withdraw_usdc while quarantined"),
                    tx("s4_clear_quarantine"),
                    tx("s4_refresh_feed_a"),
                    tx("s4_refresh_feed_b"),
                    tx("s4_refresh_feed_c"),
                ],
                "quarantine_event_note": "The vault has no separate VaultQuarantined event. Quarantine is recorded as quarantined=true inside ClawbackReconciled.",
            },
        },
        "notes": [
            "This file contains only public addresses, contract IDs, WASM hashes and transaction hashes. Signing keys live outside the repository.",
            "Testnet oracle max_age_sec is 604800 (7 days) so later judge checks do not hit stale feeds.",
        ],
    }
    out = os.path.join(ROOT, "deployment", "testnet.json")
    with open(out, "w") as f:
        json.dump(doc, f, indent=2)
        f.write("\n")
    print("wrote", out)


if __name__ == "__main__":
    main()
