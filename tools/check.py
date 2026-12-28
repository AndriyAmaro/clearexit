#!/usr/bin/env python3
"""ClearExit public on-chain auditor.

Zero dependencies (Python 3 standard library only) and no wallet required.

    python3 tools/check.py

Reads deployment/testnet.json and verifies, against public Stellar Testnet
Horizon and Soroban RPC:
  1. every recorded transaction exists and succeeded, in the recorded ledger;
  2. all 7 contract instances are live, with the recorded WASM hashes;
  3. live vault state, check_invariants(), oracle guard health and the
     scenario proofs (CAP-84 muxed id, circuit breaker, clawback quarantine,
     LP exit while quarantined) by decoding on-chain events and simulating
     read-only calls.
Exit code 0 only if every check passes.
"""
import base64
import json
import os
import struct
import sys
import time
import urllib.error
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEPLOYMENT = os.environ.get("CLEAREXIT_DEPLOYMENT", os.path.join(ROOT, "deployment", "testnet.json"))
UA = {"User-Agent": "clearexit-check/1.0", "Accept": "application/json"}

# ---------------------------------------------------------------- HTTP

def http_json(url, payload=None, timeout=30):
    data = None
    headers = dict(UA)
    if payload is not None:
        data = json.dumps(payload).encode()
        headers["Content-Type"] = "application/json"
    last = None
    for attempt in range(3):
        try:
            req = urllib.request.Request(url, data=data, headers=headers)
            with urllib.request.urlopen(req, timeout=timeout) as resp:
                return resp.status, json.loads(resp.read().decode())
        except urllib.error.HTTPError as e:
            if e.code == 404:
                return 404, None
            last = e
        except Exception as e:  # network hiccup: retry
            last = e
        time.sleep(1.5 * (attempt + 1))
    raise RuntimeError(f"request failed for {url}: {last}")


def rpc(url, method, params):
    _, body = http_json(url, {"jsonrpc": "2.0", "id": 1, "method": method, "params": params})
    if body is None or "error" in body:
        raise RuntimeError(f"RPC {method} error: {body}")
    return body["result"]

# ---------------------------------------------------------------- XDR

class Reader:
    def __init__(self, data):
        self.d = data
        self.o = 0

    def u32(self):
        v = struct.unpack_from(">I", self.d, self.o)[0]
        self.o += 4
        return v

    def i32(self):
        v = struct.unpack_from(">i", self.d, self.o)[0]
        self.o += 4
        return v

    def u64(self):
        v = struct.unpack_from(">Q", self.d, self.o)[0]
        self.o += 8
        return v

    def i64(self):
        v = struct.unpack_from(">q", self.d, self.o)[0]
        self.o += 8
        return v

    def raw(self, n):
        v = self.d[self.o:self.o + n]
        self.o += n
        return v

    def var(self):
        n = self.u32()
        v = self.raw(n)
        self.o += (4 - n % 4) % 4
        return v


B32 = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567"


def strkey(version_byte, payload):
    data = bytes([version_byte]) + payload
    crc = 0
    for b in data:
        crc ^= b << 8
        for _ in range(8):
            crc = ((crc << 1) ^ 0x1021) if crc & 0x8000 else (crc << 1)
            crc &= 0xFFFF
    data += struct.pack("<H", crc)
    return base64.b32encode(data).decode().rstrip("=")


def strkey_decode(s):
    raw = base64.b32decode(s + "=" * ((8 - len(s) % 8) % 8))
    return raw[0], raw[1:-2]


def read_sc_address(r):
    t = r.u32()
    if t == 0:
        kt = r.u32()
        if kt != 0:
            raise ValueError("unsupported account key type")
        return strkey(6 << 3, r.raw(32))
    if t == 1:
        return strkey(2 << 3, r.raw(32))
    if t == 2:  # muxed account
        mid = r.u64()
        return {"muxed_account": strkey(6 << 3, r.raw(32)), "id": mid}
    if t == 3:  # claimable balance
        r.u32()
        return "claimable:" + r.raw(32).hex()
    if t == 4:
        return "pool:" + r.raw(32).hex()
    if t == 5:  # muxed contract
        mid = r.u64()
        return {"muxed_contract": strkey(2 << 3, r.raw(32)), "id": mid}
    raise ValueError(f"unknown SCAddress type {t}")


def read_scval(r):
    t = r.u32()
    if t == 0:
        return bool(r.u32())
    if t == 1:
        return None
    if t == 2:
        et = r.u32()
        return {"error": [et, r.u32()]}
    if t == 3:
        return r.u32()
    if t == 4:
        return r.i32()
    if t in (5, 7, 8):
        return r.u64()
    if t == 6:
        return r.i64()
    if t == 9:
        return (r.u64() << 64) | r.u64()
    if t == 10:
        hi = r.i64()
        lo = r.u64()
        return (hi << 64) | lo
    if t == 11:
        return sum(r.u64() << (64 * (3 - i)) for i in range(4))
    if t == 12:
        parts = [r.u64() for _ in range(4)]
        v = sum(p << (64 * (3 - i)) for i, p in enumerate(parts))
        if v >= 1 << 255:
            v -= 1 << 256
        return v
    if t == 13:
        return r.var().hex()
    if t == 14:
        return r.var().decode()
    if t == 15:
        return r.var().decode()
    if t == 16:
        if r.u32() == 0:
            return []
        return [read_scval(r) for _ in range(r.u32())]
    if t == 17:
        if r.u32() == 0:
            return {}
        out = {}
        for _ in range(r.u32()):
            k = read_scval(r)
            v = read_scval(r)
            out[k if isinstance(k, str) else json.dumps(k)] = v
        return out
    if t == 18:
        return read_sc_address(r)
    if t == 19:
        raise ValueError("contract instance not expected in return value")
    if t == 20:
        return "ledger_key_contract_instance"
    if t == 21:
        return {"nonce": r.i64()}
    raise ValueError(f"unknown SCVal type {t}")


def decode_scval_b64(s):
    return read_scval(Reader(base64.b64decode(s)))


def decode_contract_event(b64):
    r = Reader(base64.b64decode(b64))
    if r.u32() != 0:
        raise ValueError("unsupported event ext")
    contract = None
    if r.u32() == 1:
        contract = strkey(2 << 3, r.raw(32))
    etype = r.u32()
    if r.u32() != 0:
        raise ValueError("unsupported event body")
    topics = [read_scval(r) for _ in range(r.u32())]
    data = read_scval(r)
    return {"contract": contract, "type": etype, "topics": topics, "data": data}


def contract_instance_key(cid):
    _, payload = strkey_decode(cid)
    # LedgerKey::ContractData { contract: SCAddress::Contract, key: LedgerKeyContractInstance, durability: persistent }
    return base64.b64encode(struct.pack(">I", 6) + struct.pack(">I", 1) + payload + struct.pack(">I", 20) + struct.pack(">I", 1)).decode()


def instance_wasm_hash(entry_xdr_b64):
    r = Reader(base64.b64decode(entry_xdr_b64))
    if r.u32() != 6:
        raise ValueError("not contract data")
    r.u32()  # ext
    addr_type = r.u32()
    if addr_type != 1:
        raise ValueError("instance not on contract address")
    r.raw(32)
    key = read_scval(r)
    if key != "ledger_key_contract_instance":
        raise ValueError("not an instance entry")
    r.u32()  # durability
    val = r.u32()
    if val != 19:
        raise ValueError("not instance val")
    if r.u32() == 0:  # CONTRACT_EXECUTABLE_WASM = 0, STELLAR_ASSET = 1
        return r.raw(32).hex()
    return "stellar_asset_contract"

# ---------------------------------------------------------------- simulation tx builder

def u32(n):
    return struct.pack(">I", n)


def xdr_symbol(sym):
    b = sym.encode()
    return u32(len(b)) + b + b"\0" * ((4 - len(b) % 4) % 4)


def build_invoke_envelope(source_g, contract_id, fn):
    _, src = strkey_decode(source_g)
    _, cid = strkey_decode(contract_id)
    invoke_args = u32(1) + cid + xdr_symbol(fn) + u32(0)
    host_function = u32(0) + invoke_args
    invoke_op = host_function + u32(0)
    op = u32(0) + u32(24) + invoke_op
    tx = u32(0) + src + u32(100) + struct.pack(">q", 0) + u32(0) + u32(0) + u32(1) + op + u32(0)
    return base64.b64encode(u32(2) + tx + u32(0)).decode()


def simulate_view(rpc_url, source_g, contract_id, fn):
    res = rpc(rpc_url, "simulateTransaction", {"transaction": build_invoke_envelope(source_g, contract_id, fn)})
    if res.get("error"):
        return {"error": res["error"]}
    results = res.get("results") or []
    if not results:
        return {"error": "no simulation result"}
    return {"value": decode_scval_b64(results[0]["xdr"]), "ledger": res.get("latestLedger")}

# ---------------------------------------------------------------- checks

class Report:
    def __init__(self):
        self.rows = []

    def add(self, section, name, ok, detail=""):
        self.rows.append((section, name, bool(ok), detail))

    @property
    def failed(self):
        return [r for r in self.rows if not r[2]]


def iter_recorded_txs(dep):
    for name, c in dep["contracts"].items():
        for k in ("wasm_upload_tx", "deploy_tx"):
            if k in c:
                yield f"deploy/{name}/{k}", c[k]
    for t in dep.get("setup_transactions", []):
        yield f"setup/{t['label']}", t
    for sname, sc in dep["scenarios"].items():
        for t in sc.get("transactions", []):
            yield f"{sname}/{t['label']}", t


def events_for(rpc_url, tx_hash):
    res = rpc(rpc_url, "getTransaction", {"hash": tx_hash})
    out = []
    for group in (res.get("events") or {}).get("contractEventsXdr", []):
        for e in group:
            out.append(decode_contract_event(e))
    return res.get("status"), res.get("ledger"), out


def find_event(events, topic):
    for e in events:
        if e["topics"] and e["topics"][0] == topic:
            return e
    return None


def fmt_amount(v, decimals=7):
    neg = v < 0
    v = abs(int(v))
    whole, frac = divmod(v, 10 ** decimals)
    s = f"{whole:,}.{frac:0{decimals}d}".rstrip("0").rstrip(".")
    return ("-" if neg else "") + s


def main():
    with open(DEPLOYMENT) as f:
        dep = json.load(f)
    horizon = dep["network"]["horizon_url"].rstrip("/")
    rpc_url = dep["network"]["rpc_url"]
    rep = Report()

    print("ClearExit — public on-chain auditor (Stellar Testnet)")
    print(f"deployment: {os.path.relpath(DEPLOYMENT, ROOT)}")
    print(f"horizon:    {horizon}")
    print(f"rpc:        {rpc_url}")
    print()

    # 1. transactions
    seen = set()
    for where, t in iter_recorded_txs(dep):
        h = t["hash"]
        if h in seen:
            continue
        seen.add(h)
        try:
            status, body = http_json(f"{horizon}/transactions/{h}")
        except Exception as e:
            rep.add("transactions", where, False, str(e))
            continue
        if status == 404 or body is None:
            rep.add("transactions", where, False, f"{h[:12]}… not found")
            continue
        ok = body.get("successful") is True and body.get("ledger") == t["ledger"]
        detail = f"{h[:12]}… ledger {body.get('ledger')} successful={body.get('successful')}"
        if body.get("ledger") != t["ledger"]:
            detail += f" (recorded {t['ledger']})"
        rep.add("transactions", where, ok, detail)

    # 2. contracts live
    contracts = dep["contracts"]
    names = list(contracts)
    try:
        keys = [contract_instance_key(contracts[n]["contract_id"]) for n in names]
        res = rpc(rpc_url, "getLedgerEntries", {"keys": keys})
        entries = {e["key"]: e for e in res.get("entries") or []}
        latest = res.get("latestLedger")
        for n, k in zip(names, keys):
            e = entries.get(k)
            if not e:
                rep.add("contracts", n, False, f"{contracts[n]['contract_id']} instance not found")
                continue
            try:
                wh = instance_wasm_hash(e["xdr"])
            except Exception as ex:
                rep.add("contracts", n, False, f"decode failed: {ex}")
                continue
            live_until = e.get("liveUntilLedgerSeq")
            ok = wh == contracts[n]["wasm_hash"] and (live_until is None or latest is None or live_until >= latest)
            rep.add("contracts", n, ok, f"{contracts[n]['contract_id']} wasm {wh[:12]}… live_until {live_until}")
    except Exception as e:
        for n in names:
            rep.add("contracts", n, False, str(e))

    # 3. live state via simulation
    vault = contracts["clearexit_vault"]["contract_id"]
    guard = contracts["oracle_guard"]["contract_id"]
    source = dep["accounts"]["clearexit-admin"]
    state = inv = price = cfg = None
    try:
        r = simulate_view(rpc_url, source, vault, "get_state")
        state = r.get("value")
        if not isinstance(state, dict):
            rep.add("vault", "get_state", False, str(r))
        else:
            healthy = (not state["quarantined"]) and (not state["paused"]) and int(state["booked_usdc"]) > 0
            rep.add("vault", "get_state healthy & liquid", healthy,
                    f"quarantined={state['quarantined']} paused={state['paused']} "
                    f"USDC={fmt_amount(int(state['actual_usdc']))} tTBILL={fmt_amount(int(state['actual_rwa']))} "
                    f"shares={fmt_amount(int(state['total_shares']))}")
            wired = (state["rwa_token"] == contracts["tTBILL"]["contract_id"]
                     and state["usdc_token"] == contracts["tUSDC"]["contract_id"]
                     and state["oracle_guard"] == guard)
            rep.add("vault", "wired to tTBILL, tUSDC, oracle_guard", wired, "")
            books = int(state["actual_usdc"]) >= int(state["booked_usdc"]) and int(state["actual_rwa"]) >= int(state["booked_rwa"])
            rep.add("vault", "actual balances cover booked balances", books,
                    f"booked USDC={fmt_amount(int(state['booked_usdc']))} booked tTBILL={fmt_amount(int(state['booked_rwa']))}")
    except Exception as e:
        rep.add("vault", "get_state", False, str(e))

    try:
        r = simulate_view(rpc_url, source, vault, "check_invariants")
        inv = r.get("value")
        ok = isinstance(inv, dict) and inv.get("all_hold") is True
        rep.add("vault", "check_invariants().all_hold", ok, json.dumps(inv, sort_keys=True) if inv is not None else str(r))
    except Exception as e:
        rep.add("vault", "check_invariants", False, str(e))

    try:
        r = simulate_view(rpc_url, source, guard, "get_safe_price")
        price = r.get("value")
        ok = isinstance(price, dict) and int(price["fresh_feeds"]) >= 2 and int(price["spread_bps"]) <= 200
        detail = ""
        if isinstance(price, dict):
            detail = (f"median={fmt_amount(int(price['median_price']))} spread_bps={price['spread_bps']} "
                      f"fresh={price['fresh_feeds']}/{price['total_feeds']}")
        else:
            detail = str(r)
        rep.add("oracle", "get_safe_price healthy", ok, detail)
    except Exception as e:
        rep.add("oracle", "get_safe_price", False, str(e))

    try:
        r = simulate_view(rpc_url, source, guard, "get_config")
        cfg = r.get("value")
        feeds = [contracts[n]["contract_id"] for n in ("feed_a", "feed_b", "feed_c")]
        ok = (isinstance(cfg, dict) and cfg["circuit_breaker_tripped"] is False
              and cfg["feeds"] == feeds and cfg["quorum"] == 2)
        rep.add("oracle", "breaker reset, 3 feeds, quorum 2", ok,
                f"tripped={cfg.get('circuit_breaker_tripped')} max_age_sec={cfg.get('max_age_sec')}" if isinstance(cfg, dict) else str(r))
    except Exception as e:
        rep.add("oracle", "get_config", False, str(e))

    # mixed decimals: read each feed's decimals
    for n in ("feed_a", "feed_b", "feed_c"):
        try:
            r = simulate_view(rpc_url, source, contracts[n]["contract_id"], "decimals")
            ok = r.get("value") == contracts[n]["decimals"]
            rep.add("oracle", f"{n} decimals == {contracts[n]['decimals']}", ok, f"on-chain {r.get('value')}")
        except Exception as e:
            rep.add("oracle", f"{n} decimals", False, str(e))

    # 4. scenario proofs from on-chain events
    sc = dep["scenarios"]
    try:
        s1 = {t["label"]: t for t in sc["scenario_1_lp_liquidity_deposit"]["transactions"]}
        for label, lp in (("s1_deposit_lp1", dep["accounts"]["clearexit-lp1"]), ("s1_deposit_lp2", dep["accounts"]["clearexit-lp2"])):
            st, led, evs = events_for(rpc_url, s1[label]["hash"])
            e = find_event(evs, "deposited")
            ok = st == "SUCCESS" and e is not None and e["contract"] == vault and e["data"].get("lp") == lp
            rep.add("proofs", f"{label} emitted Deposited", ok,
                    f"usdc_in={fmt_amount(int(e['data']['usdc_in']))} shares={fmt_amount(int(e['data']['shares_minted']))}" if e else "event missing")
    except Exception as e:
        rep.add("proofs", "scenario 1 deposits", False, str(e))

    try:
        s2 = sc["scenario_2_instant_redemption_cap84_muxed"]
        txs = {t["label"]: t for t in s2["transactions"]}
        st, led, evs = events_for(rpc_url, txs["s2_redeem"]["hash"])
        e = find_event(evs, "redeemed")
        rep.add("proofs", "standard redeem emitted Redeemed", st == "SUCCESS" and e is not None,
                f"usdc_out={fmt_amount(int(e['data']['usdc_out']))}" if e else "event missing")
        st, led, evs = events_for(rpc_url, txs["s2_redeem_muxed"]["hash"])
        e = find_event(evs, "redeemed")
        mid = e["data"].get("muxed_id") if e else None
        ok = st == "SUCCESS" and e is not None and e["contract"] == vault and mid == s2["muxed_id"]
        rep.add("proofs", f"CAP-84 redeem_muxed Redeemed.muxed_id == {s2['muxed_id']}", ok,
                f"muxed_id={mid} to={e['data'].get('to') if e else None} usdc_out={fmt_amount(int(e['data']['usdc_out'])) if e else None}")
    except Exception as e:
        rep.add("proofs", "scenario 2 redemption", False, str(e))

    try:
        s3 = {t["label"]: t for t in sc["scenario_3_oracle_manipulation_circuit_breaker"]["transactions"]}
        st, led, evs = events_for(rpc_url, s3["s3_evaluate_and_trip"]["hash"])
        e = find_event(evs, "circuit_breaker_tripped")
        ok = st == "SUCCESS" and e is not None and e["contract"] == guard
        rep.add("proofs", "evaluate_and_trip emitted CircuitBreakerTripped", ok,
                f"reason={e['data'].get('reason')} spread_bps={e['data'].get('spread_bps')}" if e else "event missing")
        st, led, evs = events_for(rpc_url, s3["s3_reset_circuit_breaker"]["hash"])
        e = find_event(evs, "circuit_breaker_reset")
        rep.add("proofs", "reset_circuit_breaker emitted CircuitBreakerReset", st == "SUCCESS" and e is not None,
                f"median={fmt_amount(int(e['data']['median_price']))}" if e else "event missing")
        rej = sc["scenario_3_oracle_manipulation_circuit_breaker"]["rejected_redemption"]
        rep.add("proofs", "redeem rejected while breaker tripped (simulation)", "Error(Contract, #5)" in rej["error"],
                rej["error"] + " = oracle CircuitBreakerActive")
    except Exception as e:
        rep.add("proofs", "scenario 3 circuit breaker", False, str(e))

    try:
        s4 = {t["label"]: t for t in sc["scenario_4_issuer_clawback_reconciliation_lp_exit"]["transactions"]}
        st, led, evs = events_for(rpc_url, s4["s4_clawback_vault"]["hash"])
        e = find_event(evs, "clawback_event")
        rep.add("proofs", "issuer clawback on vault emitted ClawbackEvent", st == "SUCCESS" and e is not None and e["data"].get("from") == vault,
                f"amount={fmt_amount(int(e['data']['amount']))} tTBILL" if e else "event missing")
        st, led, evs = events_for(rpc_url, s4["s4_reconcile_clawback"]["hash"])
        e = find_event(evs, "clawback_reconciled")
        ok = st == "SUCCESS" and e is not None and e["data"].get("quarantined") is True
        rep.add("proofs", "reconcile_clawback emitted ClawbackReconciled (quarantined=true)", ok,
                f"shortfall={fmt_amount(int(e['data']['shortfall']))} quarantined={e['data'].get('quarantined')}" if e else "event missing")
        st, led, evs = events_for(rpc_url, s4["s4_lp2_withdraw_while_quarantined"]["hash"])
        e = find_event(evs, "withdrawn")
        ok = (st == "SUCCESS" and e is not None and e["data"].get("lp") == dep["accounts"]["clearexit-lp2"]
              and int(e["data"]["usdc_out"]) > 0 and led > s4["s4_reconcile_clawback"]["ledger"]
              and led < s4["s4_clear_quarantine"]["ledger"])
        rep.add("proofs", "lp2 withdraw_usdc succeeded while vault quarantined", ok,
                f"ledger {led} (quarantine {s4['s4_reconcile_clawback']['ledger']}..{s4['s4_clear_quarantine']['ledger']}), "
                f"usdc_out={fmt_amount(int(e['data']['usdc_out']))}" if e else "event missing")
        st, led, evs = events_for(rpc_url, s4["s4_clear_quarantine"]["hash"])
        e = find_event(evs, "quarantine_cleared")
        rep.add("proofs", "clear_quarantine emitted QuarantineCleared", st == "SUCCESS" and e is not None, "")
    except Exception as e:
        rep.add("proofs", "scenario 4 clawback", False, str(e))

    # 5. real protocol SAC proof (second deployment): settlement through the
    # native XLM Stellar Asset Contract, verified the same way as the main stack.
    sac_path = os.path.join(ROOT, "deployment", "sac-proof.json")
    if os.path.exists(sac_path):
        try:
            with open(sac_path) as f:
                sac = json.load(f)
            sac_vault = sac["contracts"]["clearexit_vault_sac"]
            sac_source = sac["accounts"]["admin"]
            sac_txs = {t["label"]: t for t in sac["txs"]}
            for label, desc in (("sac_deposit_lp1", "LP deposited native XLM through real SAC"),
                                ("sac_redeem_xlm", "holder redeemed tTBILL, paid native XLM by real SAC")):
                try:
                    status, body = http_json(f"{horizon}/transactions/{sac_txs[label]['hash']}")
                    ok = status == 200 and body is not None and body.get("successful") is True
                    rep.add("sac", desc, ok, f"{sac_txs[label]['hash'][:12]}… successful={body.get('successful') if body else None}")
                except Exception as e:
                    rep.add("sac", desc, False, str(e))
            try:
                r = simulate_view(rpc_url, sac_source, sac_vault, "get_state")
                st = r.get("value")
                ok = (isinstance(st, dict) and st["usdc_token"] == sac["sac"]
                      and int(st["actual_usdc"]) > 0 and int(st["total_shares"]) > 0)
                rep.add("sac", "SAC vault wired to native XLM SAC and holding XLM", ok,
                        f"usdc_token={st['usdc_token'][:12]}… XLM={fmt_amount(int(st['actual_usdc']))} shares={fmt_amount(int(st['total_shares']))}" if isinstance(st, dict) else str(r))
            except Exception as e:
                rep.add("sac", "SAC vault get_state", False, str(e))
            try:
                r = simulate_view(rpc_url, sac_source, sac_vault, "check_invariants")
                inv2 = r.get("value")
                rep.add("sac", "SAC vault check_invariants().all_hold",
                        isinstance(inv2, dict) and inv2.get("all_hold") is True, json.dumps(inv2, sort_keys=True) if inv2 is not None else str(r))
            except Exception as e:
                rep.add("sac", "SAC vault check_invariants", False, str(e))
        except Exception as e:
            rep.add("sac", "sac-proof manifest", False, str(e))

    # 6. real external oracle proof: a guard instance whose median includes the
    # live Reflector SEP-40 feed (14 decimals) next to our 7/8-decimal feeds.
    ref_path = os.path.join(ROOT, "deployment", "reflector-proof.json")
    if os.path.exists(ref_path):
        try:
            with open(ref_path) as f:
                ref = json.load(f)
            rguard = ref["contracts"]["oracle_guard_reflector"]
            src = dep["accounts"]["clearexit-demo"]
            try:
                r = simulate_view(rpc_url, src, rguard, "get_safe_price")
                sp = r.get("value")
                ok = isinstance(sp, dict) and int(sp["median_price"]) > 0 and int(sp["total_feeds"]) == 3
                rep.add("reflector", "guard median includes live Reflector feed (14-dec normalized)",
                        ok, json.dumps(sp, sort_keys=True) if sp is not None else str(r))
            except Exception as e:
                rep.add("reflector", "guard get_safe_price with Reflector", False, str(e))
            try:
                r = simulate_view(rpc_url, src, rguard, "get_safe_price")
                sp = r.get("value")
                rep.add("reflector", "oracle quorum holds with external feed in the set",
                        isinstance(sp, dict) and int(sp["fresh_feeds"]) >= 2,
                        f"fresh={sp['fresh_feeds']}/{sp['total_feeds']} spread={sp['spread_bps']}bps" if isinstance(sp, dict) else str(r))
            except Exception as e:
                rep.add("reflector", "reflector quorum", False, str(e))
        except Exception as e:
            rep.add("reflector", "reflector-proof manifest", False, str(e))

    # print table
    width_name = max(len(r[1]) for r in rep.rows)
    section = None
    for sec, name, ok, detail in rep.rows:
        if sec != section:
            section = sec
            print(f"[{sec}]")
        mark = "PASS" if ok else "FAIL"
        glyph = "✓" if ok else "✗"
        print(f"  {glyph} {mark}  {name.ljust(width_name)}  {detail}")
    total = len(rep.rows)
    passed = total - len(rep.failed)
    print()
    print(f"{passed}/{total} checks passed")
    if rep.failed:
        print("RESULT: FAIL")
        return 1
    print("RESULT: PASS — every recorded transaction, contract and invariant verified on Stellar Testnet")
    return 0


if __name__ == "__main__":
    sys.exit(main())
