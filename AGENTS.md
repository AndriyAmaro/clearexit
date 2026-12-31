# ClearExit for agents

An instant-redemption vault for tokenized funds on Stellar. Start with [README.md](README.md); the reasons are in [docs/DESIGN.md](docs/DESIGN.md) and the transactions in [docs/EVIDENCE.md](docs/EVIDENCE.md). Nothing below needs a key, a wallet or an environment variable.

```bash
python3 tools/check.py                          # audits the live deployment, standard library only
python3 tools/check.py --mainnet                # audits the vault on mainnet
cargo test                                      # 126 contract tests
cargo clippy --all-targets -- -D warnings
npm ci --prefix web && npm run build --prefix web
node tools/heartbeat.mjs                        # the page's five journeys on Testnet, after npm ci; Node 22.18+
node tools/liquidate.mjs                        # a Blend loan goes bad and is liquidated, about 40 minutes
node tools/watch.mjs                            # reads the vaults, acts only if something needs it
node tools/ready.mjs SAFO                       # what a token on mainnet would need to have an exit; reads only
node tools/fork_mainnet.mjs                     # refreshes the mainnet copy that tests/mainnet.rs runs on
```

| Path | What it is |
|:--|:--|
| `contracts/clearexit_vault/src/lib.rs` | the vault. `regressions.rs` has one test per bug we shipped, `claims.rs` the exits, `decimals.rs` funds that do not count in 7 decimals, `learning.rs` the fee and the simulated month the page draws from `month.json`, `test.rs` the rest |
| `contracts/oracle_guard`, `price_feed`, `test_issuer` | the guard, a SEP-40 feed with attested NAV, the administrator of the two test assets |
| `contracts/liquidator` | liquidates a Blend loan through the vault. Its tests run on `blend/pool.wasm`, Blend's own bytes |
| `contracts/repo` | a repo on a fund: one contract per borrower, one deal at a time, settled through the vault |
| `web/src/lib/journeys.ts` | the real transactions behind the page's buttons; `tools/heartbeat.mjs` runs the same code |
| `contracts/clearexit_vault/tests/mainnet.rs` | the deployed bytes on a copy of mainnet's ledger: USDC, twenty tokenized funds, RedStone, Reflector, XOXNO. It writes and checks `funds.json`, which the page draws; after `fork_mainnet.mjs`, run it once with `WRITE_FUNDS=1` |
| `deployment/testnet.json`, `blend.json`, `repo.json` | addresses, WASM hashes, every scenario transaction and its events. Written by `scripts/deploy_testnet.mjs`, `deploy_blend.mjs` and `deploy_repo.mjs`; do not edit them by hand |
| `deployment/mainnet.json` | the vault on mainnet, written by `scripts/deploy_mainnet.mjs`. That script spends real money: only the owner runs it |
| `examples/redeem.mjs`, `open_vault.mjs` | a redemption from another app, with a client built from the ledger; a vault of your own on Testnet |

Rules for a change:

- A withdrawal must never depend on the oracle, the pause, the quarantine, or the issuer.
- Read the token balance before and after, never assume a transfer moved what was asked.
- A bug fix comes with a test in `regressions.rs` that fails without it.
- Contracts cannot be upgraded: a change to them needs a new deployment (`stellar contract build && node scripts/deploy_testnet.mjs`), or CI will report that Testnet runs other bytes.
- A number in the docs comes from the ledger, a test, or a linked source.
