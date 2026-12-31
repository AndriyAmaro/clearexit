# ClearExit: run it, check it, change it

ClearExit is a smart contract on Stellar that buys tokenized fund shares for USDC in one transaction, on any day, built so that whoever funds it can leave even after the issuer freezes or claws back the tokens. It is for fund issuers, custodians, lenders and liquidity desks. It runs on Testnet, and a small vault runs on mainnet. The [README](README.md) explains it, [docs/DESIGN.md](docs/DESIGN.md) has the reasons and [docs/EVIDENCE.md](docs/EVIDENCE.md) the transactions.

## How to run

Live, with nothing to install: https://andriyamaro.github.io/clearexit/

The same demo from a clone, with Node 22.18 or later:

```bash
npm ci --prefix web && npm start --prefix web   # ready in about 15 seconds at http://localhost:4173/clearexit/ and keeps running
```

There are no environment variables, keys or wallets to set. The page and the tools that send transactions create a throwaway Testnet account by themselves.

## Check it

Run these from the root of the clone. A command that fails exits with a code other than 0.

| Command | Needs | Takes | Ends with |
|:--|:--|:--|:--|
| `python3 tools/check.py` | Python 3, network | 1 minute | `167/167 checks passed`, `RESULT: PASS`. Reads only |
| `python3 tools/check.py --mainnet` | Python 3, network | 10 seconds | `RESULT: PASS`. Reads only |
| `cargo test` | Rust, 4 GB of disk | minutes, most of it compiling | seven `test result: ok` lines that add up to 126 tests |
| `npm test --prefix web` | the `npm ci` above | seconds | `fail 0` |
| `node tools/heartbeat.mjs` | the `npm ci` above | 5 minutes | `HEARTBEAT: PASS`, after the page's five journeys with real Testnet transactions |
| `node examples/open_vault.mjs` | the `npm ci` above | 20 seconds | the address of a new vault on Testnet, whose admin is a key made for you |
| `node tools/ready.mjs SAFO` | the `npm ci` above | seconds | what that token on mainnet would still need to have an exit. Reads only |
| `node tools/watch.mjs` | the `npm ci` above | seconds | `WATCH: PASS`. Acts only if a vault needs it |
| `node tools/liquidate.mjs` | the `npm ci` above | 40 minutes | a loan that goes bad in real time and is liquidated |

The live contracts run this source: `stellar contract build && python3 tools/check.py --wasm target/wasm32v1-none/release`, with Rust 1.101.0, the target `wasm32v1-none` and Stellar CLI 30.0.1, ends with `171/171 checks passed`. [CI](https://github.com/AndriyAmaro/clearexit/actions/workflows/ci.yml) does it on every push.

Testnet and the public RPC servers are shared. If one is busy the tools wait and try again; if a command still stops on a network error, run it again.

## On the ledger

| What | Where |
|:--|:--|
| Vault, Testnet | [`CCXX4F4K2LA7YTULKPIWEZBMFWMBYM2Y54UEKVQHFJ7D5N7F4S2GF4OB`](https://stellar.expert/explorer/testnet/contract/CCXX4F4K2LA7YTULKPIWEZBMFWMBYM2Y54UEKVQHFJ7D5N7F4S2GF4OB) |
| Vault, mainnet | [`CA45DYHTDEHMB4K7S63QBE372PGNXVW6TFYIWBBOAQKQUYSSS6WLWV4J`](https://stellar.expert/explorer/public/contract/CA45DYHTDEHMB4K7S63QBE372PGNXVW6TFYIWBBOAQKQUYSSS6WLWV4J) |
| Mainnet: 2 USTRY redeemed for 2.1637239 USDC | [`f80bc54e…`](https://stellar.expert/explorer/public/tx/f80bc54e3c948ce65040746e716b8853f3327af7c3a0290c36817a5e156d5116) |
| Mainnet: the provider takes out 20%, 0.7836276 USDC and 0.2 USTRY | [`d527a407…`](https://stellar.expert/explorer/public/tx/d527a407f733cebf40fd65288a8bd2e8febf40f629444d3e5530fb95fb9e6b3c) |
| Testnet: 5,000 tTBILL redeemed for 5,199.4697953 tUSDC | [`c0da87ff…`](https://stellar.expert/explorer/testnet/tx/c0da87ff3a3fce377f8d96487cecd297e46b8df0af42cc5d2aadf13737b90350) |
| Testnet: the issuer claws back 1,600 tTBILL from the vault | [`f6e6a1e2…`](https://stellar.expert/explorer/testnet/tx/f6e6a1e2cebdf239db0e524fb4ffd210855277ba13ad6baf984e65a9edff25c4) |
| Testnet: a provider leaves during the quarantine that follows | [`bba745fc…`](https://stellar.expert/explorer/testnet/tx/bba745fc7ee2777cc1718c4e46f19b7b3956f3e365ed22e87d5885b73e45683a) |
| Testnet: a repo nobody repays, and the lender is paid | [`a6683de3…`](https://stellar.expert/explorer/testnet/tx/a6683de370b43986724500b03f8bac452ff15af2dcf005d4470e767fb142556e) |

Every other contract and transaction is in [`deployment/`](deployment) and in the [README](README.md#on-the-ledger).

## Real, mocked, unfinished

- **Real:** every transaction above. On mainnet the USDC, the USTRY and the two oracles are other people's; the money in the vault, a few dollars, is ours.
- **Mocked:** tTBILL and tUSDC are our test assets, and we hold the keys of tTBILL's three price feeds. The Blend market on Testnet is ours, made from Blend's own bytes. The twenty real funds and the February attack run in a copy of mainnet's ledger, not on mainnet.
- **Unfinished:** no outside audit, one admin key instead of a multisig, and no issuer, lending market or liquidity provider has committed to it.

[The full list](README.md#real-mocked-unfinished) is in the README.

## Where things are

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

## Rules for a change

- A withdrawal must never depend on the oracle, the pause, the quarantine, or the issuer.
- Read the token balance before and after, never assume a transfer moved what was asked.
- A bug fix comes with a test in `regressions.rs` that fails without it.
- Contracts cannot be upgraded: a change to them needs a new deployment (`stellar contract build && node scripts/deploy_testnet.mjs`), or CI will report that Testnet runs other bytes.
- A number in the docs comes from the ledger, a test, or a linked source.
- Before a commit: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `npm test --prefix web` and `npm run build --prefix web`.
