#!/usr/bin/env python3
"""ClearExit on-chain auditor: Python 3 standard library only, no wallet, no keys.

    python3 tools/check.py                    audit the live deployment
    python3 tools/check.py --wasm DIR         also check that DIR holds the deployed WASMs
    python3 tools/check.py --mainnet          audit the small vault on Stellar mainnet instead

Reads the three files in deployment/ and trusts nothing in them:
  1. every recorded transaction is on the ledger and succeeded;
  2. its recorded events are the real ones: Horizon keeps sha256(return value + events) in the
     transaction result for good, while RPC forgets events after 7 days;
  3. those events, replayed, rebuild the vault's books to the last unit;
  4. every contract is live, wired as documented, and runs the recorded WASM, or is the network's
     own asset contract over an asset whose issuer can really freeze and claw back;
  5. the live vault is solvent and the live oracle prices it, on both stacks;
  6. a loan on Blend's own bytes was liquidated through the vault, by an account that may not hold
     the collateral, in one transaction.
Exit code 0 only if every check passes.
"""
import base64
import hashlib
import json
import os
import struct
import sys
import time
import urllib.error
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEPLOYMENT = os.environ.get("CLEAREXIT_DEPLOYMENT", os.path.join(ROOT, "deployment", "testnet.json"))
BLEND = os.path.join(ROOT, "deployment", "blend.json")
REPO = os.path.join(ROOT, "deployment", "repo.json")
MAINNET = os.path.join(ROOT, "deployment", "mainnet.json")
# On mainnet nothing is ours but the vault and its guard. Issuers: circle.com and etherfuse.com, stellar.toml.
USDC = "CCW67TSZV3SSS2HXMBQ5JFGCKJNXKZM7UQUWUZPUTHXSTZLEO7SJMI75"
USTRY = "CBLV4ATSIWU67CFSQU2NVRKINQIKUZ2ODSZBUJTJ43VJVRSBTZYOPNUR"
REDSTONE = "CBMGLKUQZVSAIL5CPDDAWSUY7MAKXISHMOZEVLMBUWBMFGHRJSR4WYRF"
REFLECTOR = "CALI2BYU2JE6WVRUFYTS6MSBNEHGJ35P4AVCZYF3B6QOE3QKOB2PLE6M"
# The WASM hashes Blend publishes: github.com/blend-capital/blend-utils, testnet.contracts.json
BLEND_HASHES = {
    "comet": "8abc28913035c07411ed5d134e6bfeab4723d97ddd4d1a22a0605d35c94d1a36",
    "pool_factory": "31328050548831f63d2b72e37bcfd0bb7371b7907135755dbe09ed434d755ca9",
    "backstop": "c1f4502a757e25c611f5a159bc1ab0eef64085adac6c68123dca66e87faffbc2",
    "pool": "a41fc53d6753b6c04eb15b021c55052366a4c8e0e21bc72700f461264ec1350e",
}
SAC = "stellar_asset_contract"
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
    for attempt in range(4):
        _, body = http_json(url, {"jsonrpc": "2.0", "id": 1, "method": method, "params": params})
        # The public RPC answers "preflight queue full; retry later" when it is busy.
        result = (body or {}).get("result")
        if result and "retry later" not in str(result.get("error")):
            return result
        time.sleep(1.5 * (attempt + 1))
    raise RuntimeError(f"RPC {method} error: {body}")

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


def read_contract_event(r):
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


def result_hash(result_xdr):
    """sha256(return value + events) of a successful single-operation contract transaction."""
    r = Reader(base64.b64decode(result_xdr))
    r.i64()  # fee charged
    if [r.u32() for _ in range(5)] != [0, 1, 0, 24, 0]:
        raise ValueError("not one successful contract invocation")
    return r.raw(32).hex()


def preimage_events(raw):
    r = Reader(raw)
    read_scval(r)  # return value
    return [read_contract_event(r) for _ in range(r.u32())]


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

# ---------------------------------------------------------------- read-only calls

def u32(n):
    return struct.pack(">I", n)


def xdr_symbol(sym):
    b = sym.encode()
    return u32(len(b)) + b + b"\0" * ((4 - len(b) % 4) % 4)


def arg_other(symbol):
    """SEP-40 Asset::Other(symbol)."""
    return u32(16) + u32(1) + u32(2) + u32(15) + xdr_symbol("Other") + u32(15) + xdr_symbol(symbol)


def arg_i128(v):
    return u32(10) + struct.pack(">qQ", v >> 64, v & (2 ** 64 - 1))


def build_invoke_envelope(source_g, contract_id, fn, args):
    _, src = strkey_decode(source_g)
    _, cid = strkey_decode(contract_id)
    invoke_op = u32(0) + u32(1) + cid + xdr_symbol(fn) + u32(len(args)) + b"".join(args) + u32(0)
    op = u32(0) + u32(24) + invoke_op
    tx = u32(0) + src + u32(100) + struct.pack(">q", 0) + u32(0) + u32(0) + u32(1) + op + u32(0)
    return base64.b64encode(u32(2) + tx + u32(0)).decode()


class ContractRefusal(Exception):
    pass


class Audit:
    def __init__(self, dep):
        self.dep = dep
        self.rpc_url = dep["network"]["rpc_url"]
        self.horizon = dep["network"]["horizon_url"].rstrip("/")
        self.ids = {n: c["contract_id"] for n, c in dep["contracts"].items()}
        self.accounts = {n.replace("clearexit-", ""): g for n, g in dep["accounts"].items()}
        self.source = self.accounts["demo"]
        self.events = {}  # label -> events, only once proven against the ledger
        self.ledgers = {}
        self.passed = self.failed = 0

    def section(self, title):
        print(f"\n[{title}]")

    def check(self, name, fn):
        """fn returns the evidence to print, or raises."""
        try:
            detail, ok = fn(), True
        except Exception as e:
            detail, ok = f"{type(e).__name__}: {e}", False
        self.passed += ok
        self.failed += not ok
        print(f"  {'PASS' if ok else 'FAIL'}  {name:<62} {detail or ''}")

    def call(self, contract, fn, *args):
        res = rpc(self.rpc_url, "simulateTransaction",
                  {"transaction": build_invoke_envelope(self.source, contract, fn, args)})
        if res.get("error"):
            raise ContractRefusal(res["error"].split("\n")[0])
        return decode_scval_b64(res["results"][0]["xdr"])

    def event(self, label, contract, topic):
        return self.raw_event(label, contract, topic)["data"]

    def raw_event(self, label, contract, topic):
        for e in self.events[label]:
            if e["contract"] == contract and e["topics"][0] == topic:
                return e
        raise AssertionError(f"no {topic} event in {label}")


def expect(condition, message):
    if not condition:
        raise AssertionError(message)


def amount(v, decimals=7):
    whole, frac = divmod(abs(int(v)), 10 ** decimals)
    s = f"{whole:,}.{frac:0{decimals}d}".rstrip("0").rstrip(".")
    return ("-" if v < 0 else "") + s


def recorded_txs(dep):
    seen = set()
    # An asset contract is part of the network: it has a deployment, but no WASM to upload.
    groups = [[c["wasm_upload_tx"], c["deploy_tx"]] if "wasm" in c else [c["deploy_tx"]]
              for c in dep["contracts"].values()]
    groups += [dep["setup_transactions"]] + [s["transactions"] for s in dep["scenarios"].values()]
    for t in (t for g in groups for t in g):
        if t["hash"] not in seen:
            seen.add(t["hash"])
            yield t

# ---------------------------------------------------------------- checks

def audit_transactions(a, dep, what):
    a.section(f"{what}: on the ledger, successful, and their recorded events are the real ones")

    def verify(t):
        status, body = http_json(f"{a.horizon}/transactions/{t['hash']}")
        expect(status == 200 and body, "not on the ledger (Testnet may have been reset)")
        expect(body["successful"] is True and body["ledger"] == t["ledger"], "failed or in another ledger")
        raw = base64.b64decode(t["preimage"])
        expect(hashlib.sha256(raw).hexdigest() == result_hash(body["result_xdr"]), "recorded events are not the ledger's")
        a.events[t["label"]] = preimage_events(raw)
        a.ledgers[t["label"]] = t["ledger"]
        return f"{t['hash'][:12]} ledger {t['ledger']}"

    for t in recorded_txs(dep):
        a.check(t["label"], lambda t=t: verify(t))


def storage_days(entry, res):
    days = (entry["liveUntilLedgerSeq"] - res["latestLedger"]) * 5 / 86400
    expect(days > 0, "archived")
    return days


def audit_contracts(a, wasm_dir):
    a.section("contracts: live, and running the recorded WASM")
    names = list(a.ids)
    keys = [contract_instance_key(a.ids[n]) for n in names]
    keys.append(contract_instance_key(a.dep["external"]["native_xlm_sac"]))
    res = rpc(a.rpc_url, "getLedgerEntries", {"keys": keys})
    entries = {e["key"]: e for e in res.get("entries") or []}

    def live(key, expected):
        e = entries.get(key)
        expect(e, "instance not found")
        got = instance_wasm_hash(e["xdr"])
        expect(got == expected, f"runs {got}")
        return f"{got[:12]} storage paid for {storage_days(e, res):.0f} more days"

    for n, k in zip(names, keys):
        a.check(n, lambda n=n, k=k: live(k, SAC if n in ("tTBILL", "tUSDC") else a.dep["contracts"][n]["wasm_hash"]))
    a.check("native XLM token is the protocol's own Stellar Asset Contract",
            lambda: live(keys[-1], SAC))

    def regulated():
        code, issuer = a.dep["contracts"]["tTBILL"]["asset"].split(":")
        expect(a.call(a.ids["tTBILL"], "name") == f"{code}:{issuer}", "contract of another asset")
        expect(a.call(a.ids["tTBILL"], "admin") == a.ids["test_issuer"], "another administrator")
        status, account = http_json(f"{a.horizon}/accounts/{issuer}")
        expect(status == 200, "no issuer account")
        needed = ("auth_required", "auth_revocable", "auth_clawback_enabled")
        expect(all(account["flags"][f] is True for f in needed), json.dumps(account["flags"]))
        return " ".join(needed)

    a.check("tTBILL is a classic asset its issuer can freeze and claw back", regulated)

    def same_bytes(wasm, expected):
        with open(os.path.join(wasm_dir, f"{wasm}.wasm"), "rb") as f:
            got = hashlib.sha256(f.read()).hexdigest()
        expect(got == expected, f"this build is {got}, deployed is {expected}")
        return got[:12]

    if wasm_dir:
        for wasm, h in {c["wasm"]: c["wasm_hash"] for c in a.dep["contracts"].values() if "wasm" in c}.items():
            a.check(f"{wasm} built from this source is what is deployed", lambda w=wasm, h=h: same_bytes(w, h))


def audit_vault(a, name, rwa, guard, symbol):
    vault = a.ids[name]
    state = {}

    def healthy():
        state.update(a.call(vault, "get_state"))
        expect(not state["quarantined"] and not state["paused"], "quarantined or paused")
        expect(state["booked_usdc"] > 0 and state["total_shares"] > 0, "empty")
        return (f"{amount(state['actual_usdc'])} tUSDC, {amount(state['actual_rwa'])} {symbol}, "
                f"{amount(state['total_shares'])} shares")

    def wired():
        got = (state["rwa_token"], state["usdc_token"], state["oracle_guard"])
        expect(got == (rwa, a.ids["tUSDC"], a.ids[guard]), f"wired to {got}")

    def covered():
        expect(state["actual_usdc"] >= state["booked_usdc"] + state["desk_pot"], "USDC shortfall")
        expect(state["actual_rwa"] >= state["booked_rwa"] + state["escrow_rwa"], "RWA shortfall")
        return f"{amount(state['escrow_rwa'])} {symbol} set aside for exited LPs"

    def invariants():
        inv = a.call(vault, "check_invariants")
        expect(inv["all_hold"] is True, json.dumps(inv))
        return " ".join(k for k in inv if k != "all_hold")

    def liquidity():
        now = a.call(vault, "get_liquidity")
        base = state["fee_bps"] * 100
        expect((now["fee_min_ppm"], now["fee_max_ppm"]) == (base // 2, min(base * 4, 50_000)), "other limits")
        expect(now["fee_min_ppm"] <= now["fee_ppm"] <= now["fee_max_ppm"], "fee outside its limits")
        expect(abs(now["desk_reward_ppm"] - now["fee_ppm"] / 2) <= 1, "the desk is not offered half")
        way = "climbing" if now["imbalance_bps"] > 0 else "falling" if now["imbalance_bps"] < 0 else "steady"
        return (f"{now['fee_ppm'] / 10_000:.4f}% and {way}, between {base / 20_000:g}% and "
                f"{now['fee_max_ppm'] / 10_000:g}%, {amount(now['desk_pot'])} tUSDC waiting for desks")

    a.check(f"{name}: open and funded", healthy)
    a.check(f"{name}: wired to the documented tokens and guard", wired)
    a.check(f"{name}: balances cover the books and every claim", covered)
    a.check(f"{name}: check_invariants().all_hold", invariants)
    a.check(f"{name}: the learned fee is inside its limits", liquidity)


def audit_live_state(a):
    a.section("live state: main stack")
    audit_vault(a, "clearexit_vault", a.ids["tTBILL"], "oracle_guard", "tTBILL")
    guard = a.ids["oracle_guard"]

    def config():
        cfg = a.call(guard, "get_config")
        expect(cfg["feeds"] == [a.ids[f] for f in ("feed_a", "feed_b", "feed_c")], "other feeds")
        expect(cfg["quorum"] == 2 and not cfg["circuit_breaker_tripped"], "wrong quorum or tripped")
        expect(cfg["max_deviation_bps"] == 200 and cfg["max_daily_move_bps"] == 50, "other price limits")
        return (f"quorum 2 of 3, max spread {cfg['max_deviation_bps']} bps, max age {cfg['max_age_sec']} s, "
                f"max move {cfg['max_daily_move_bps']} bps a day")

    def price():
        p = a.call(guard, "get_safe_price")
        expect(p["fresh_feeds"] >= 2 and p["spread_bps"] <= 200, json.dumps(p))
        return f"{amount(p['median_price'])} tUSDC, {p['fresh_feeds']}/{p['total_feeds']} fresh, spread {p['spread_bps']} bps"

    def nav(feed):
        n = a.call(a.ids[feed], "attestation", arg_other("tTBILL"))
        p = a.call(a.ids[feed], "lastprice", arg_other("tTBILL"))
        d = a.call(a.ids[feed], "decimals")
        expect(d == a.dep["contracts"][feed]["decimals"], f"{d} decimals")
        elapsed = p["timestamp"] - n["as_of"]
        expect(elapsed >= 0 and p["price"] == n["nav"] + n["nav"] * n["yield_bps"] * elapsed // (10_000 * 31_536_000),
               f"price {p['price']} is not the attested NAV plus its yield")
        left = (n["valid_until"] - time.time()) / 86400
        expect(left > 0, "attestation expired: the vault refuses to price on it")
        return f"{d} decimals, {amount(p['price'], d)}, valid for {left:.0f} more days"

    a.check("oracle_guard: breaker armed", config)
    a.check("oracle_guard: serves a safe price", price)
    for feed in ("feed_a", "feed_b", "feed_c"):
        a.check(f"{feed}: price is the attested NAV plus accrued yield", lambda f=feed: nav(f))

    a.section("live state: real XLM Stellar Asset Contract, real Reflector price")
    audit_vault(a, "live_vault", a.dep["external"]["native_xlm_sac"], "live_guard", "XLM")

    def reflector():
        feed = a.dep["external"]["reflector_feed"]
        expect(a.call(a.ids["live_guard"], "get_config")["feeds"] == [feed], "not Reflector")
        p = a.call(feed, "lastprice", arg_other("XLM"))
        age = time.time() - p["timestamp"]
        try:
            safe = a.call(a.ids["live_guard"], "get_safe_price")
        except ContractRefusal as e:
            # An outage at the provider is not ours to hide: refusing to price is the right answer.
            expect(age > 3000 or "#5" in str(e), f"refused a fresh price: {e}")
            return f"Reflector is {age / 60:.0f} min old, so the guard refuses to price: {e}"
        expect(abs(safe["median_price"] - p["price"] // 10 ** 7) <= safe["median_price"] // 50, "differs from Reflector")
        return f"XLM at {amount(safe['median_price'])}, published {age / 60:.0f} min ago"

    a.check("live_guard: prices XLM from Reflector and nothing else", reflector)


def audit_scenarios(a):
    a.section("scenarios: what the ledger-verified events say")
    vault, guard, tbill = a.ids["clearexit_vault"], a.ids["oracle_guard"], a.ids["tTBILL"]
    who = a.accounts

    def deposit(lp):
        e = a.event(f"s1_deposit_{lp}", vault, "deposited")
        expect(e["lp"] == who[lp], "other LP")
        return f"{amount(e['usdc_in'])} tUSDC in"

    def redeem(label, muxed_id=None, contract=vault, symbol="tTBILL"):
        e = a.event(label, contract, "redeemed")
        expect(e.get("muxed_id") == muxed_id, f"muxed_id {e.get('muxed_id')}")
        gross = e["rwa_in"] * e["oracle_price"] // 10 ** 7
        expect(e["usdc_out"] == gross - e["fee_usdc"], "payout is not price minus fee")
        expect(e["to_desks"] == e["fee_usdc"] // 2, "half of the fee did not go to the desks")
        return (f"{amount(e['rwa_in'])} {symbol} at {amount(e['oracle_price'])} = {amount(e['usdc_out'])} tUSDC"
                + (f", muxed_id {muxed_id}" if muxed_id else ""))

    def paid_client():
        e = a.raw_event("s2_redeem_muxed", a.ids["tUSDC"], "transfer")
        expect(e["topics"][1:3] == [vault, who["custodian"]], "paid someone else")
        expect(e["data"]["to_muxed_id"] == 42001, "no client number in the transfer")
        expect(e["data"]["amount"] == a.event("s2_redeem_muxed", vault, "redeemed")["usdc_out"], "another amount")
        return f"{amount(e['data']['amount'])} tUSDC to client {e['data']['to_muxed_id']} of the custodian"

    def trip():
        e = a.event("s3_evaluate_and_trip", guard, "circuit_breaker_tripped")
        expect(e["spread_bps"] > 200, "spread within limits")
        return f"spread {e['spread_bps']} bps, tripped by an account with no role"

    def reset():
        e = a.event("s3_reset_circuit_breaker", guard, "circuit_breaker_reset")
        expect(e["spread_bps"] <= 200, "reset on a bad price")
        return f"spread back to {e['spread_bps']} bps"

    def clawback():
        e = a.raw_event("s4_clawback_vault", tbill, "clawback")  # emitted by the network's asset contract
        r = a.event("s4_reconcile_clawback", vault, "clawback_reconciled")
        expect(e["topics"][1] == vault and r["shortfall"] == e["data"] and r["quarantined"], "not booked")
        return f"{amount(e['data'])} of {amount(r['expected'])} tTBILL taken, booked, vault quarantined"

    def quarantined_exit():
        e = a.event("s4_lp2_withdraw_while_quarantined", vault, "withdrawn")
        expect(a.ledgers["s4_reconcile_clawback"] < a.ledgers["s4_lp2_withdraw_while_quarantined"]
               < a.ledgers["s4_clear_quarantine"], "vault was not quarantined")
        expect(e["lp"] == who["lp2"] and e["rwa_out"] == 0 and e["rwa_claimed"] > 0, json.dumps(e))
        return f"{amount(e['usdc_out'])} tUSDC paid, {amount(e['rwa_claimed'])} tTBILL kept as a claim"

    def whole():
        out = a.event("s4_lp2_withdraw_while_quarantined", vault, "withdrawn")
        sold = a.event("s4_lp2_redeem_claim", vault, "redeemed")
        expect(sold["from"] == who["lp2"] and sold["rwa_in"] == out["rwa_claimed"], "claim lost value")
        return (f"{amount(sold['rwa_in'])} tTBILL sold for {amount(sold['usdc_out'])} tUSDC, "
                f"total {amount(sold['usdc_out'] + out['usdc_out'])}")

    def frozen_exit():
        f = a.raw_event("s5_freeze_vault", tbill, "set_authorized")
        e = a.event("s5_lp1_withdraw_while_frozen", vault, "withdrawn")
        expect(f["topics"][1] == vault and f["data"] is False, "vault not frozen")
        expect(e["rwa_out"] == 0 and e["rwa_claimed"] > 0 and e["usdc_out"] > 0, json.dumps(e))
        return f"{amount(e['usdc_out'])} tUSDC paid, {amount(e['rwa_claimed'])} tTBILL kept as a claim"

    def delivered():
        e = a.event("s5_lp1_claim_to_custodian", vault, "claim_delivered")
        owed = a.event("s5_lp1_withdraw_while_frozen", vault, "withdrawn")["rwa_claimed"]
        expect(e["to"] == who["custodian"] and e["rwa_out"] == owed, "short delivery")
        return f"{amount(e['rwa_out'])} tTBILL"

    def settled():
        e = a.event("s6_desk_settles_rwa", vault, "rwa_settled")
        cost = -(-e["rwa_out"] * e["oracle_price"] // 10 ** 7)
        expect(e["usdc_in"] + e["reward"] == cost and e["reward"] > 0, "not the price minus a reward")
        return f"{amount(e['usdc_in'])} tUSDC in for {amount(e['rwa_out'])} tTBILL, {amount(e['reward'])} of reward"

    def every_feed_lies():
        for feed in ("feed_a", "feed_b", "feed_c"):
            nav = a.event(f"s7_{feed}_up_5_percent", a.ids[feed], "nav_attested")["nav"]
            expect(nav * 100 == int(a.dep["contracts"][feed]["initial_price"]) * 105, f"{feed} is not 5% up")
        e = a.event("s7_evaluate_and_trip", guard, "circuit_breaker_tripped")
        expect(e["fresh_feeds"] == 3 and e["spread_bps"] <= 200 and e["reason"] == 4, json.dumps(e))
        a.event("s7_reset_circuit_breaker", guard, "circuit_breaker_reset")
        return f"3 of 3 agree on +5%, spread {e['spread_bps']} bps, and the guard still refuses"

    def small_lie_costs():
        said = {way: a.event(f"s7_feed_a_slightly_{way}", a.ids["feed_a"], "nav_attested")["nav"] for way in ("up", "down")}
        sold = a.event("s7_sell_on_the_lie", vault, "redeemed")
        back = a.event("s7_buy_back_on_the_lie", vault, "rwa_settled")
        expect(said["down"] < sold["oracle_price"] <= back["oracle_price"] < said["up"], "traded at the price of the lie")
        expect(sold["from"] == back["settler"] and sold["rwa_in"] == back["rwa_out"], "not a round trip")
        lost = back["usdc_in"] - sold["usdc_out"]
        expect(lost > 0, "the round trip paid")
        return f"feeds at +0.4%, then -0.4%: {amount(sold['rwa_in'])} tTBILL sold and bought back, {amount(lost)} tUSDC lost"

    def replay():
        """Rebuild the vault's books from nothing but its own ledger-verified events."""
        usdc = rwa = shares = pot = 0
        for label in sorted(a.events, key=a.ledgers.get):
            for e in a.events[label]:
                topic, d = e["topics"][0], e["data"]
                if e["contract"] != vault:
                    continue
                if topic == "deposited":
                    usdc, shares = usdc + d["usdc_in"], shares + d["shares_minted"]
                elif topic == "redeemed":
                    usdc, rwa = usdc - d["usdc_out"] - d["to_desks"], rwa + d["rwa_in"]
                    pot += d["to_desks"]
                elif topic == "withdrawn":
                    usdc, shares = usdc - d["usdc_out"], shares - d["shares_burned"]
                    rwa -= d["rwa_out"] + d["rwa_claimed"]
                elif topic == "clawback_reconciled":
                    rwa -= d["shortfall"]
                elif topic == "rwa_settled":
                    usdc, rwa = usdc + d["usdc_in"] + d["reward"], rwa - d["rwa_out"]
                    pot -= d["reward"]
        final = a.dep["final_state"]
        expect([str(usdc), str(rwa), str(shares), str(pot)]
               == [final[k] for k in ("booked_usdc", "booked_rwa", "total_shares", "desk_pot")],
               f"events give {usdc} / {rwa} / {shares} / {pot}")
        return f"{amount(usdc)} tUSDC, {amount(rwa)} tTBILL, {amount(shares)} shares, {amount(pot)} for desks"

    def two_to(doublings, one=10 ** 12):
        x, term, total = doublings % one * 693_147_180_560 // one, one, one
        for n in range(1, 13):
            term = term * x // (one * n)
            total += term
        return total << doublings // one

    def learned():
        """Work out the fee of every trade again, from the rule and the trades before it."""
        one, day = 10 ** 12, 86_400
        base = a.dep["contracts"]["clearexit_vault"]["fee_bps"] * one // 10_000
        rate, mix, since, usdc, rwa, seen = base, 0, 0, 0, 0, []
        for label in sorted(a.events, key=a.ledgers.get):
            for e in a.events[label]:
                topic, d = e["topics"][0], e["data"]
                if e["contract"] != vault:
                    continue
                if topic == "withdrawn":
                    usdc, rwa = usdc - d["usdc_out"], rwa - d["rwa_out"] - d["rwa_claimed"]
                elif topic == "clawback_reconciled":
                    rwa -= d["shortfall"]
                elif topic in ("deposited", "redeemed", "rwa_settled"):
                    if since:
                        factor = two_to(min(abs(mix) * (d["timestamp"] - since) * one // (10_000 * day), 3 * one))
                        rate = rate * factor // one if mix > 0 else rate * one // factor
                    rate, since = min(max(rate, base // 2), base * 4, one // 20), d["timestamp"]
                    price = d.get("oracle_price", 0)
                    if topic == "deposited":
                        expect(rwa == 0, "a deposit into a pool with RWA does not say its price")
                        usdc += d["usdc_in"]
                    elif topic == "redeemed":
                        gross = d["rwa_in"] * price // 10 ** 7
                        expect(d["fee_usdc"] == -(-gross * rate // one), f"{label}: fee {d['fee_usdc']}, the rule gives {rate}")
                        usdc, rwa = usdc - d["usdc_out"] - d["to_desks"], rwa + d["rwa_in"]
                        seen.append(rate)
                    else:
                        cost = d["usdc_in"] + d["reward"]
                        expect(d["reward"] == cost * (rate // 2) // one, f"{label}: reward {d['reward']}, the rule gives {rate}")
                        usdc, rwa = usdc + cost, rwa - d["rwa_out"]
                        seen.append(rate)
                    value = rwa * price // 10 ** 7
                    gap = (value - usdc) * 10_000
                    mix = gap // (value + usdc) if gap >= 0 else -(-gap // (value + usdc))
        return f"{len(seen)} trades, from {seen[0] / 10 ** 10:.6f}% to {seen[-1] / 10 ** 10:.6f}%"

    a.check("1. lp1 funds the vault", lambda: deposit("lp1"))
    a.check("1. lp2 funds the vault", lambda: deposit("lp2"))
    a.check("2. holder redeems in one transaction", lambda: redeem("s2_redeem"))
    a.check("2. holder redeems to a CAP-84 muxed address", lambda: redeem("s2_redeem_muxed", 42001))
    a.check("2. the dollar transfer itself names the custodian's client", paid_client)
    a.check("3. one manipulated feed trips the breaker", trip)
    a.check("3. breaker resets only once the feeds agree", reset)
    a.check("4. issuer clawback is booked and quarantines the vault", clawback)
    a.check("4. lp2, never approved, exits during the quarantine", quarantined_exit)
    a.check("4. lp2 sells its claim: nothing was forfeited", whole)
    a.check("5. lp1 exits while the issuer has the vault frozen", frozen_exit)
    a.check("5. after the freeze, the claim reaches lp1's custodian", delivered)
    a.check("6. a desk turns inventory back into USDC", settled)
    a.check("7. three feeds that lie together cannot move the price", every_feed_lies)
    a.check("7. a lie small enough to pass pays nothing, up or down", small_lie_costs)
    a.check("8. real XLM redeemed at Reflector's price",
            lambda: redeem("live_redeem_xlm", contract=a.ids["live_vault"], symbol="XLM"))
    a.check("events replayed from zero rebuild the vault's books", replay)
    a.check("the fee of every trade is the one the rule gives", learned)


def runs_recorded_wasm(a, contract, wasm_dir):
    res = rpc(a.rpc_url, "getLedgerEntries", {"keys": [contract_instance_key(contract["contract_id"])]})
    got = instance_wasm_hash(res["entries"][0]["xdr"])
    expect(got == contract["wasm_hash"], f"runs {got}")
    days = storage_days(res["entries"][0], res)
    if wasm_dir:
        with open(os.path.join(wasm_dir, f"{contract['wasm']}.wasm"), "rb") as f:
            built = hashlib.sha256(f.read()).hexdigest()
        expect(built == got, f"this build is {built}, deployed is {got}")
    return f"{got[:12]} storage paid for {days:.0f} more days" + (", built from this source" if wasm_dir else "")


def never_approved(a, account_id):
    status, account = http_json(f"{a.horizon}/accounts/{account_id}")
    expect(status == 200, "no such account")
    held = sorted(b.get("asset_code", "XLM") for b in account["balances"])
    expect(held == ["XLM", "tUSDC"], f"holds {held}")
    return "it has no trustline for tTBILL, so it could not even receive it"


def audit_blend(a, blend, wasm_dir):
    audit_transactions(a, blend, "Blend transactions")
    a.section("a Blend loan, liquidated through the vault")
    ids = {n: c["contract_id"] for n, c in blend["contracts"].items()}
    who = {n: g for n, g in blend["accounts"].items()}
    vault, usdc, tbill = a.ids["clearexit_vault"], a.ids["tUSDC"], a.ids["tTBILL"]
    story = blend["scenarios"]["scenario_9_blend_liquidation"]

    def blends_own_bytes():
        keys = {n: contract_instance_key(ids[n]) for n in BLEND_HASHES}
        res = rpc(a.rpc_url, "getLedgerEntries", {"keys": list(keys.values())})
        live = {e["key"]: instance_wasm_hash(e["xdr"]) for e in res.get("entries") or []}
        for n, key in keys.items():
            expect(live.get(key) == BLEND_HASHES[n], f"{n} runs {live.get(key)}")
        days = min(storage_days(e, res) for e in res["entries"])
        return f"{', '.join(BLEND_HASHES)}: the hashes Blend publishes, storage paid for {days:.0f} more days"

    def market():
        cfg = a.call(ids["pool"], "get_config")
        expect(cfg["oracle"] == ids["pool_feed"], "another oracle")
        expect(set(a.call(ids["pool"], "get_reserve_list")) == {usdc, tbill}, "other reserves")
        return "lends tUSDC against tTBILL"

    def liquidated():
        e = a.event("s9_liquidate", ids["liquidator"], "liquidated")
        sold = a.event("s9_liquidate", vault, "redeemed")
        moves = [x for x in a.events["s9_liquidate"] if x["topics"][0] == "transfer"]
        paid = [x["data"] for x in moves if x["contract"] == usdc and x["topics"][2] == ids["pool"]]
        lent = [x["data"] for x in moves if x["contract"] == usdc and x["topics"][1] == who["liquidator"]]
        back = [x["data"] for x in moves if x["contract"] == usdc and x["topics"][2] == who["liquidator"]]
        got = [x["data"] for x in moves if x["contract"] == tbill and x["topics"][1] == ids["pool"]]
        expect(paid == [e["debt_repaid"]] and got == [e["rwa_sold"]], f"Blend got {paid} and gave {got}")
        expect(sold["from"] == ids["liquidator"] and sold["rwa_in"] == e["rwa_sold"], "the vault bought another amount")
        expect(back == [e["usdc_back"]] and back[0] - lent[0] == e["profit"], f"{lent} out, {back} back")
        expect(e["profit"] == sold["usdc_out"] - e["debt_repaid"] > 0, "no profit")
        return (f"{amount(e['debt_repaid'])} tUSDC repaid, {amount(e['rwa_sold'])} tTBILL sold, "
                f"{amount(e['profit'])} of profit")

    def in_order():
        waited = a.ledgers["s9_liquidate"] - story["auction_opened_at_ledger"]
        expect(0 < waited < 200, f"{waited} ledgers after the auction opened")
        return f"{waited} ledgers into the auction, before Blend starts to forgive the debt"

    def nothing_left():
        e = a.event("s9_liquidate", ids["liquidator"], "liquidated")
        through = {t: 0 for t in (usdc, tbill)}
        for x in a.events["s9_liquidate"]:
            if x["topics"][0] == "transfer" and x["contract"] in through:
                through[x["contract"]] += x["data"] * ((x["topics"][2] == ids["liquidator"]) - (x["topics"][1] == ids["liquidator"]))
        expect(set(through.values()) == {0} and e["usdc_back"] > 0, f"kept {through}")
        return "what came in went out, in both tokens"

    def restocked():
        e = a.event("s9_desk_refills_the_vault", vault, "rwa_settled")
        expect(e["rwa_out"] == a.event("s9_liquidate", ids["liquidator"], "liquidated")["rwa_sold"], "another amount")
        return f"{amount(e['rwa_out'])} tTBILL for {amount(e['usdc_in'])} tUSDC, {amount(e['reward'])} of reward"

    a.check("the market runs the bytes Blend released", blends_own_bytes)
    a.check("the liquidator contract runs the recorded WASM",
            lambda: runs_recorded_wasm(a, blend["contracts"]["liquidator"], wasm_dir))
    a.check("the market is the documented one", market)
    a.check("the issuer never approved the liquidator", lambda: never_approved(a, who["liquidator"]))
    a.check("9. loan repaid, collateral sold and profit paid in one transaction", liquidated)
    a.check("9. the liquidator contract kept nothing", nothing_left)
    a.check("9. it paid before the auction became a giveaway", in_order)
    a.check("9. a desk took the collateral off the vault", restocked)


def audit_repo(a, repo, wasm_dir):
    audit_transactions(a, repo, "Repo transactions")
    a.section("a repo, rolled and repaid; and one that nobody repays")
    contract = repo["contracts"]["repo"]
    rid = contract["contract_id"]
    borrower, lender = repo["accounts"]["borrower"], repo["accounts"]["lender"]
    vault, usdc, tbill = a.ids["clearexit_vault"], a.ids["tUSDC"], a.ids["tTBILL"]

    def moves(label):
        """What each party gained in a transaction: (token, party) -> amount."""
        net = {}
        for x in a.events[label]:
            if x["topics"][0] == "transfer":
                for who, sign in ((x["topics"][1], -1), (x["topics"][2], 1)):
                    net[x["contract"], who] = net.get((x["contract"], who), 0) + sign * x["data"]
        return net

    def parties():
        p = a.call(rid, "get_parties")
        expect(p == {"borrower": borrower, "vault": vault, "rwa_token": tbill, "usdc_token": usdc}, f"{p}")
        return "the borrower, the vault and both tokens are the documented ones"

    def rolled():
        lent, owed = a.event("s10_lend", rid, "lent"), 0
        expect(moves("s10_lend") == {(usdc, lender): -lent["cash"], (usdc, borrower): lent["cash"]}, "other payments")
        due = lent["maturity"]
        for n in (1, 2, 3):
            e = a.event(f"s10_roll_{n}", rid, "rolled")
            expect(not moves(f"s10_roll_{n}"), "something moved")
            expect(e["maturity"] > due and e["owed"] > max(owed, lent["owed"]), "not a later, dearer hour")
            due, owed = e["maturity"], e["owed"]
        e = a.event("s10_repay", rid, "closed")
        expect(e["usdc_paid"] == owed, f"{e['usdc_paid']} paid, {owed} owed")
        net = moves("s10_repay")
        expect((net[usdc, borrower], net[usdc, lender], net[tbill, borrower]) == (-owed, owed, e["rwa_returned"]), f"{net}")
        return f"{amount(lent['cash'])} tUSDC lent, {amount(owed)} paid after 3 rolls, {amount(e['rwa_returned'])} tTBILL back"

    def settled():
        lent, e = a.event("s10_lend_again", rid, "lent"), a.event("s10_settle", rid, "settled")
        sold, net = a.event("s10_settle", vault, "redeemed"), moves("s10_settle")
        expect(e["to_lender"] == lent["owed"] and e["still_owed"] == 0, "the lender is not whole")
        expect((net[usdc, lender], net[usdc, borrower]) == (e["to_lender"], e["to_borrower"]), f"{net}")
        expect(sold["usdc_out"] == e["to_lender"] + e["to_borrower"], "the vault paid another amount")
        expect((tbill, lender) not in net, "the lender touched a share")
        expect(net[tbill, vault] == e["rwa_sold"] and net[usdc, rid] == 0, "something stayed on the way")
        return (f"{amount(e['rwa_sold'])} tTBILL sold, {amount(e['to_lender'])} tUSDC to the lender, "
                f"{amount(e['to_borrower'])} left for the borrower")

    def empty():
        expect(a.call(rid, "get_deal") is None, "a deal is still open")
        return "no deal open"

    a.check("the repo account runs the recorded WASM", lambda: runs_recorded_wasm(a, contract, wasm_dir))
    a.check("the repo account is wired to the documented vault", parties)
    a.check("the issuer never approved the lender", lambda: never_approved(a, lender))
    a.check("10. cash for an hour, rolled three times and repaid", rolled)
    a.check("10. nobody repaid, and the lender was paid in dollars", settled)
    a.check("10. the repo account kept nothing", empty)


def audit_mainnet(tested):
    with open(MAINNET) as f:
        rec = json.load(f)
    calls = [t for t in rec["transactions"] if "preimage" in t]
    a = Audit({"network": {"rpc_url": "https://mainnet.sorobanrpc.com", "horizon_url": rec["horizon_url"]},
               "contracts": {n: {"contract_id": c} for n, c in rec["contracts"].items()},
               "accounts": {"demo": rec["account"]}})
    vault, guard = a.ids["vault"], a.ids["guard"]
    print(f"ClearExit on Stellar mainnet, {a.horizon}")
    audit_transactions(a, {"contracts": {}, "setup_transactions": calls, "scenarios": {}}, "transactions")
    exits = [t["label"] for t in calls if t["label"].startswith("withdraw_")]
    left = [a.event(label, vault, "withdrawn") for label in exits]
    a.section("the vault")
    state = {}

    def same_bytes(contract, crate):
        return runs_recorded_wasm(a, {"contract_id": contract, "wasm_hash": tested["contracts"][crate]["wasm_hash"]}, None)

    def wired():
        state.update(a.call(vault, "get_state"))
        got = (state["usdc_token"], state["rwa_token"], state["oracle_guard"])
        expect(got == (USDC, USTRY, guard), f"wired to {got}")
        cfg = a.call(guard, "get_config")
        expect(cfg["feeds"] == [REDSTONE, REFLECTOR] and cfg["quorum"] == 2, "other feeds")
        return "Circle's USDC, Etherfuse's USTRY, and RedStone and Reflector for the price"

    def redeemed():
        e = a.event("redeem", vault, "redeemed")
        worth = e["rwa_in"] * e["oracle_price"] // 10 ** 7
        expect(e["usdc_out"] + e["fee_usdc"] == worth, f"{e['usdc_out']} paid for {worth}")
        return f"{amount(e['rwa_in'])} USTRY for {amount(e['usdc_out'])} USDC, after a fee of {amount(e['fee_usdc'])}"

    def books():
        put, out, back = (a.event("deposit", vault, "deposited"), a.event("redeem", vault, "redeemed"),
                          a.event("restock", vault, "rwa_settled"))
        cash = put["usdc_in"] - out["usdc_out"] - out["to_desks"] + back["usdc_in"] + back["reward"] - sum(e["usdc_out"] for e in left)
        fund = out["rwa_in"] - back["rwa_out"] - sum(e["rwa_out"] + e["rwa_claimed"] for e in left)
        shares = put["shares_minted"] - sum(e["shares_burned"] for e in left)
        if shares == 0:
            cash += out["to_desks"] - back["reward"]  # the last provider takes what was waiting for desks
        if (state["total_shares"], state["total_redeemed_rwa"], state["booked_rwa"]) != (shares, out["rwa_in"], fund):
            return "somebody has used the vault since, so its books say more than these events"
        expect(state["booked_usdc"] == cash, f"{state['booked_usdc']} booked, {cash} in the events")
        return f"{amount(cash)} USDC and {amount(fund)} USTRY, to the last unit"

    def provider_left():
        cash, fund, shares = (sum(e[k] for e in left) for k in ("usdc_out", "rwa_out", "shares_burned"))
        paid = sum(e["data"] for label in exits for e in a.events[label]
                   if e["topics"][0] == "transfer" and e["contract"] == USDC and e["topics"][1] == vault)
        expect(paid == cash, f"{paid} moved, {cash} in the vault's event")
        return f"{amount(cash)} USDC and {amount(fund)} USTRY for {amount(shares)} shares"

    def solvent():
        expect(a.call(vault, "check_invariants")["all_hold"] is True, "an invariant is broken")
        return "check_invariants().all_hold"

    def price():
        p = a.call(guard, "get_safe_price")
        return f"{'$' + amount(p['median_price'])}, {p['fresh_feeds']}/{p['total_feeds']} feeds fresh, {p['spread_bps']} bps apart"

    a.check("the vault runs the bytes tested on Testnet", lambda: same_bytes(vault, "clearexit_vault"))
    a.check("the guard runs the bytes tested on Testnet", lambda: same_bytes(guard, "oracle_guard"))
    a.check("it is wired to other people's tokens and oracles", wired)
    a.check("a holder of USTRY was paid the oracle's price less the fee", redeemed)
    if exits:
        a.check("a provider left, and took its part of both assets", provider_left)
    a.check("the events rebuild the vault's books", books)
    a.check("the vault is solvent", solvent)
    a.check("two unrelated oracles agree on the price now", price)
    return a


def report(a):
    print(f"\n{a.passed}/{a.passed + a.failed} checks passed")
    print("RESULT: " + ("FAIL" if a.failed else "PASS"))
    return 1 if a.failed else 0


def main():
    wasm_dir = sys.argv[sys.argv.index("--wasm") + 1] if "--wasm" in sys.argv else None
    with open(DEPLOYMENT) as f:
        dep = json.load(f)
    if "--mainnet" in sys.argv:
        return report(audit_mainnet(dep))
    a = Audit(dep)
    print(f"ClearExit on-chain auditor, {a.horizon}")
    audit_transactions(a, a.dep, "transactions")
    audit_contracts(a, wasm_dir)
    audit_live_state(a)
    audit_scenarios(a)
    if "CLEAREXIT_DEPLOYMENT" not in os.environ:
        with open(BLEND) as f:
            audit_blend(a, json.load(f), wasm_dir)
        with open(REPO) as f:
            audit_repo(a, json.load(f), wasm_dir)
    return report(a)


if __name__ == "__main__":
    sys.exit(main())
