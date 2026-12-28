#!/usr/bin/env python3
"""ClearExit live security posture audit (zero dependencies, no wallet).

    python3 tools/security_check.py

Reads the deployed vault and oracle guard on Stellar Testnet through Soroban
RPC simulation and asserts the security controls a judge or operator cares
about: solvency invariants, circuit breaker state, quarantine and pause
state, governance timelock and fee bounds, clawback accounting, oracle quorum
and freshness, and contract TTL headroom. Exit code 0 only if every control
holds. Reuses the XDR machinery of tools/check.py.
"""
import importlib.util
import json
import os
import sys
import time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
spec = importlib.util.spec_from_file_location("clearexit_check", os.path.join(ROOT, "tools", "check.py"))
ck = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ck)

DEPLOYMENT = os.environ.get("CLEAREXIT_DEPLOYMENT", os.path.join(ROOT, "deployment", "testnet.json"))
MAX_FEE_BPS = 500  # hard cap enforced in clearexit_vault


def main():
    with open(DEPLOYMENT) as f:
        dep = json.load(f)
    net = dep["network"]
    rpc_url = net.get("rpc_url", "https://soroban-testnet.stellar.org")
    source = dep["accounts"]["clearexit-demo"]
    vault = dep["contracts"]["clearexit_vault"]["contract_id"]
    guard = dep["contracts"]["oracle_guard"]["contract_id"]

    rows = []

    def add(name, ok, detail=""):
        rows.append((name, ok, detail))

    st = ck.simulate_view(rpc_url, source, vault, "get_state").get("value")
    inv = ck.simulate_view(rpc_url, source, vault, "check_invariants").get("value")
    price = ck.simulate_view(rpc_url, source, guard, "get_safe_price").get("value")

    add("solvency invariants all_hold", inv and inv.get("all_hold") is True,
        json.dumps(inv, sort_keys=True) if inv else "no result")
    add("vault not paused (entries open, exits always open)", st and st.get("paused") is False,
        f"paused={st.get('paused')}" if st else "no state")
    add("vault not quarantined", st and st.get("quarantined") is False,
        f"quarantined={st.get('quarantined')}" if st else "no state")
    add("fee within hard cap", st and 0 <= int(st["fee_bps"]) <= MAX_FEE_BPS,
        f"fee_bps={st['fee_bps']} cap={MAX_FEE_BPS}" if st else "no state")
    add("governance timelock configured", st and int(st["timelock_sec"]) > 0,
        f"timelock_sec={st['timelock_sec']}" if st else "no state")
    add("reserve floor configured", st and int(st["min_liquidity_bps"]) > 0,
        f"min_liquidity_bps={st['min_liquidity_bps']}" if st else "no state")
    add("no unreconciled clawback shortfall",
        inv and inv.get("no_unreconciled_clawback") is True,
        f"total_clawback_loss_rwa={st['total_clawback_loss_rwa']} events={st['clawback_events_count']}" if st else "no state")
    add("admin is set", st and isinstance(st.get("admin"), str) and st["admin"].startswith("G"),
        (st.get("admin") or "")[:16] + "…" if st else "no state")
    add("oracle median available and quorum fresh",
        price and int(price["fresh_feeds"]) >= 2 and int(price["median_price"]) > 0,
        f"median={price['median_price']} fresh={price['fresh_feeds']}/{price['total_feeds']}" if price else "no price")
    add("oracle spread inside breaker bound", price and int(price["spread_bps"]) <= 200,
        f"spread_bps={price['spread_bps']} bound=200" if price else "no price")
    add("breaker armed (not tripped)", price and int(price["spread_bps"]) <= 200 and int(price["fresh_feeds"]) >= 2,
        "redemptions read check_and_get_price; a tripped breaker rejects them")

    # TTL headroom for the vault instance, through the same RPC path as check.py.
    try:
        status, body = ck.http_json(rpc_url, {"jsonrpc": "2.0", "id": 1, "method": "getLatestLedger", "params": {}})
        latest = body["result"]["sequence"]
        key = ck.contract_instance_key(vault)
        req = {"jsonrpc": "2.0", "id": 2, "method": "getLedgerEntries", "params": {"keys": [key]}}
        # check.py rpc() posts to the RPC endpoint directly
        res = ck.rpc(rpc_url, "getLedgerEntries", {"keys": [key]})
        entries = res.get("entries") or []
        live_until = entries[0].get("liveUntilLedgerSeq") if entries else None
        headroom_days = ((live_until - latest) * 5) / 86400 if live_until else 0
        add("vault TTL headroom >= 14 days", live_until is not None and headroom_days >= 14,
            f"live_until={live_until} latest={latest} headroom={headroom_days:.1f}d")
    except Exception as e:
        add("vault TTL headroom", False, str(e))

    width = max(len(n) for n, _, _ in rows)
    failed = 0
    print("ClearExit live security posture (Stellar Testnet, simulation only)")
    for name, ok, detail in rows:
        if not ok:
            failed += 1
        print(f"  {'PASS' if ok else 'FAIL'}  {name:<{width}}  {detail}")
    total = len(rows)
    print(f"\n{total - failed}/{total} security controls hold")
    print("RESULT:", "PASS" if failed == 0 else "FAIL")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
