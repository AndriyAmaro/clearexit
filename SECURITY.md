# ClearExit Security & Threat Model

Incident response, step by step with the on-chain rehearsal hashes: [`docs/INCIDENT.md`](docs/INCIDENT.md).

ClearExit is designed for institutional Real-World Asset (RWA) liquidity on **Stellar Protocol 30 (Bell)** where regulated tokens carry native issuer controls (allowlists and clawbacks) and off-chain NAV feeds can diverge or go stale.

## Core Solvency Invariants

Every state-mutating path in `clearexit_vault` preserves five on-chain invariants verifiable at any ledger via `check_invariants()`:

1. `usdc_solvent`: `actual_usdc >= booked_usdc`
2. `rwa_solvent`: `actual_rwa >= booked_rwa`
3. `non_negative_books`: `booked_usdc >= 0 && booked_rwa >= 0 && total_shares >= 0`
4. `no_unreconciled_clawback`: `actual_rwa >= booked_rwa && actual_usdc >= booked_usdc` (no unbooked issuer clawback shortfall)
5. `all_hold`: conjunction of (1)–(4), enforced by 3 randomized invariant fuzz suites in `cargo test` and checked live on Testnet by `python3 tools/check.py`.

## Threat Model & Mitigations

| Threat Vector | Attack / Failure Mode | ClearExit Mitigation |
|---|---|---|
| **Single-Feed Oracle Manipulation** | A compromised or flash-manipulated feed pushes NAV +15% to drain the vault's USDC reserve at an inflated price. | `oracle_guard` requires a configurable quorum (e.g., 2/3) of independent SEP-40 feeds, normalizes mixed decimals (7, 8, 14 → 7), computes the median, and trips a latching circuit breaker whenever `(max - min) / median > max_deviation_bps` (default 200 bps). Permissionless `evaluate_and_trip()` lets any observer latch the breaker immediately. |
| **Stale Oracle Feeds** | Weekend or API outage leaves stale NAV prices on-chain while market value drops. | Feeds older than `max_age_sec` are excluded from quorum. If fresh feeds drop below `quorum`, `check_and_get_price()` rejects redemptions and `evaluate_and_trip()` latches the circuit breaker (`reason = 1`). |
| **Issuer Clawback Bricking Vaults** | Regulated Stellar RWA issuers (`AUTH_CLAWBACK_ENABLED`) claw back tokens from the vault, causing `actual_balance < booked_balance` and permanently breaking naive DeFi share math or locking LP withdrawals. | Permissionless `reconcile_clawback()` detects `actual < booked`, writes down `booked` to `actual`, records the loss in `ClawbackReconciled`, and automatically quarantines new redemptions when loss exceeds `quarantine_bps` (default 5%). **Crucially, LPs can always call `withdraw_usdc()` pro-rata even while quarantined or paused** — exits are never bricked. |
| **Salami-Slicing Clawbacks** | Multiple small clawbacks (e.g., 2% each) attempt to stay below a single-event 5% quarantine threshold. | `clearexit_vault` tracks cumulative `clawback_since_reset` against `peak_since_reset` until an admin explicitly calls `clear_quarantine()`. Cumulative losses crossing `quarantine_bps` still trigger automatic quarantine. |
| **ERC-4626-Style Donation Inflation** | An attacker donates tokens directly to the vault to inflate share price and steal from the first or subsequent LPs. | Accounting uses explicit internal `booked_usdc` / `booked_rwa` ledgers rather than raw `token.balance()`, plus `MIN_DEPOSIT_USDC` bounds and pro-rata share math. Direct token donations cannot manipulate share pricing or drain existing LPs. |
| **Sudden Governance Parameter Rug** | Compromised admin instantly raises fees to 5% or lowers liquidity floors to drain LPs. | Parameter updates (`fee_bps`, `quarantine_bps`, `min_liquidity_bps`) require a two-step timelock (`propose_params` → wait `timelock_sec` → `execute_params`), bounded by hard on-chain caps (`MAX_FEE_BPS = 500`, `MAX_QUARANTINE_BPS = 5000`, `MAX_MIN_LIQUIDITY_BPS = 5000`). Admin transfer is two-step (`propose_admin` → `accept_admin`). |
| **Liquidity Drain / Bank Run** | A single large redemption drains 100% of USDC, leaving no buffer. | `min_liquidity_bps` (default 1000 bps / 10%) enforces a hard post-redemption USDC reserve floor on `redeem` and `redeem_muxed`, while LP `withdraw_usdc` remains unrestricted pro-rata. |

## Governance: Demo Timelock Now, Institutional Shape Named

The Testnet vault runs `timelock_sec = 60` on purpose: a judge can watch `propose_params` and `execute_params` complete in one sitting instead of waiting a day to verify the mechanism exists. The mechanism is the production one (two-step propose and execute, hard caps on every parameter, two-step admin transfer); only the delay is shortened for the demo. The production deployment changes two things, neither of which needs new contract code: the admin address becomes a native Stellar multisig account (threshold-weighted signers, which Soroban sees as one `Address`), and `timelock_sec` is initialized at 24-72 hours. A single-key admin with a 60-second timelock is a testnet convenience, and this document says so before a judge has to point it out.

## Live Security Posture (Run It)

Security posture is not a document claim here; it is measured against the live deployment, with zero dependencies and no wallet:

```bash
python3 tools/security_check.py   # 12 live controls: invariants, breaker, quarantine,
                                  # fee cap, timelock, reserve floor, oracle quorum,
                                  # clawback accounting, contract TTL headroom
python3 tools/check.py            # full 80-check public auditor (transactions, events, SAC, Reflector)
```

Operations are watched by `node tools/keeper.mjs` (one pass, or `--loop` with `KEEPER_INTERVAL_MIN`): it reports feed age and contract TTL headroom for both deployments, refreshes the independent stack's feeds past 6 days, and extends its TTL under 20 days of headroom, logging every action. The official stack is monitored read-only; its keys stay with the deployer.

CI runs three security gates on every push (`.github/workflows/security.yml`): gitleaks secret scanning, `cargo audit` over the Rust dependency graph, and `npm audit` over the web dashboard. Contract code has no admin backdoor beyond the two-step, timelocked governance documented above, and no upgrade mechanism: the deployed WASM is the final code for this deployment, which `tools/check.py` pins by hash on every run.

## Reporting a Vulnerability

This repository is an open-source hackathon prototype deployed on Stellar Testnet. If you discover a security issue in the contracts or auditor, please open a GitHub Security Advisory or issue on `AndriyAmaro/clearexit`.
