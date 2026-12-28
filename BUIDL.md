![ClearExit logo](https://raw.githubusercontent.com/AndriyAmaro/clearexit/main/docs/logo.png)

# ClearExit

**Tagline:** 24/7 oracle-guarded, clawback-safe RWA redemption vault on Stellar Protocol 30 (Bell)

**Open theme, what we built:** a live Stellar Testnet system of 4 Soroban contracts (7 deployed instances) that lets a holder of a regulated, clawback-enabled tokenized Treasury token redeem instantly into USDC any hour of any day, at a price defended by a 3-feed mixed-decimal SEP-40 median oracle with a latching circuit breaker, settled to custodians through Protocol 30 CAP-84 muxed addresses, and that keeps LP money exitable even after the issuer claws tokens back from the vault.

- Repo (public, MIT): https://github.com/AndriyAmaro/clearexit
- Live zero-wallet dashboard: https://andriyamaro.github.io/clearexit/
- Demo video (1:41, synthetic narration, burned-in captions): https://github.com/AndriyAmaro/clearexit/releases/tag/demo-video
- 1-command public auditor (no wallet, no dependencies): `python3 tools/check.py` → `80/80 checks passed`
- Vault on Stellar Expert: https://stellar.expert/explorer/testnet/contract/CC2YBXN2POVVHX4W5F5NNANG5VEAAXB5ZEPSYSGAJOCCZ3OB5OBV7VUB

## The problem

Tokenized U.S. Treasuries and money-market funds (over $15B on-chain as of late December 2026, per RWA.xyz market tracking at https://app.rwa.xyz/treasuries) settle T+1 on weekdays. Stablecoins and crypto collateral move 24/7. A weekend margin call strands the institutional holder until Monday. On Stellar there is a second, quieter trap: regulated RWA issuers use native allowlist and `AUTH_CLAWBACK_ENABLED` controls. When an issuer claws tokens back from a naive DeFi vault, the vault's actual balance drops below its internal accounting and the share math bricks permanently, trapping LP funds. Both failure modes are live on Stellar today, and neither is solved by a generic vault that assumes tokens only move when users move them.

## What ClearExit does (all live on Testnet, all proven below)

1. **Instant 24/7 redemption.** LPs deposit tUSDC and receive shares. Holders redeem tTBILL for tUSDC instantly against that liquidity, with a configurable 10% reserve floor and a 25 bps fee to LPs. First-depositor donation inflation is neutralized; a live quote is available through `preview_redeem` and the dashboard simulator.
2. **Mixed-decimal SEP-40 oracle guard.** Three independent feeds report the same NAV in 7, 8, and 14 decimals (the 14-decimal shape mirrors Reflector-style feeds). The guard normalizes all three to 7 decimals on-chain, takes the median under a 2-of-3 quorum with staleness checks, and latches a permissionless circuit breaker when the spread exceeds 200 bps. Redemptions read `check_and_get_price`, so a manipulated or stale price cannot settle.
3. **Protocol 30 CAP-84 muxed settlement.** Custodians and exchanges call `redeem_muxed` with a `MuxedAddress`: net tUSDC lands on the single pooled G-account, and the `Redeemed` event carries `muxed_id: Option<u64>` so the back office reconciles sub-accounts automatically, with no per-client gas accounts.
4. **Non-brickable clawback reconciliation.** Anyone can call `reconcile_clawback()`: it measures booked versus actual RWA, books the shortfall, and auto-quarantines the vault when cumulative losses pass the threshold. Quarantine stops new redemptions, never LP exits: withdrawals stay pro-rata and unstoppable while quarantined. That invariant is fuzz-tested and proven on-chain below.

## Three tracks of the 2026 mixtape, connected

Full Orbit is about building with what Stellar shipped in 2026. ClearExit connects three tracks in one system: real-world assets at scale (the redemption and clawback-survival layer regulated RWAs need to work as collateral), better data (a SEP-40 oracle guard with mixed-decimal normalization and a latching breaker, behind the interface the 2026 providers publish to), and the Bell protocol upgrade (Protocol 30 contracts settling custodian exits through CAP-84 muxed accounts). The SDF's own stated 2027 agenda is putting assets to work as collateral, in repo, and in payments; collateral only works if it can exit at a trustworthy price on a Saturday.

## Verify in 10 minutes

Claims you cannot confirm count as not made, so every claim here has a public proof:

1. Open the live dashboard and click **Run Live Audit**: it re-queries Soroban RPC and Horizon from your browser. Expected: invariants `5/5 HOLD`, median `$1.0425`, spread `0 bps`, `3/3` fresh feeds.
2. Run `python3 tools/check.py` locally. Expected tail: `80/80 checks passed`, `RESULT: PASS`. It re-reads all 7 contracts and re-verifies 30+ recorded transactions.
3. Spot-check the CAP-84 muxed redemption tx `0fb540fec2b02bdccc9aa774ffa617ffcbf3dcf2ada0e46a428318102eb95a2d` (3,000 tTBILL → 3,119.68125 tUSDC, event `muxed_id=42001`) and the quarantined LP exit tx `ccf242546426e32eee9f8eea9e3bc648eb4271c652eba46ad2683a7f9e66f5c6` (4,168.085 tUSDC out while quarantined).

Four on-chain scenarios are recorded end to end in `deployment/testnet.json`: LP deposits (50,000 tUSDC), standard and muxed redemptions, a +15% oracle attack that tripped the breaker at 1500 bps spread and blocked redemption (`Error(Contract, #5)`), and a 20% issuer clawback (1,600 tTBILL) that reconciled, quarantined, let LP2 exit, and cleared.

![ClearExit live dashboard](https://raw.githubusercontent.com/AndriyAmaro/clearexit/main/docs/dashboard.png)

## The pains nobody puts in the demo

Beyond the happy path, ClearExit is tested against the corners that actually destroy institutional money: salami clawbacks sliced small enough to evade per-event alarms (quarantine tracks cumulative loss), the 10,000,000x mispricing from reading a 14-decimal feed as 7 decimals (all feeds normalized on-chain before the median), incident pauses that freeze LP exits and start bank runs (pause and quarantine here never block withdrawals, and `settle_rwa` restores liquidity during quarantine), dust redemptions that round the LP fee to zero (the fee rounds up), first-depositor donation inflation (priced against oracle NAV, immune by construction), future-dated feed timestamps that fake freshness forever (ignored outright, with an exact 200/201 bps breaker boundary), and Soroban's silent state expiry (this deployment's TTL extended to the protocol maximum on Dec 28, and printed by the auditor on every run). Each one is a named test in the repo or a transaction on Testnet, detailed in the README section of the same name.

## How we score ourselves against the rubric

- **Working product (30):** 7 contracts live on Stellar Testnet, 4 complete scenarios executed on-chain with hashes, a zero-wallet live dashboard (telemetry, redemption simulator via `simulateTransaction`, one-click browser auditor), and an 80-check public auditor that passes right now.
- **Innovation (25):** to our knowledge no other Stellar vault combines mixed-decimal (7/8/14) SEP-40 median normalization with a latching breaker, CAP-84 muxed redemption settlement with on-event sub-account tags, and clawback reconciliation that cannot brick LP exits. The clawback path is the point: on Stellar, clawback is a legal requirement for regulated RWAs, not an edge case. The field in this hackathon clusters on payments, escrow, and agent payment guards; those guard or move payments, but none provides redemption liquidity for a regulated asset that survives its own issuer. That empty lane is where ClearExit sits.
- **Market fit (25):** the buyer is the custodian, exchange, or market maker holding tokenized Treasuries as collateral who needs a weekend exit at an auditable price, settled to an omnibus account. This is the SDF's stated 2027 agenda in its December 21, 2026 year in review: after RWA issuance on Stellar grew from $869M to over $6B in 2026, the network's next phase is putting assets to work as collateral, in repo, and in payments, showcased by a repo that rolled 72 times through one weekend. The blockers institutions name are reliable pricing data, liquidity depth, and instant exits at a market-set price; ClearExit maps one mechanism to each (guarded SEP-40 median, LP depth with reserve floor, 24/7 CAP-84 redemption). In production the two test tokens are swapped for the real SACs of the RWA and USDC; vault, guard, and reconciliation logic are unchanged.
- **Code quality (20):** 48 Rust tests (45 unit plus 3 randomized invariant suites covering solvency across 200 random ops, zero successful redemptions under 100 attacked or stale oracle states, and no-brick behavior across 50 random clawback scenarios), zero Clippy warnings, `cargo fmt` clean, 3-job CI green (contracts, web, live Testnet audit), reproducible deploy script, and a written threat model in `SECURITY.md`.

## The organizers' own ideas, built

The Full Orbit ideas page suggests a "Price guard" (median of two or three oracles, refuse stale or divergent prices) in its mild tier and a clean way to exit a tokenized asset in its medium tier. ClearExit composes both, plus the layer regulated assets cannot live without: clawback survival. The guard consumes the real external oracle today, not only our test feeds: a second guard instance (`CBK6OAVRJXKIZSJABVKPF3O76PLPZXQPWUWAOHVI56CSR6XTR3B7M6SI`) medians the live Reflector SEP-40 feed (14 decimals) with our 7 and 8-decimal feeds, normalized on-chain (median $0.1091935, spread 0 bps, 3/3 fresh at proof time; manifest `deployment/reflector-proof.json`, re-verified by `tools/check.py` on every run).

## Real protocol SAC proof (second deployment, Dec 28)

A second complete stack runs the same vault code with the settlement leg wired to the real native XLM Stellar Asset Contract (protocol-deployed SAC `CDLZFC3S…HHGCYSC`). An LP deposited 5,000 native XLM through that SAC (tx `c7960925be18a3edbe55e866b2716510c20460e0710875f274ba8ea47b2341b9`) and a holder redeemed 1,000 tTBILL for 1,039.89375 native XLM (tx `d6262949b73691614e656740a3d80bedaedad1948148309604d0fd4397e41cb8`). Manifest: `deployment/sac-proof.json` in the repo. The RWA leg remains our regulated test token; a real issuer SAC requires that issuer's allowlist onboarding.

## Honest limits

Testnet only. `tTBILL` and `tUSDC` are our own SEP-41 test contracts built to exercise real allowlist and issuer clawback behavior deterministically; production swaps in real SACs. The three price feeds are instances of the same feed contract operated by us: they prove mixed-decimal normalization, quorum, and breaker mechanics, and are not independent price sources (production uses independent SEP-40 providers such as Reflector feeds behind the same interface). The Testnet oracle freshness window is 7 days so judges auditing days later still see 3/3 fresh feeds without a keeper cron; unit tests enforce the production 1-hour window, and the feed timestamps are refreshed before the deadline so the window covers judging. Soroban contract TTL is extended before the deadline (permissionless on Testnet for any funded payer; the command is documented in the README). LP liquidity is supplied by two test accounts, and fee and floor parameters are governance-tunable behind a timelock, not yet tuned by a market. No partner, LOI, or production user is claimed.

## Run it

```bash
python3 tools/check.py        # audit the live Testnet deployment (80 checks)
cargo test                    # 48 tests incl. 3 invariant suites
cd web && npm ci && npm run dev   # live dashboard locally
```

Built during Stellar Hacks: Full Orbit (Dec 14-29, 2026) by Andri Amaro (TRIER COMUNICACAO LTDA, Brazil) with AI assistance declared. MIT licensed.
