# ClearExit · Agent and Judge Quickstart

You are in the ClearExit repository (Stellar Hacks: Full Orbit submission). Everything below runs from a fresh clone. No environment variables, no secrets, no wallet.

## Verify first (2 minutes)

```bash
python3 tools/check.py            # 80/80 live Testnet auditor (stdlib only, no keys)
python3 tools/security_check.py   # 12/12 live security posture controls
node tools/web_runtime_check.mjs  # dashboard read paths against live RPC (needs web/node_modules)
```

Both auditors read the live deployment through Soroban RPC and Horizon. If either is not fully green, stop and report before changing anything.

## Run and test

```bash
cargo test                                        # 48 tests incl. 3 randomized invariant suites
cargo clippy --all-targets -- -D warnings
cargo build --target wasm32v1-none --release      # the 4 contract WASMs
cd web && npm ci && npm run dev                   # dashboard (or open the hosted demo)
```

Hosted demo: https://andriyamaro.github.io/clearexit/ · Demo video (1:41): https://github.com/AndriyAmaro/clearexit/releases/tag/demo-video

## Where things live

| Path | What |
|---|---|
| `contracts/` | price_feed, oracle_guard, regulated_token, clearexit_vault (Soroban, Rust) |
| `tools/check.py` | zero-dependency public auditor: transactions, contracts, invariants, SAC and Reflector proofs |
| `tools/security_check.py` | live security posture: invariants, breaker, quarantine, fee cap, timelock, TTL |
| `tools/SECURITY_EXCEPTIONS.md` | documented dependency risk acceptances (nothing is silently ignored) |
| `deployment/` | `testnet.json` (official stack), `testnet-v2.json` (independent stack), `sac-proof.json`, `reflector-proof.json` |
| `web/` | zero-wallet dashboard (React + Vite), talks to Soroban RPC and Horizon directly |
| `BUIDL.md` | the DoraHacks submission text · `SUBMIT.md` | submission checklist |

## Rules for changing this repo

- Every public claim needs a clickable proof (transaction hash, named test, or a command). Unverifiable claims count as not done; that is the event's official rule.
- Never commit a secret. Deployment keys live outside the repo.
- Do not change contract IDs, hashes, or counts in docs without re-running both auditors.
- Contracts have no upgrade mechanism by design (see `SECURITY.md`); behavior changes mean a new deployment and a new manifest.
- Work log and ownership: `DIARIO.md` in this folder.
