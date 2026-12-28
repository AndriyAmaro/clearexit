<p align="center"><img src="docs/logo.png" width="128" alt="ClearExit logo: shield, checkmark, exit arrow"></p>

# ClearExit

**24/7 Oracle-Guarded, Clawback-Safe RWA Redemption Vault on Stellar Protocol 30 (Bell)**

[![CI](https://github.com/AndriyAmaro/clearexit/actions/workflows/ci.yml/badge.svg)](https://github.com/AndriyAmaro/clearexit/actions/workflows/ci.yml)
[![Live Demo](https://img.shields.io/badge/Live%20Demo-GitHub%20Pages-10b981)](https://andriyamaro.github.io/clearexit/)
[![Protocol 30](https://img.shields.io/badge/Stellar-Protocol%2030%20(Bell)-38bdf8)](https://stellar.expert/explorer/testnet/contract/CC2YBXN2POVVHX4W5F5NNANG5VEAAXB5ZEPSYSGAJOCCZ3OB5OBV7VUB)
[![License: MIT](https://img.shields.io/badge/License-MIT-9ca3af.svg)](LICENSE)

> **Live Zero-Wallet Web Dashboard:** [https://andriyamaro.github.io/clearexit/](https://andriyamaro.github.io/clearexit/)
> **Demo Video (1:41, synthetic narration, burned-in captions):** [github.com/AndriyAmaro/clearexit/releases/tag/demo-video](https://github.com/AndriyAmaro/clearexit/releases/tag/demo-video)
> **1-Command Live Testnet Auditor (0 dependencies, no wallet):** `python3 tools/check.py`

**The scoreboard, as of the last audit run (re-run the auditor and it re-measures all of it live):**

| What a judge checks first | Where ClearExit stands |
|---|---|
| Public auditor against the live chain | **80/80 PASS** (`python3 tools/check.py`, zero dependencies) |
| Contracts live on Stellar Testnet | 7 contracts, 4 full scenarios executed, every hash in this README |
| Vault invariants right now | `5/5 HOLD`, solvency and clawback books balanced |
| Oracle right now | SEP-40 median `$1.0425`, spread `0 bps`, `3/3` fresh; a second guard medians the **live Reflector feed** |
| The clawback test | Issuer clawed back 20%; LP still exited 4,168.085 tUSDC **while quarantined** |
| Settlement for custodians | CAP-84 muxed redemption proven, `muxed_id=42001` in the event |
| Production asset proof | Second stack settles through the **real native XLM SAC** (5,000 XLM in, 1,039.89375 XLM out) |
| Longevity | Contract TTL extended to the protocol maximum (~31 days), printed by the auditor |
| Measured cost of an exit | Network fee on Testnet, from Horizon `fee_charged`: 0.0064 XLM (5,000 tTBILL redeem), 0.0019 XLM (muxed redeem), 0.0012 XLM (quarantined LP exit) |
| LP economics, live | 20.85 tUSDC in fees already accrued to LPs on-chain (25 bps of 8,340 tUSDC redeemed), shown live in the dashboard |
| Tests | 48 Rust tests, 3 randomized invariant suites, CI 3/3 green |
| Watching instead of reading | 1:41 demo video, real screens, burned-in captions |

---

## Verify in 10 Minutes (Start Here)

No wallet, no keys, no local build. Three steps, in order:

1. **Open the [live dashboard](https://andriyamaro.github.io/clearexit/)**: the browser auditor runs by itself on open. It queries Soroban Testnet RPC and Horizon from your browser and replays the proof transactions below. Expected: every check green, vault invariants `5/5 HOLD`, SEP-40 median `$1.0425`, spread `0 bps`, `3/3` fresh feeds.
2. **Run the public auditor locally:** `python3 tools/check.py` (Python standard library only). Expected tail: `80/80 checks passed` and `RESULT: PASS`. It re-reads all 7 deployed contracts, re-verifies 30+ recorded proof transactions on Horizon, and calls live `check_invariants()` and `get_safe_price()`.
3. **Spot-check one proof yourself:** the CAP-84 muxed redemption [tx `0fb540fe…95a2d`](https://stellar.expert/explorer/testnet/tx/0fb540fec2b02bdccc9aa774ffa617ffcbf3dcf2ada0e46a428318102eb95a2d) settled 3,000 `tTBILL` to 3,119.68125 `tUSDC` and its `Redeemed` event carries `muxed_id=42001`. Then the quarantined LP exit [tx `ccf24254…6f5c6`](https://stellar.expert/explorer/testnet/tx/ccf242546426e32eee9f8eea9e3bc648eb4271c652eba46ad2683a7f9e66f5c6): an LP withdrew 4,168.085 `tUSDC` while the vault was quarantined after a 20% issuer clawback.

If a claim below has no working proof in these three steps, treat the claim as not made. That is the standard this README holds itself to.

![ClearExit live dashboard: Testnet ledger, 5/5 invariants, SEP-40 median $1.0425, live redemption quote](docs/dashboard.png)

---

## Why ClearExit Matters

Tokenized U.S. Treasuries and money-market funds (over **$15B on-chain** as of late December 2026, per [RWA.xyz](https://app.rwa.xyz/treasuries) market tracking) settle **T+1 on weekdays**, while stablecoins and crypto collateral move **24/7**. When a weekend margin call hits, institutional holders are stranded until Monday morning.

Worse, on **Stellar**, regulated RWA issuers legally require native `AUTH_CLAWBACK_ENABLED` and allowlist controls. When an issuer claws back tokens from a naive DeFi liquidity vault, `actual_balance` silently drops below internal accounting — **permanently bricking share math and trapping LP funds**.

**ClearExit** solves both problems natively on **Stellar Protocol 30 (Bell)**:
1. **Instant 24/7 RWA → USDC Redemptions** backed by LP stablecoin liquidity with a configurable 10% reserve floor and 25 bps LP fee.
2. **Mixed-Decimal SEP-40 Multi-Oracle Circuit Breaker** normalizing 7-, 8-, and 14-decimal feeds to a 7-decimal median with quorum, staleness checks, and a permissionless latching circuit breaker.
3. **Protocol 30 CAP-84 `MuxedAddress` Settlement (`redeem_muxed`)** enabling custodians and exchanges to settle redemptions to a single pooled G-account while emitting `muxed_id: Option<u64>` in the `Redeemed` event for automated sub-account reconciliation.
4. **Non-Brickable Clawback Reconciliation** via permissionless `reconcile_clawback()`, automatic quarantine on cumulative losses exceeding `quarantine_bps`, and **unstoppable pro-rata LP withdrawals even while quarantined**.

**Who pays for this, and why on Stellar:** custodians, exchanges, and market makers who hold tokenized Treasuries as collateral need a weekend exit that does not wait for the fund's T+1 window, priced by an oracle they can audit and settled to pooled omnibus accounts (that is exactly what CAP-84 muxed settlement does). Stellar is the natural home for it because regulated issuance is native to the protocol: allowlist and clawback flags are first-class asset controls, and regulated tokenized funds already issue there. A vault that ignores clawback is not "missing a feature" on Stellar, it is unsafe by design. ClearExit is the redemption layer built for that reality: LP-supplied USDC liquidity in front, an oracle guard in the middle, and clawback reconciliation that keeps LP exits open when an issuer acts. In production the two test tokens are replaced by the real Stellar Asset Contracts (SACs) of the RWA and of USDC; the vault, guard, and reconciliation logic do not change.

**Built for Stellar's utility era, in the SDF's own terms.** In its December 21, 2026 year in review, the Stellar Development Foundation reports real-world assets on Stellar growing from $869M to over $6B in one year, and names the next phase explicitly: issuance was the measure of 2026, and 2027 is about putting those assets to work as collateral, in repo, and in payments. The foundation's own showcase is a repo that rolled 72 times, once an hour, through a weekend without manual intervention. Every one of those rolls, margin calls, and collateral postings needs the same three things institutions say block them: reliable pricing data, liquidity depth, and instant exits at a market-set price. ClearExit is those three things as one contract system: a 3-feed SEP-40 median with a latching breaker (reliable pricing), LP-supplied USDC depth with a reserve floor (liquidity), and 24/7 redemption at the guarded median, settled to omnibus accounts over CAP-84 (instant exit). It is also built where the SDF says it wants builders: by a Latin American developer, for the collateral workflows the utility era runs on.

---

## Three Tracks of the 2026 Mixtape, Connected

Full Orbit asks builders to take what shipped on Stellar in 2026 and build with it, ideally connecting tracks. ClearExit is one system built from three of them:

| 2026 track (per the SDF year in review) | What ClearExit builds on it |
|---|---|
| **Real-world assets, at scale** (RWAs on Stellar grew from roughly $785M to over $5B; new tokenized funds kept launching) | The redemption and clawback layer those regulated assets need before institutions can use them as working collateral: instant exit, issuer-clawback survival, omnibus settlement |
| **Better data** (RedStone, Pyth, and Chainlink joined Reflector as price sources) | A SEP-40 oracle guard that consumes price feeds through one auditable interface, normalizes mixed decimals on-chain, and latches a circuit breaker; production points the same interface at independent providers |
| **Six protocol upgrades, through Bell (Protocol 30)** | Soroban contracts on the Protocol 30 SDK (`wasm32v1-none`), settling custodian redemptions through Protocol 30 CAP-84 muxed accounts with the sub-account tag in the event |

Issuance was 2026's story; the SDF's stated 2027 story is putting those assets to work as collateral, in repo, and in payments. Collateral only works if it can exit at a trustworthy price on a Saturday. That exit is ClearExit.

## Pain → Mechanism → Proof

| Real pain (who feels it, when) | ClearExit mechanism | Live proof |
|---|---|---|
| Weekend margin call: collateral is tokenized Treasuries, the fund settles T+1 weekdays (custodian, Saturday night) | LP-funded USDC pool redeems instantly, 24/7, above a reserve floor | Redeem tx `25dc15bc…f7ddab`: 5,000 tTBILL → 5,199.46875 tUSDC, any day |
| Price cannot be trusted at settlement (risk desk, every redemption) | 3-feed SEP-40 median (7/8/14 decimals normalized on-chain), quorum, staleness, latching breaker at 200 bps spread | Attack txs `9317c29f…` → trip `20420464…` (1500 bps, redemption rejected) → reset `4e84031a…` |
| Omnibus settlement: one pooled account, thousands of clients (exchange back office) | CAP-84 `redeem_muxed`: net USDC to the G-account, `muxed_id` in the `Redeemed` event | Tx `0fb540fe…95a2d`: `muxed_id=42001`, 3,119.68125 tUSDC |
| Issuer claws back tokens and the vault bricks, trapping LPs (every Stellar RWA holder, by law of the asset flags) | Permissionless `reconcile_clawback()`, auto-quarantine, pro-rata LP withdrawals that never close | Clawback `f774f6e8…` → reconcile `adc3006b…` → LP exit while quarantined `ccf24254…` (4,168.085 tUSDC) → clear `f15f2fce…` |
| "Show me, do not tell me" (judge, auditor, compliance) | Zero-dependency public auditor rebuilds every claim from RPC and Horizon | `python3 tools/check.py` → 80/80 PASS, run it now |

Against the alternatives a judge will compare: a naive vault bricks on the first clawback; an oracle-only integration prices the exit but provides no liquidity and no clawback accounting; a centralized weekend desk is a promise, not a contract. ClearExit is the three missing layers in one system, each with an on-chain receipt.

## The Pains Nobody Puts in the Demo

Every vault demo shows a deposit and a redemption. The failures that actually destroy institutional money happen in the corners nobody demos. ClearExit was built, and tested, for those corners:

1. **The salami clawback.** An issuer does not have to claw back 20% at once. Five quiet 4% clawbacks evade any per-event alarm and bleed the vault while its books still look whole. ClearExit tracks cumulative loss since the last reset against peak holdings, so slicing the clawback does not help: quarantine triggers on the accumulated total. Proven in `test_vault_salami_clawback_triggers_quarantine_cumulatively` and by the 50 random clawback scenarios of invariant suite 3, which includes total (100%) clawbacks the vault also survives.
2. **The 10,000,000x decimal error.** Real SEP-40 feeds do not agree on decimals: institutional NAV feeds publish in 7, Reflector-style feeds in 14, others in 8. An integrator who reads a 14-decimal feed as 7 decimals prices a Treasury at ten million times its value, once, and the pool is gone. The guard normalizes every feed to 7 decimals on-chain before any median exists, and the dashboard shows each feed's raw integer beside its normalized price so a judge can watch the conversion happen.
3. **The frozen incident.** The standard incident response, pause everything, converts a containable incident into a bank run: LPs learn that exits close exactly when they want out. ClearExit's pause and quarantine block new entries and new redemptions, and never block LP withdrawals; `settle_rwa` even keeps working during quarantine so liquidity can be restored while the vault is locked. Proven on-chain by LP2's exit between the quarantine and clear transactions, and in `test_vault_pause_blocks_entries_but_never_blocks_withdrawals`.
4. **The dust-fee salami.** Redeem in tiny slices and a naive fee rounds to zero every time, so the attacker exits free while LPs absorb the cost. The fee rounds up, never down to zero, on any nonzero redemption (`test_vault_fee_rounds_up_on_tiny_redemption_preventing_zero_fee_dust`).
5. **The first-depositor inflation attack.** Donate to an empty vault, mint the only share, and the next depositor's money rounds into your share. The vault prices deposits against oracle NAV of actual holdings and is immune by construction (`test_vault_immune_to_first_depositor_donation_inflation_attack`, plus 200 randomized solvency operations in invariant suite 1).
6. **The lying clock.** A feed that reports a timestamp from the future looks fresh forever to a naive staleness check. The guard ignores future-dated prices outright, requires a 2-of-3 quorum of genuinely fresh feeds, and the boundary is exact: 200 bps of spread passes, 201 trips (`test_oracle_guard_future_timestamp_feed_ignored`, `test_oracle_guard_exact_deviation_boundary_passes_and_1bps_over_fails`, and 100 attacked or stale oracle states in invariant suite 2 under which zero redemptions succeed).
7. **The silent expiry.** Soroban state is archival: contracts and persistent entries expire on a ledger schedule with no error and no email, and a vault that audits perfectly in December can be a tombstone in January. This deployment's TTL was extended on 2026-12-28 to the protocol maximum (instance, code, and LP share entries at `live_until` 7,023,407-7,023,429), and `tools/check.py` prints every contract's `live_until` on each run so expiry is a monitored number, not a surprise.
8. **The omnibus reconciliation gap.** A custodian settles to one pooled G-account for thousands of clients; without a sub-account tag in the settlement event, the back office reconciles by hand and fails its own audit. `redeem_muxed` settles to the pooled account and writes `muxed_id` into the `Redeemed` event, proven with `muxed_id=42001` in tx `0fb540fe…95a2d`.

None of these eight appear in a happy-path demo. All eight are either transactions on Stellar Testnet or named tests in this repository, and the auditor re-verifies the on-chain ones on every run.

## The Organizers' Own Ideas, Built

The Full Orbit ideas page suggests, in its mild tier, a **Price guard**: read two or three oracles, take the median, refuse a price that is stale or wildly different from the others, because every lending app needs one. In its medium tier it suggests **putting tokenized assets to work**: build a clean way to exit one. ClearExit is those two suggested ideas composed into one institutional system, plus the layer neither suggestion mentions and regulated assets cannot live without: surviving the issuer's clawback. The guard is not a sketch of the idea either. A second guard instance (`CBK6OAVR…3B7M6SI`, manifest [`deployment/reflector-proof.json`](deployment/reflector-proof.json)) runs its median over the **live Reflector SEP-40 feed** (`CCYOZJCO…OMJRN63`, 14 decimals, the real external oracle on Stellar Testnet) beside two of our feeds in 7 and 8 decimals, normalized on-chain to one median: at proof time, median $0.1091935, spread 0 bps, 3/3 fresh. The same interface that prices our test feeds prices the ecosystem's real one, and `tools/check.py` re-verifies that median on every run.

## Real Protocol SAC Proof (Second Deployment, 2026-12-28)

The main deployment above uses two test tokens so clawback can be exercised deterministically. To prove the production swap, a second, complete ClearExit stack was deployed with the settlement leg wired to the **real native XLM Stellar Asset Contract** (`CDLZFC3SYJYDZT7K67VZ75HPJVIEUVNIXF47ZG2FB2RMQQVU2HHGCYSC`, the protocol-deployed SAC, not a contract of ours). Same WASM hashes, same vault code, no changes. Full manifest in [`deployment/sac-proof.json`](deployment/sac-proof.json), vault [`CA22ND45…BRITPNR`](https://stellar.expert/explorer/testnet/contract/CA22ND45D5Q7YXFA4DR4U2SVBQFU6HCKDWTDGVLKR2YJVOQNSBRITPNR):

- LP approved and deposited **5,000 native XLM through the real SAC** into the vault: tx [`c7960925…2341b9`](https://stellar.expert/explorer/testnet/tx/c7960925be18a3edbe55e866b2716510c20460e0710875f274ba8ea47b2341b9), 5,000 vault shares minted.
- Holder redeemed **1,000 tTBILL and was paid 1,039.89375 native XLM by the SAC**: tx [`d6262949…e41cb8`](https://stellar.expert/explorer/testnet/tx/d6262949b73691614e656740a3d80bedaedad1948148309604d0fd4397e41cb8). Holder XLM balance moved 9,999.9896151 → 11,039.8791231 (net of the transaction fee), exactly the guarded median price minus the 25 bps LP fee.

What this proves and what it does not: the vault is token-agnostic and settles through a real protocol SAC today; the RWA leg in this proof is still our regulated test token, because a real issuer's allowlisted SAC requires that issuer's onboarding. Both statements are checkable in the manifest.

## Judge Verification Checklist

Every claim below is verifiable on live Stellar Testnet right now — via the [Live Web Demo](https://andriyamaro.github.io/clearexit/), `python3 tools/check.py`, or the links below:

| # | Claim | Proof / Command / On-Chain Link |
|---|---|---|
| 1 | **Protocol 30 SDK & `wasm32v1-none` WASMs** | Workspace `Cargo.toml` requires `soroban-sdk = "30.0.0"` and `Cargo.lock` pins `30.1.0`; `cargo build --target wasm32v1-none --release` builds 4 lean WASMs (6 KB–28 KB) |
| 2 | **48/48 Rust Tests + 3 Invariant Fuzz Suites** | `cargo test` (45 unit tests + 3 randomized invariant suites proving solvency, oracle defense, and non-brickable clawback exits) + zero Clippy warnings |
| 3 | **7 Live Contracts on Stellar Testnet** | Manifest in [`deployment/testnet.json`](deployment/testnet.json); vault [`CC2YBXN2…V7VUB`](https://stellar.expert/explorer/testnet/contract/CC2YBXN2POVVHX4W5F5NNANG5VEAAXB5ZEPSYSGAJOCCZ3OB5OBV7VUB) |
| 4 | **3-Feed Mixed-Decimal SEP-40 Median (7 / 8 / 14 dec)** | `feed_a` (7 dec), `feed_b` (8 dec), `feed_c` (14 dec) normalized by [`oracle_guard`](https://stellar.expert/explorer/testnet/contract/CD2ZJTQ3OWTJW7OAVURWHYCRJSFWO2GQQFEBXX2X2ZSIDLWBVRYDGA2L) → `$1.0425` median, `0 bps` spread |
| 5 | **CAP-84 `redeem_muxed` with `muxed_id = 42001`** | Tx [`0fb540fe…95a2d`](https://stellar.expert/explorer/testnet/tx/0fb540fec2b02bdccc9aa774ffa617ffcbf3dcf2ada0e46a428318102eb95a2d) (Ledger `6486604`): 3,000 `tTBILL` → `3,119.68125 tUSDC`, `Redeemed` event carries `muxed_id=42001` |
| 6 | **+15% Oracle Attack Tripped Circuit Breaker** | Manipulate [`9317c29f…5d7b3`](https://stellar.expert/explorer/testnet/tx/9317c29fb2c8ea266b573d7c5d5ae0393ad02a855108f152376f0e411e05d7b3) → Trip [`20420464…2203c`](https://stellar.expert/explorer/testnet/tx/20420464e90422e6e92098629bf90d07f8c7cf729ef39e26ab90bef50b12203c) (`spread_bps=1500`, `redeem` rejected `Error(Contract, #5)`) → Reset [`4e84031a…35d99`](https://stellar.expert/explorer/testnet/tx/4e84031ac7751e9f38352e2dbb4e00544761aadc50e903b9319aa5302f535d99) |
| 7 | **20% Issuer Clawback + Non-Brickable LP Exit** | Clawback 1,600 `tTBILL` [`f774f6e8…8ec32`](https://stellar.expert/explorer/testnet/tx/f774f6e89831b9f95c46dea0ffba4b236a15b159c45f9e0edea59eaf5758ec32) → Reconcile & Quarantine [`adc3006b…589edc`](https://stellar.expert/explorer/testnet/tx/adc3006b653db60acf6cac1165ff0b2e31e6b1480f4c5c6ee5b91c8f61589edc) → **LP2 exited `4,168.085 tUSDC` while quarantined** [`ccf24254…6f5c6`](https://stellar.expert/explorer/testnet/tx/ccf242546426e32eee9f8eea9e3bc648eb4271c652eba46ad2683a7f9e66f5c6) → Clear [`f15f2fce…53861`](https://stellar.expert/explorer/testnet/tx/f15f2fce23582e59e62db429b7583d8c7d468b3028b439c4cc0c50f7f2a53861) |
| 8 | **Zero-Dependency Public Auditor** | `python3 tools/check.py` passes **80/80 checks** against live Soroban Testnet RPC & Horizon (standard library only, no keys) |

---

## Architecture

```mermaid
flowchart LR
    subgraph Oracles["SEP-40 Mixed-Decimal Feeds"]
        FA["feed_a (7 dec)"]
        FB["feed_b (8 dec)"]
        FC["feed_c (14 dec)"]
    end

    OG["oracle_guard<br/>Normalize → 7-dec Median<br/>Quorum 2/3 · Spread ≤ 200 bps<br/>Latching Circuit Breaker"]

    FA --> OG
    FB --> OG
    FC --> OG

    subgraph Vault["clearexit_vault (Protocol 30)"]
        RED["redeem() / redeem_muxed()<br/>CAP-84 MuxedAddress → muxed_id"]
        LP["deposit_usdc() / withdraw_usdc()<br/>Pro-Rata Exit (Always Open)"]
        REC["reconcile_clawback()<br/>Booked vs Actual · Auto-Quarantine"]
    end

    OG -->|"check_and_get_price()"| RED
    TB["tTBILL<br/>(Allowlist + Clawback)"] <--> Vault
    US["tUSDC<br/>(7-dec Settlement)"] <--> Vault
```

---

## Deployed Stellar Testnet Contracts

All 7 contracts are live on Stellar Testnet (`Test SDF Network ; September 2015`) and recorded verbatim in [`deployment/testnet.json`](deployment/testnet.json):

| Contract | Role | Contract ID | Deploy Ledger |
|---|---|---|---|
| `clearexit_vault` | 24/7 RWA Redemption Vault (CAP-84 + Clawback Reconciliation) | [`CC2YBXN2POVVHX4W5F5NNANG5VEAAXB5ZEPSYSGAJOCCZ3OB5OBV7VUB`](https://stellar.expert/explorer/testnet/contract/CC2YBXN2POVVHX4W5F5NNANG5VEAAXB5ZEPSYSGAJOCCZ3OB5OBV7VUB) | `6486572` |
| `oracle_guard` | SEP-40 Multi-Oracle Median + Latching Circuit Breaker | [`CD2ZJTQ3OWTJW7OAVURWHYCRJSFWO2GQQFEBXX2X2ZSIDLWBVRYDGA2L`](https://stellar.expert/explorer/testnet/contract/CD2ZJTQ3OWTJW7OAVURWHYCRJSFWO2GQQFEBXX2X2ZSIDLWBVRYDGA2L) | `6486570` |
| `feed_a` | SEP-40 Price Feed A (`7` decimals) | [`CDURWZZG2X6LKZS66UVJPGTOOHKUJSUADM6MXNAR3UV2GSGWYFARVO74`](https://stellar.expert/explorer/testnet/contract/CDURWZZG2X6LKZS66UVJPGTOOHKUJSUADM6MXNAR3UV2GSGWYFARVO74) | `6486562` |
| `feed_b` | SEP-40 Price Feed B (`8` decimals) | [`CATY2HY4OB3YFRXZR6VRDDQF4QUHXRN3SCCYTWTFD3GNIS6FBEUKKKI3`](https://stellar.expert/explorer/testnet/contract/CATY2HY4OB3YFRXZR6VRDDQF4QUHXRN3SCCYTWTFD3GNIS6FBEUKKKI3) | `6486564` |
| `feed_c` | SEP-40 Price Feed C (`14` decimals, Reflector-style) | [`CDDDVXMF5THPO6QTLBYKUUVSEK5HK5MHSWPZECH7CYU73O33GKWFIZ7P`](https://stellar.expert/explorer/testnet/contract/CDDDVXMF5THPO6QTLBYKUUVSEK5HK5MHSWPZECH7CYU73O33GKWFIZ7P) | `6486565` |
| `tTBILL` | Regulated RWA Token (`allowlist_required=true`, `clawback_enabled=true`) | [`CCGIA4JWBOXMMFU5VJ6IWDOE3YHKGPFGEXBKUNPA3YOPLRIALLN2U2JJ`](https://stellar.expert/explorer/testnet/contract/CCGIA4JWBOXMMFU5VJ6IWDOE3YHKGPFGEXBKUNPA3YOPLRIALLN2U2JJ) | `6486567` |
| `tUSDC` | Settlement Stablecoin (`7` decimals) | [`CCVZC3A36U5YK2I6KMW3QAIWVT43HC7GO5IIO7X27OZ3TN6EHTZZWBDQ`](https://stellar.expert/explorer/testnet/contract/CCVZC3A36U5YK2I6KMW3QAIWVT43HC7GO5IIO7X27OZ3TN6EHTZZWBDQ) | `6486568` |

---

## Verified On-Chain Proof Transactions

| Scenario | Action | Ledger | Transaction |
|---|---|---|---|
| **1. LP Deposits** | `lp1` deposits 30,000 `tUSDC` (30,000 shares) | `6486597` | [`d07959fc…7cb313`](https://stellar.expert/explorer/testnet/tx/d07959fc3fcfd15c41318fc4d1a6df8616e8b1e06602c8ad410919dc477cb313) |
| **1. LP Deposits** | `lp2` deposits 20,000 `tUSDC` (20,000 shares) | `6486598` | [`d91a569d…9b5e8a`](https://stellar.expert/explorer/testnet/tx/d91a569da29ee1a0e59c7e90c274aec04c8ae2ff18b52791e03835f06f9b5e8a) |
| **2. 24/7 Redeem** | `holder` redeems 5,000 `tTBILL` → `5,199.46875 tUSDC` | `6486603` | [`25dc15bc…f7ddab`](https://stellar.expert/explorer/testnet/tx/25dc15bc7c8ed9e13e1bfe8ef96177c97306e8097c47186f98a8643764f7ddab) |
| **2. CAP-84 Muxed** | `redeem_muxed` 3,000 `tTBILL` → `3,119.68125 tUSDC` (`muxed_id=42001`) | `6486604` | [`0fb540fe…95a2d`](https://stellar.expert/explorer/testnet/tx/0fb540fec2b02bdccc9aa774ffa617ffcbf3dcf2ada0e46a428318102eb95a2d) |
| **3. Oracle Attack** | `feed_a` pushed +15% (`11988750`) | `6486608` | [`9317c29f…5d7b3`](https://stellar.expert/explorer/testnet/tx/9317c29fb2c8ea266b573d7c5d5ae0393ad02a855108f152376f0e411e05d7b3) |
| **3. Circuit Breaker** | `evaluate_and_trip()` latches breaker (`reason=2`, `spread_bps=1500`) | `6486609` | [`20420464…2203c`](https://stellar.expert/explorer/testnet/tx/20420464e90422e6e92098629bf90d07f8c7cf729ef39e26ab90bef50b12203c) |
| **3. Recovery** | `feed_a` restored & admin calls `reset_circuit_breaker()` | `6486612` | [`4e84031a…35d99`](https://stellar.expert/explorer/testnet/tx/4e84031ac7751e9f38352e2dbb4e00544761aadc50e903b9319aa5302f535d99) |
| **4. Issuer Clawback** | Issuer claws back 1,600 `tTBILL` (20%) from vault | `6486614` | [`f774f6e8…8ec32`](https://stellar.expert/explorer/testnet/tx/f774f6e89831b9f95c46dea0ffba4b236a15b159c45f9e0edea59eaf5758ec32) |
| **4. Reconciliation** | `reconcile_clawback()` books shortfall & auto-quarantines vault | `6486615` | [`adc3006b…589edc`](https://stellar.expert/explorer/testnet/tx/adc3006b653db60acf6cac1165ff0b2e31e6b1480f4c5c6ee5b91c8f61589edc) |
| **4. Quarantined Exit** | `lp2` withdraws 5,000 shares **while quarantined** → `4,168.085 tUSDC` | `6486616` | [`ccf24254…6f5c6`](https://stellar.expert/explorer/testnet/tx/ccf242546426e32eee9f8eea9e3bc648eb4271c652eba46ad2683a7f9e66f5c6) |
| **4. Quarantine Clear** | Admin calls `clear_quarantine()` after audit | `6486619` | [`f15f2fce…53861`](https://stellar.expert/explorer/testnet/tx/f15f2fce23582e59e62db429b7583d8c7d468b3028b439c4cc0c50f7f2a53861) |

---

## How to Run (Clone and Run It)

No environment variables, no secrets, no wallet. Everything below runs from a fresh clone:

```bash
git clone https://github.com/AndriyAmaro/clearexit && cd clearexit

python3 tools/check.py        # 1. audit the LIVE Testnet deployment (80 checks, stdlib only)
python3 tools/security_check.py   #    live security posture (12 controls)
node tools/web_runtime_check.mjs  #    dashboard read paths against live RPC (needs web/node_modules)
cargo test                    # 2. 48 Rust tests incl. 3 randomized invariant suites
cargo clippy --all-targets -- -D warnings
cargo build --target wasm32v1-none --release
cd web && npm ci && npm run dev   # 3. live dashboard locally (or just open the hosted one)
```

What each step proves: step 1 re-reads all 7 deployed contracts, re-verifies 32+ on-chain proof transactions via Horizon, and calls live `check_invariants()` and `get_safe_price()`; step 2 reproduces every claim made about clawback, oracle, and solvency behavior offline; step 3 talks to Soroban RPC and Horizon directly from your browser, no server of ours in between.

---

## Honest Scope & Disclosure

- **Testnet Regulated Token Simulation:** `tTBILL` and `tUSDC` are custom SEP-41 contracts deployed on Stellar Testnet to exercise real allowlist enforcement and issuer `clawback()` behavior deterministically. In production, `clearexit_vault` plugs directly into real Stellar Asset Contracts (SACs) for regulated RWAs and USDC.
- **CAP-84 `redeem_muxed` Design:** Because SEP-41 `transfer()` does not invoke a receiver callback on Soroban, custodians invoke `clearexit_vault::redeem_muxed(from, to: MuxedAddress, rwa_amount, min_usdc_out)` directly. The vault settles net `tUSDC` to the underlying G-account and emits `muxed_id: Option<u64>` in the `Redeemed` event.
- **Oracle Freshness Window:** Unit tests enforce `max_age_sec = 3600` (1 hour). The Testnet deployment uses `max_age_sec = 604800` (7 days) so judges auditing days after submission see live `3/3` fresh feeds without requiring a background cron keeper.
- **Oracle Independence (Testnet):** the three feeds are three instances of the same feed WASM operated by us, built to prove mixed-decimal (7/8/14) normalization, quorum, and breaker mechanics deterministically. They are not independent price sources. In production the guard takes its feeds from independent SEP-40 providers (for example Reflector-network feeds) with the same interface; the normalization, median, and breaker logic are unchanged.
- **Contract TTL:** Soroban state is archival, so TTL was extended on 2026-12-28 to the protocol maximum horizon: all 7 contract instances and code entries now show `live_until` at ledger 7,023,407-7,023,413 (535,000 ledgers, roughly 31 days past the extension), and the two persistent LP share entries sit at 7,023,428-7,023,429. Extension on Testnet is permissionless for the payer; the extension transactions were paid by a fresh funded account (`2e7acfba…`, `a64b1360…`, `19b73ce9…` and siblings) and `tools/check.py` prints the current `live_until` for every contract on each run. Refreshing the three feed timestamps before the submission deadline is required maintenance so the 7-day freshness window covers the judging period; it is on the pre-submission checklist.
- **Hackathon Originality:** All smart contracts, tests, deployment scripts, public auditor, and web dashboard were designed and built during **Stellar Hacks: Full Orbit (Dec 2026)**.

---

## Repository Layout

```text
contracts/
  price_feed/         # SEP-40 compatible price feed (configurable decimals)
  oracle_guard/       # Mixed-decimal median aggregator + latching circuit breaker
  regulated_token/    # SEP-41 regulated RWA token with allowlist & issuer clawback
  clearexit_vault/    # 24/7 redemption vault, CAP-84 redeem_muxed, clawback reconciliation
deployment/
  testnet.json        # Verbatim Testnet manifest (7 contracts + 4 scenario proofs)
scripts/
  deploy_testnet.sh   # Reproducible end-to-end Stellar Testnet deployment & proof runner
tools/
  check.py            # Zero-dependency public Testnet auditor (80 checks)
web/                  # Zero-wallet Vite + React + TypeScript live dashboard (GitHub Pages)
SECURITY.md           # Threat model and invariant specification
```
