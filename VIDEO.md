# ClearExit Demo Video Script (target 2:30, hard cap 3:00)

Record the live dashboard at https://andriyamaro.github.io/clearexit/ and Stellar Expert in a second tab. Narration in American English, first person plural. Every number spoken is on screen at that moment.

| Time | Screen | Narration |
|---|---|---|
| 0:00-0:20 | Dashboard hero, live telemetry loading | "Tokenized Treasuries settle T+1 on weekdays. Crypto collateral moves 24/7. When a weekend margin call hits, the holder is stranded until Monday. ClearExit is the 24/7 exit, live on Stellar Testnet." |
| 0:20-0:45 | KPI cards: tUSDC reserve, tTBILL inventory, invariants 5/5 | "LP stablecoin liquidity sits in front of the vault. Five on-chain invariants hold right now, read directly from Soroban RPC. No wallet, no server: this page talks to the chain." |
| 0:45-1:10 | Oracle feeds grid (7, 8, 14 decimals), median $1.0425, spread 0 bps | "Three feeds report the same price in seven, eight, and fourteen decimals. The guard normalizes them on-chain and takes the median. When we pushed one feed up fifteen percent, the circuit breaker latched at fifteen hundred basis points and redemptions stopped." |
| 1:10-1:35 | Redemption simulator: type 3,000 tTBILL, live quote appears | "This is a live quote from the vault itself, simulated against Testnet. Three thousand tTBILL, net payout in tUSDC, fee to the LPs, reserve floor respected. Custodians settle through a muxed address, and the event carries the sub-account ID for automatic reconciliation." |
| 1:35-2:05 | Proof Explorer: clawback scenario, Stellar Expert tx ccf24254 | "The part no naive vault survives: the issuer clawed back twenty percent of the vault's Treasuries. ClearExit reconciled the shortfall, quarantined itself, and this LP still withdrew four thousand one hundred sixty-eight tUSDC while quarantined. Clawback cannot brick the exit." |
| 2:05-2:30 | Click Run Live Audit, checks go green; end on terminal `python3 tools/check.py`, 74/74 | "Do not trust this video. Open the dashboard and run the audit yourself, or run this one command: seventy-four checks against the live chain. ClearExit. Settle any hour. Survive the clawback." |

## Recording notes

- Refresh the dashboard once before recording so the ledger number is current.
- Keep the Stellar Expert tab pre-opened on tx `ccf242546426e32eee9f8eea9e3bc648eb4271c652eba46ad2683a7f9e66f5c6`.
- If the audit takes more than 10 seconds on camera, cut to the completed green state; do not speed up the terminal shot.
- Captions: burn in the narration text; judges may watch muted.
