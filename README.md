<div align="center">

# ClearExit

### Cash out a tokenized Treasury on a Sunday, on Stellar

[![CI](https://github.com/AndriyAmaro/clearexit/actions/workflows/ci.yml/badge.svg)](https://github.com/AndriyAmaro/clearexit/actions/workflows/ci.yml)
[![Heartbeat: redeems for real twice a day](https://github.com/AndriyAmaro/clearexit/actions/workflows/heartbeat.yml/badge.svg)](https://github.com/AndriyAmaro/clearexit/actions/workflows/heartbeat.yml)
[![Stellar Protocol 30](https://img.shields.io/badge/Stellar-Protocol%2030-7b4dc4)](https://stellar.expert/explorer/testnet/contract/CASCIV6KGGAKVFO5KOHPFSBL7OJOUG3V6JC5J4CNTD23HJVQQ2HQ3MIR)
[![Tests: 70](https://img.shields.io/badge/contract%20tests-70-23784a)](#tested-like-it-matters)
[![License: MIT](https://img.shields.io/badge/license-MIT-555)](LICENSE)

**[Try it live, no wallet](https://andriyamaro.github.io/clearexit/)** &nbsp;|&nbsp;
[For the judges](#what-the-judges-asked-for-and-where-it-is) &nbsp;|&nbsp;
[The problem](#the-problem) &nbsp;|&nbsp;
[On the ledger](#on-the-ledger) &nbsp;|&nbsp;
[When something breaks](#when-something-breaks) &nbsp;|&nbsp;
[Run it](#run-it)

</div>

**What it does, in four lines:** liquidity providers fund a vault with USDC; a holder of a tokenized fund redeems against it in one transaction, any day, at a
guarded oracle price; a custodian can have each client paid by number inside one account; and when the token's issuer freezes it or claws it back,
the loss is booked in the open and **every liquidity provider can still leave with its share**, even one the issuer never approved.

<table>
  <tr><td align="right"><b>~4&nbsp;s</b></td><td>from signing to USDC in the account, any hour of any day (3.8 to 4.8 s in our last four runs; <a href="https://andriyamaro.github.io/clearexit/">time your own</a>)</td></tr>
  <tr><td align="right"><b>0</b></td><td>wallets needed to try it: the page signs real Testnet transactions with a throwaway account</td></tr>
  <tr><td align="right"><b>3</b></td><td>roles you can play: the holder, the LP the issuer never approved, and the issuer who tries to trap an LP</td></tr>
  <tr><td align="right"><b>2&nbsp;/&nbsp;3</b></td><td>price feeds must be fresh and all fresh feeds within 2% of each other, or the vault refuses to price</td></tr>
  <tr><td align="right"><b>92&nbsp;/&nbsp;92</b></td><td>public checks pass in <code>tools/check.py</code>, which rebuilds the vault's books from ledger events and trusts nothing in this repository</td></tr>
  <tr><td align="right"><b>2×&nbsp;a&nbsp;day</b></td><td>a robot with no keys redeems for real, tries to trap an LP, and pays the contracts' storage rent (<a href="https://github.com/AndriyAmaro/clearexit/actions/workflows/heartbeat.yml">log</a>)</td></tr>
</table>

<p align="center">
<a href="https://andriyamaro.github.io/clearexit/"><img src="docs/dashboard.png" width="860" alt="The ClearExit page after a visitor played the issuer: it deployed its own token and vault, took 200 tokens back, froze the other 300, and the liquidity provider was still paid 480.05 tUSDC. Each step links to its transaction."></a>
<br><sub>A visitor with no wallet plays the issuer: claws back, freezes, and still cannot trap the liquidity provider. Every line is a real transaction.</sub>
</p>

## Check it in 5 minutes

1. **Be the issuer.** Open the [live page](https://andriyamaro.github.io/clearexit/), choose *I am the issuer, and I want my tokens back*, press the button. It deploys a token and a
   vault that belong to you, you claw back 200 of its 500 tokens and freeze the rest, and the LP is paid anyway. The other two tabs redeem 100 tTBILL and take an unapproved LP in and out.
2. **Audit it.** `python3 tools/check.py` (standard library only, no key, about 40 seconds). It ends with `92/92 checks passed`.
3. **Rebuild it.** `stellar contract build && python3 tools/check.py --wasm target/wasm32v1-none/release` proves the live contracts run the code you just read. CI does this on every push.
4. **Read the two files that matter:** the vault, [`clearexit_vault/src/lib.rs`](contracts/clearexit_vault/src/lib.rs), and the ten bugs we found in our own first version, [`regressions.rs`](contracts/clearexit_vault/src/regressions.rs).

**Limits, stated plainly.** This is Testnet only and unaudited. tTBILL and tUSDC are our own test tokens, and joining the tTBILL allowlist is one click, a stand-in for an issuer's KYC. The
three tTBILL feeds run separate contracts but we operate all of them, so they show the guard at work, not independent data. A [second vault](#real-infrastructure) with the same code
uses the network's real XLM asset contract and the real Reflector oracle. No issuer or liquidity provider has committed to this.

## What the judges asked for, and where it is

| Asked for | Where it is |
|:--|:--|
| **Working product** (30) | the [live page](https://andriyamaro.github.io/clearexit/) runs complete journeys with real transactions, no wallet and no server; nine contracts on Testnet; a [robot](.github/workflows/heartbeat.yml) repeats the journeys twice a day; [`check.py`](tools/check.py) audits all of it from public data |
| **Innovation** (25) | [**claims**](#how-an-lp-leaves-a-frozen-vault): a freeze or an allowlist can delay an LP's tokens but never take them, and a later clawback is shared by everyone still exposed; [**attested NAV**](#a-price-for-sunday): Friday's NAV earns its yield until it expires, so Sunday has an honest price; [proofs that outlive RPC history](#proofs-that-do-not-expire) |
| **Market fit** (25) | [the problem](#the-problem), from the issuers' own documents: business-day redemption windows on one side, and lending pools with no answer to a clawback on the other |
| **Code quality** (20) | four small contracts, 70 tests including randomized runs that check who owns every unit, clippy with warnings denied, reproducible WASM, and [our own bugs on display](#ten-bugs-we-found-in-ourselves) |

## The problem

**The holder.** Tokenized funds trade around the clock and redeem in office hours. Franklin Templeton's BENJI, whose main chain is Stellar, takes requests at any time and
[processes them only in business hours on business days](https://www.franklintempleton.com/forms-literature/download-preview/9001-P). Redeeming Ondo's USDY on Stellar is
[manual, reviewed one by one, with a $5,000 minimum](https://docs.ondo.finance/general-access-products/usdy/minting-and-redeeming.md). A margin call on a Saturday does not wait.

**The liquidity provider.** Someone has to hold cash against those tokens on a Sunday, and on Stellar the tokens answer to their issuer: it can freeze an account, refuse one, or claw a balance back. The
[Blend v3 proposal](https://github.com/zenith-protocols/blend-v3-proposal) says what that does to a pool today: v2 has no accounting for a clawback, so the last to withdraw absorb the loss. Money that can be trapped does not come.

**Why now.** The Stellar Development Foundation reports real-world assets on the network going [from $869M to more than $6B during 2026](https://stellar.org/blog/foundation-news/stellar-2026-year-in-review), and
wants them used as collateral and in payments next. Instant exits for tokenized Treasuries already exist on Ethereum: RedStone Settle does it for Midas, and [calls Soroban a future step](https://www.redstone.finance/research/next-phase-rwa-stellar-2026/).

**Who uses it.** Custodians and desks redeeming for clients; market makers who earn the 0.25% fee and restock the vault at NAV; issuers who want weekend liquidity without giving up their compliance controls.

## How it works

```mermaid
sequenceDiagram
    autonumber
    participant LP as Liquidity provider
    participant V as ClearExit vault
    participant G as Oracle guard
    participant H as Holder or custodian
    participant D as Desk
    LP->>V: deposit_usdc: shares at NAV
    H->>V: redeem_muxed(tokens, client number, minimum)
    V->>G: safe price?
    G-->>V: median of fresh feeds, or a refusal
    V->>H: USDC in the same transaction, event names the client
    D->>V: settle_rwa: USDC in, tokens out at NAV
    Note over V: issuer claws back or freezes
    V->>V: reconcile_clawback: loss booked, vault quarantined (anyone can call)
    LP->>V: withdraw_pro_rata: always open
    V->>LP: USDC now, tokens now or as a claim
```

### How an LP leaves a frozen vault

A pool that holds a regulated token owes each LP some cash and some tokens. If the token refuses to move, most designs either lock the LP in or make it give up the tokens. ClearExit splits the two:

- **Cash leaves at once.** Withdrawals ignore the pause, the quarantine and the oracle.
- **Tokens leave if they can.** If the transfer is refused, they become a **claim**: set aside from the pool, in the LP's name.
- **The claim has two ways out.** `claim_rwa` delivers it to an account the issuer accepts, such as the LP's custodian. `redeem_claim` sells it to the vault for USDC, for an LP that will never be approved.
- **Nobody escapes a clawback by leaving first.** The issuer takes tokens from one balance, so the loss is split between the pool and the claims in proportion.

### A price for Sunday

A fund strikes its NAV on business days. A feed that repeats Friday's number looks stale by Sunday; a feed that stamps it as new is lying. `attest_nav` publishes the NAV with its yield and an **expiry**: the
price accrues by the second and stops being valid on time. Superstate's oracle for USTB [works on the same idea](https://docs.superstate.com/investors/tokenized-funds/nav-income-and-yield.md) on Ethereum. The
[guard](contracts/oracle_guard/src/lib.rs) then reads every SEP-40 feed, puts 7, 8 and 14 decimals on one scale, drops the stale and the broken, and gives a median only with a quorum in agreement. Anyone can trip its breaker when feeds
disagree; only a healthy set of feeds lets the admin reset it.

### Stellar pieces it depends on

| Piece | What it does here |
|:--|:--|
| CAP-84 muxed addresses in contracts | a custodian redeems for client 42001 into one shared account, and the event carries the number |
| Clawback, freeze and allowlist | the reason the vault is built this way: it survives all three |
| SEP-40 oracles | the guard reads any provider with the standard interface, and does read Reflector |
| SEP-41 and the Stellar Asset Contract | the vault takes any asset; the live one holds XLM through the protocol's own contract |
| Storage rent anyone can pay | why the robot needs no keys to keep the deployment alive |

## On the ledger

| What happened | Transaction |
|:--|:--|
| Two LPs fund the vault with 30,000 and 20,000 tUSDC | [`21b1f610…`](https://stellar.expert/explorer/testnet/tx/21b1f610041d1bd5e2095acbf3aa65d528dc314a5ebf17b504b70ca67ae65b62) [`d199bd56…`](https://stellar.expert/explorer/testnet/tx/d199bd56fe1560264d3552e336bee732411885467e10c68aa604beed495487c1) |
| 5,000 tTBILL redeemed for 5,199.4692487 tUSDC | [`7dbf02c5…`](https://stellar.expert/explorer/testnet/tx/7dbf02c5d19f265d3d07c3ef321eb6714f7b2998e24d471a2a3e4d7fe3728649) |
| 3,000 tTBILL redeemed for 3,119.6815492 tUSDC, to client 42001 of a shared account | [`ac54bd09…`](https://stellar.expert/explorer/testnet/tx/ac54bd0939b48479814439bd1b50536ac5d3f58dd79f63b1417a007b95e08ffc) |
| One feed is pushed 15% up; an account with no role trips the breaker; it resets once the feeds agree | [`626c19d4…`](https://stellar.expert/explorer/testnet/tx/626c19d47497fc3d9573c99f38926b6401942ac25f3ea0fd6fd0b316176764ef) [`0574a221…`](https://stellar.expert/explorer/testnet/tx/0574a221a125b3335e375cd9da0aedb61f08528d08d7e048ae45e08178e4b647) [`cd968a13…`](https://stellar.expert/explorer/testnet/tx/cd968a133d9a96660399b029047983e3d43d6869a7fc12aba3bc5d815b584df6) |
| **The issuer claws back** 1,600 of the vault's 8,000 tTBILL; the loss is booked and the vault quarantined | [`76782b67…`](https://stellar.expert/explorer/testnet/tx/76782b6774fb445d418500b0eea40cd6236e5ef01ee7a8ddb1cb41bee36f0075) [`7cd9f8bd…`](https://stellar.expert/explorer/testnet/tx/7cd9f8bdd5d1492bf68a9f37c2376ab9b63f7451ff998a597a4810772876208c) |
| An LP that may not hold tTBILL leaves during the quarantine: 16,672.3396808 tUSDC at once, 2,560 tTBILL kept as its claim | [`ade4fbf8…`](https://stellar.expert/explorer/testnet/tx/ade4fbf87601f15f220eac5bda84a8d3b934bff4235ca780d1387a5917a224b0) |
| It then sells the claim for 2,662.128 tUSDC | [`feaa211c…`](https://stellar.expert/explorer/testnet/tx/feaa211ccdc6c4325066aa98120a214aa8b688b4ed923613094f9e98fcce4c62) |
| **The issuer freezes the vault**, and another LP leaves: 3,724.3969202 tUSDC paid, 1,066.6666666 tTBILL kept as a claim | [`55b4833d…`](https://stellar.expert/explorer/testnet/tx/55b4833defc07e0da8c162ade87ed67912fe498e8b82ee26899e3de4d5bcc595) [`abbe51ec…`](https://stellar.expert/explorer/testnet/tx/abbe51ec5ee18d7e0cd0682615e5d54f6e007fced02f68215df37b8a2aa6ffc6) |
| After the freeze, the claim goes to its custodian | [`af4b6628…`](https://stellar.expert/explorer/testnet/tx/af4b66287edd829756bb9c6139f92a9c820e6efce77fb495233e281235fd25c9) |
| A desk buys 2,000 tTBILL and puts 2,085 tUSDC back in the vault | [`edccb86f…`](https://stellar.expert/explorer/testnet/tx/edccb86f497cc829916c5d7f301e349abc19c26ed54ff53d003f9bb5f1925c0b) |

### Real infrastructure

The same vault and guard code, with nothing of ours on the redeemed side: [`CD5CBG…V7AF`](https://stellar.expert/explorer/testnet/contract/CD5CBGAOHBAHBPWC4N6GWNCIWIUKLNTN4XRIMAJP67IYBAEN46RSV7AF) holds **XLM through the network's own Stellar Asset Contract**, and [`CDW6ED…BQ6O`](https://stellar.expert/explorer/testnet/contract/CDW6EDS2PZ4DTU4NDFX4GM3SWOQ3EUTDKGFRZMSJUXO46N7QBBYFBQ6O) prices it from the
**live Reflector feed** alone. 1,000 XLM redeemed for 110.1506332 tUSDC at Reflector's price of that minute: [`5627157b…`](https://stellar.expert/explorer/testnet/tx/5627157b2e99a85a0f182ee45e20f811df251d59483177a8d7810b32ce600699). When Reflector stops for more than an hour, this vault refuses to redeem, and the auditor reports it.

### Proofs that do not expire

Testnet RPC deletes contract events after 7 days, so most on-chain claims in a hackathon cannot be checked by the time someone reads them. The transaction result keeps `sha256(return value + events)` for good. We store the events in
[`deployment/testnet.json`](deployment/testnet.json), and the auditor (and the page, in your browser) hashes them against the ledger before believing a single number. It then replays them from zero and must land on the vault's books to the last unit.
A Testnet reset would still erase it all: none is [announced](https://developers.stellar.org/docs/networks), and one command redeploys everything.

## When something breaks

| Failure | What the vault does |
|:--|:--|
| One feed is wrong, stale, or its contract is broken | the other two carry the quorum; a wrong price more than 2% away stops redemptions |
| No safe price at all | the quote answers "not executable", redemptions fail with `OracleUnavailable`, withdrawals keep working |
| Issuer claws tokens back | anyone books it with `reconcile_clawback`, and so does the next transaction; above 5% of the inventory, redemptions stop until the admin reviews |
| Many small clawbacks | they add up until the review, so slicing does not get under the limit |
| Issuer freezes the vault or refuses an LP | cash leaves, tokens wait as a claim |
| A run on the vault | redemptions stop at a 10% cash reserve; LP withdrawals do not have a floor |
| The admin turns hostile | it can pause redemptions and, after a 24-hour delay, change fees within a 5% cap; it cannot touch funds or stop a withdrawal |
| Someone donates tokens to bend the share price | shares follow the booked amounts, not the balance |

Operators have a [runbook](docs/INCIDENT.md); the full threat model is in [SECURITY.md](SECURITY.md).

## Tested like it matters

70 contract tests: 48 for behavior, 10 for [our own bugs](contracts/clearexit_vault/src/regressions.rs), 12 for [claims](contracts/clearexit_vault/src/claims.rs). Four of them run long random sequences of deposits, redemptions, exits, freezes and clawbacks and check after every step
that the vault is solvent and that each unit has an owner.

### Ten bugs we found in ourselves

Our first version was live, with every test and every public check green. A review the day before the deadline, and then running the page against the real network, found ten defects. Each one has a test that fails on the old code:

| Defect | What it could do |
|:--|:--|
| Leaving in cash burned the whole share | the LP's tokens went to the other LPs. Our showcase exit did exactly this |
| Tokens left by the last LP had no owner | the next deposit, of a tenth of a cent, could take $5,000 |
| The exit in kind failed if the issuer froze the vault | the exit we called unstoppable was not |
| A feed that crashes took the guard down | two healthy feeds of three were not enough |
| One feed could be registered twice | a single provider could form a quorum |
| The quote ignored the cash reserve | it said yes, the redemption said no |
| Quarantine compared losses with an old peak | losing 80% of what was left did not trigger it |
| Deposits into a wiped-out pool were accepted | new money was shared with dead shares |
| Restocking signed the exact price of the simulation | any price tick before the ledger closed voided it |
| The quote crashed along with the oracle | silence, exactly when a holder needs the answer |

## Run it

Node 22.18+ and Python 3. Nothing here needs a key.

```bash
git clone https://github.com/AndriyAmaro/clearexit && cd clearexit
python3 tools/check.py                          # audit the live deployment
npm ci --prefix web && npm run dev --prefix web # the page, at http://localhost:5173/clearexit/
node tools/heartbeat.mjs                        # the three journeys from a terminal, about 2 minutes
```

The contracts, with Rust 1.101.0 (target `wasm32v1-none`) and [Stellar CLI](https://developers.stellar.org/docs/tools/cli) 30.0.1:

```bash
cargo test                                      # 70 tests
stellar contract build
node scripts/deploy_testnet.mjs                 # your own deployment, all scenarios included, about 5 minutes
```

**Redeem from your own app**, with a client from `stellar contract bindings typescript`. A quote and one call, with no approval step; the user signs the token amount and a minimum:

```ts
const quote = await vault.preview_redeem({ rwa_amount });      // executable: false when it would fail
await vault.redeem_muxed({ from, to: 'M…', rwa_amount, min_usdc_out: quote.net_usdc * 995n / 1000n });
```

| Path | What is in it |
|:--|:--|
| `contracts/clearexit_vault` | the vault: deposits, redemptions, exits, claims, clawback accounting |
| `contracts/oracle_guard` | SEP-40 median, quorum, circuit breaker |
| `contracts/price_feed` | a SEP-40 feed with attested NAV |
| `contracts/regulated_token` | the test token: allowlist, freeze, clawback, faucet |
| `web` | the page: static, reads and signs from the browser |
| `tools`, `scripts` | auditor, heartbeat, deployment |

**Going to mainnet** takes an audit, feeds operated by independent providers, an issuer that allowlists the vault, a multisig admin, and LPs. The contracts take any SEP-41 token and any SEP-40 feed, so none of it needs a rewrite.

Built for [Stellar Hacks: Full Orbit](https://dorahacks.io/hackathon/stellar-hacks-full-orbit/detail) by Andri Amaro with Claude as a coding agent. [MIT license](LICENSE).
