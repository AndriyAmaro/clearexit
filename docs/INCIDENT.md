# ClearExit Incident Runbook

What happens, who acts, and in what order when something goes wrong. Every step names the contract call and the on-chain evidence it leaves. This runbook was executed for real on Stellar Testnet in scenario 3 (oracle attack) and scenario 4 (issuer clawback); transaction hashes are in `deployment/testnet.json`.

## 1. Oracle manipulation or stale feeds

Signal: any feed diverges so the normalized spread exceeds 200 bps, or fresh feeds drop below quorum.

1. Anyone calls `oracle_guard.evaluate_and_trip()`. It is permissionless on purpose: the first observer latches the breaker, no admin key ceremony while the price is wrong.
2. Effect: redemptions read `check_and_get_price()` and reject (`Error(Contract, #5)`). LP withdrawals are not affected; they do not depend on the oracle.
3. Operator publishes corrected prices (`set_price` on the affected feed, updater key).
4. Admin calls `oracle_guard.reset_circuit_breaker()` only after the median is sane again. The reset result includes the recomputed median and spread, so the decision is auditable.
5. Evidence: Trip and CircuitBreakerReset events, plus the rejected redemption simulation. On-chain rehearsal: txs `9317c29f…`, `20420464…`, `4e84031a…`.

## 2. Issuer clawback hits the vault

Signal: issuer calls `clawback()` on the RWA token against the vault (compliance action, court order, sanctions hit).

1. Anyone calls `clearexit_vault.reconcile_clawback()`. It measures booked versus actual RWA, books the shortfall, and emits `ClawbackReconciled`. If cumulative loss since the last reset crosses `quarantine_bps` (5%), the vault quarantines itself in the same call.
2. Effect of quarantine: new redemptions and new deposits stop. LP `withdraw_usdc()` stays open, pro-rata, always. `settle_rwa()` also stays open so an authorized settler can restore liquidity during the incident.
3. Operator communicates the shortfall from the `ClawbackReconciled` event (amounts are on-chain, not estimated).
4. Admin calls `clear_quarantine()` after reviewing the reconciled books. The reset starts a fresh cumulative window.
5. Evidence: Clawback, ClawbackReconciled, QuarantineTriggered, the LP exit during quarantine, QuarantineCleared. On-chain rehearsal: txs `f774f6e8…`, `adc3006b…`, `ccf24254…`, `f15f2fce…`.

## 3. Admin needs to pause entries

Signal: suspected exploit in progress, upstream incident, or legal hold.

1. Admin calls `set_paused(true)`. Deposits and redemptions stop.
2. LP withdrawals deliberately do not stop. A pause that traps LP money converts an incident into a bank run; that failure mode is designed out, and `tools/security_check.py` reports the pause state live.
3. Unpause with `set_paused(false)` after the review. Parameter changes during an incident still go through the two-step timelock; there is no emergency backdoor, and that is intentional.

## 4. Contract state approaches archival expiry

Signal: `tools/check.py` prints every contract's `live_until` on each run; `tools/security_check.py` fails when vault TTL headroom drops under 14 days.

1. Anyone with a funded account extends TTL (permissionless for the payer on Testnet): Soroban `extendFootprintTtl` on the instance and code entries, plus the persistent LP share entries.
2. This deployment was extended on 2026-12-28 to the protocol maximum (~31 days at extension time). The independent v2 stack refreshes through `tools/refresh_feeds.mjs` and the same extension path.

## 5. Feed timestamps age out

Signal: oracle freshness falls (dashboard shows feed ages climbing; `get_safe_price` fresh count drops).

1. Updater republishes the same prices with a current timestamp (`set_price` per feed). For the v2 stack: `node tools/refresh_feeds.mjs` with the project key outside the repo.
2. If quorum is lost, the breaker behavior of section 1 applies until feeds are fresh again. Redemptions fail closed, never at a stale price.
