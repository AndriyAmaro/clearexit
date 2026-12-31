<div align="center">

<a href="https://andriyamaro.github.io/clearexit/"><img src="web/public/banner.png" width="100%" alt="ClearExit: cash out a tokenized Treasury on a Sunday, and if the issuer freezes or claws back the token, whoever funded the exit can still leave. Beside it, drawn to scale: a large square for the $4.3 billion in twenty tokenized funds on Stellar, and a dot for the $1 million of it that could be sold on its exchanges at 95 cents on the dollar or better, 30 December 2026."></a>

# ClearExit

### Cash out a tokenized Treasury on a Sunday, on Stellar

[![CI](https://github.com/AndriyAmaro/clearexit/actions/workflows/ci.yml/badge.svg)](https://github.com/AndriyAmaro/clearexit/actions/workflows/ci.yml)
[![Heartbeat: plays every role for real](https://github.com/AndriyAmaro/clearexit/actions/workflows/heartbeat.yml/badge.svg)](https://github.com/AndriyAmaro/clearexit/actions/workflows/heartbeat.yml)
[![Liquidator: closes a bad loan every day](https://github.com/AndriyAmaro/clearexit/actions/workflows/liquidate.yml/badge.svg)](https://github.com/AndriyAmaro/clearexit/actions/workflows/liquidate.yml)
[![Watchman: looks after the vaults](https://github.com/AndriyAmaro/clearexit/actions/workflows/watch.yml/badge.svg)](https://github.com/AndriyAmaro/clearexit/actions/workflows/watch.yml)
[![Stellar Protocol 30](https://img.shields.io/badge/Stellar-Protocol%2030-7b4dc4)](https://stellar.expert/explorer/testnet/contract/CCXX4F4K2LA7YTULKPIWEZBMFWMBYM2Y54UEKVQHFJ7D5N7F4S2GF4OB)
[![Tests: 126](https://img.shields.io/badge/contract%20tests-126-23784a)](#tested-like-it-matters)
[![License: MIT](https://img.shields.io/badge/license-MIT-555)](LICENSE)

**[Try it live, no wallet](https://andriyamaro.github.io/clearexit/)** &nbsp;|&nbsp;
**[Watch the video, 2:55](https://andriyamaro.github.io/clearexit/demo.mp4)** &nbsp;|&nbsp;
[For the judges](#what-the-judges-asked-for-and-where-it-is) &nbsp;|&nbsp;
[The problem](#the-problem) &nbsp;|&nbsp;
[Use it](#take-it-it-is-yours) &nbsp;|&nbsp;
[If keys are stolen](#if-somebody-steals-the-keys) &nbsp;|&nbsp;
[What is new](#what-is-new-here) &nbsp;|&nbsp;
[Hard questions](#hard-questions) &nbsp;|&nbsp;
[Real or mocked](#real-mocked-unfinished) &nbsp;|&nbsp;
[Contract IDs](#on-the-ledger) &nbsp;|&nbsp;
[On mainnet](#on-mainnet-with-real-money) &nbsp;|&nbsp;
[How to run](#how-to-run)

</div>

**In 2026 Stellar became a home for tokenized funds. In 2027 it wants them [put to work](https://stellar.org/blog/foundation-news/stellar-2026-year-in-review): as collateral, in repo, in a payment. Each of the three needs a way back to dollars at that very moment, Sundays included, and today that way is narrow.** The shares trade all week, but the issuer redeems them on business days, or as far as its own stablecoins last. On 30 December 2026, of [$4.3 billion in twenty funds](#the-problem), less than $1 million could be sold on Stellar's exchanges at 95 cents on the dollar or better, and nobody can lend against what nobody can sell. Few people fund a better exit, because on Stellar the issuer can freeze or take back the very tokens an exit has just bought, and in a lending pool today [the last to leave pays for it](https://github.com/zenith-protocols/blend-v3-proposal).

**ClearExit is an open-source project: a smart contract that buys fund shares for USDC in one transaction, on any day, built so that the money in it can leave whatever the issuer does.** We call it the vault. It runs on Stellar Testnet, a small one runs [on mainnet, with real dollars and a real Treasury](#on-mainnet-with-real-money), and [the same contract takes in twenty real funds](#twenty-funds-one-vault), SAFO, SWEEP and JQQQ among them, on a copy of mainnet's ledger. One contract opens three exits, and everything else in this repository, the price guard, the liquidator, the repo account, the robots, is there to serve or to test it:

<table>
  <tr>
    <th width="33%">The holder gets cash</th>
    <th width="33%">The provider can leave</th>
    <th width="33%">The lender gets repaid</th>
  </tr>
  <tr>
    <td valign="top">On a Sunday, in about <b>5 seconds</b>, at the fund's price less a fee. With the same cash the vault buys <a href="#the-same-cash-goes-further"><b>17 times</b> more</a> of a fund than a pool does before the seller has lost 5%.</td>
    <td valign="top">The issuer takes back <b>40%</b> of the vault's tokens and freezes the rest. The provider still walks out with all the cash, and with the frozen tokens in its name.</td>
    <td valign="top">A loan or a repo against the fund goes bad. In <b>1 transaction</b> the fund becomes dollars and the lender has them, even a lender who <b>may not hold the fund</b>.</td>
  </tr>
  <tr>
    <td><a href="https://andriyamaro.github.io/clearexit/">Do it now, no wallet</a></td>
    <td><a href="https://andriyamaro.github.io/clearexit/#issuer">Be the issuer, try to stop it</a></td>
    <td><a href="https://andriyamaro.github.io/clearexit/#lender">Lend to someone who will not repay</a></td>
  </tr>
</table>

<p align="center">
<a href="https://andriyamaro.github.io/clearexit/"><img src="docs/demo.webp" width="860" alt="Three recordings. A visitor with no wallet redeems 100 tTBILL and is paid 104.02 tUSDC in 3.8 seconds. The visitor plays the issuer, takes 200 tokens out of a vault and freezes the other 300, and the liquidity provider is still paid 480.03 tUSDC. A bad loan is liquidated in one transaction, with 147.30 tUSDC of profit for an account that was never approved."></a>
<br><sub>Real Testnet transactions, sent from the page by a visitor with no wallet; the last one is <a href="https://stellar.expert/explorer/testnet/tx/6e6cac422325e5065c70db8683ba533968218b24b18b544c1435e68d5de4aaa9">6e6cac42…</a>. Waits between ledgers are cut. Recorded on an earlier deployment of the same page.</sub>
</p>

<table>
  <tr><td align="right"><b>Live&nbsp;on&nbsp;mainnet</b></td><td>since 30 December 2026: 2 USTRY, Etherfuse's tokenized Treasury, became <a href="https://stellar.expert/explorer/public/tx/f80bc54e3c948ce65040746e716b8853f3327af7c3a0290c36817a5e156d5116">2.1637 USDC</a> in one transaction, at a price RedStone and Reflector agreed on. The next day its provider <a href="https://stellar.expert/explorer/public/tx/d527a407f733cebf40fd65288a8bd2e8febf40f629444d3e5530fb95fb9e6b3c">took out a fifth</a> of what the vault held. The vault is <a href="#on-mainnet-with-real-money">small and the money in it is ours</a></td></tr>
  <tr><td align="right"><b>$4.3&nbsp;billion</b></td><td>of tokenized funds on Stellar go through this vault without a change to its code: <a href="#twenty-funds-one-vault">twenty of them, tried one by one</a> on a copy of mainnet, with each issuer's own contract, its freeze and its clawback. The sum leaves out JQQQ, which has no price on the ledger. With real money, eleven would need a signature from their issuer</td></tr>
  <tr><td align="right"><b>$0</b></td><td>is what the attack of February gets from us, in a copy of mainnet. One $5.35 trade let somebody borrow about $10 million against USTRY on a Sunday; <a href="#the-sunday-somebody-moved-the-price">we replay it</a> on the bytes we deployed, with the same asset and the same oracle</td></tr>
  <tr><td align="right"><b>2&nbsp;of&nbsp;3&nbsp;keys</b></td><td>stolen from the price providers, and a thief who pushes the price up and down all day <a href="#if-somebody-steals-the-keys">ends with less money</a>. Our own earlier version lost $111,764 of a million to it in four minutes, so we changed the contract</td></tr>
  <tr><td align="right"><b>167&nbsp;/&nbsp;167</b></td><td>public checks pass in <code>tools/check.py</code>, which rebuilds the vault's books and the fee of every trade from ledger events, and trusts nothing in this repository</td></tr>
  <tr><td align="right"><b>738&nbsp;/&nbsp;740</b></td><td>deliberate bugs are caught by the <a href="#tested-like-it-matters">126 contract tests</a>; the two that are not change nothing</td></tr>
</table>

## What is new here

| Idea | Why it matters | See it |
|:--|:--|:--|
| **An exit that survives the freeze** | the issuer can freeze or take back the vault's tokens, and whoever funded it still leaves with all the cash and a claim, in its own name, on every token left | [be the issuer](https://andriyamaro.github.io/clearexit/#issuer), [how](#how-an-lp-leaves-a-frozen-vault) |
| **A fee that learns** | the vault finds by itself what it takes to bring cash back on a Sunday. In a simulated month it refuses 6 redemptions of 180; a fixed fee that was a perfect guess until the market moved refuses 65 | [how](#a-fee-that-learns) |
| **Stolen price keys that do not pay** | inside a day the vault buys at the lower and sells at the higher of two prices, so pushing the price up and down costs the thief money | [be the thief](https://andriyamaro.github.io/clearexit/#insider), [how](#if-somebody-steals-the-keys) |
| **A lender the issuer never approved** | a bad loan or an unpaid repo against a regulated fund becomes dollars in one transaction, and nobody on that side ever holds the fund | [be the lender](https://andriyamaro.github.io/clearexit/#lender), [a loan](#a-loan-that-goes-bad), [a repo](#a-repo-that-nobody-repays) |

## Twenty funds, one vault

A vault that works with a test token proves little: every issuer writes its own rules. So [a test](contracts/clearexit_vault/tests/mainnet.rs) copies the funds themselves from mainnet's ledger, with the code and the data of each, and puts every one of them through the same life. A holder redeems 500 shares at the price below. The issuer claws back 200 and freezes the vault. The liquidity provider, whom no issuer ever approved, leaves with all the cash and a claim on every share that is left. Then each fund backs [a repo](#a-repo-that-nobody-repays): it is rolled and repaid once, and the second time the borrower is gone and a lender no issuer approved is paid in USDC.

| Fund | On Stellar | Counts in | Who prices it on the ledger | Vault needs the issuer's approval | Exit |
|:--|--:|:--|:--|:--|:--|
| **SAFO**, eurSAFO and gbpSAFO, Amundi and Spiko | $2.37B | 5 decimals | XOXNO | yes | works |
| **BENJI**, Franklin Templeton | $1.02B | 7 | nobody yet, taken at $1.00 | yes | works |
| **USDY**, Ondo | $545M | 7 | RedStone | no | works |
| EUTBL, USTBL, UKTBL, SPKCC and eurSPKCC, Spiko | $295M | 5 | XOXNO | yes | works |
| **SWEEP**, State Street and Galaxy | $75M | 8 | its own contract keeps the NAV | yes | works |
| deJAAA and deJTRSY, Janus Henderson through Centrifuge | $27M | 18 | RedStone | no | works |
| USTRY, CETES and TESOURO, Etherfuse | $14M | 7 | RedStone and Reflector | no | works |
| EUROB, GILTS and KTB, Etherfuse, just starting | $5K | 7 | RedStone | no | works |
| **JQQQ**, Janus Henderson | 5.0M shares | 18 | nobody yet, taken at $1.00 | yes | works |

Shares in circulation times the price on the ledger, mainnet ledger 66,275,210, 30 December 2026. JQQQ is not in the $4.3 billion, because nobody prices it on the ledger; BENJI is, at $1.00 a share. deJAAA and deJTRSY can be frozen but not clawed back. The [page](https://andriyamaro.github.io/clearexit/#funds) draws its table from the file this test writes and checks, **reads the sizes from mainnet again each time it opens**, and names any new token those oracles start to price as not tried yet ([code](web/src/lib/funds.ts)).

**What is missing, fund by fund.** Eleven of the twenty need one signature from their issuer. Seventeen have an oracle's price on the ledger that a contract can read as it is (SWEEP keeps its own), and only three have two that are independent, which is what we would ask for before real money. That list is the work between Stellar and weekend liquidity, and none of it is in the contract.

It is a copy: this test sends nothing to mainnet, and none of these companies takes part in this project.

## Stellar's 2026, inside this repository

The Stellar Development Foundation closed the year with [a review](https://stellar.org/blog/foundation-news/stellar-2026-year-in-review) and a task: the assets are issued, and now somebody has to build the places where they are useful. These are the three uses it names, and what each one needs from an exit.

| A fund share as | What has to happen | Here |
|:--|:--|:--|
| **collateral** | when the loan goes bad, someone repays it and turns the share into dollars, even without the right to hold it | [a liquidation in one transaction](#a-loan-that-goes-bad), on Blend's own contracts, on Testnet |
| **a payment** | the share becomes dollars in the account of whoever is being paid | `redeem_muxed` pays USDC to any account, down to one client of a custodian: [`76d61285…`](https://stellar.expert/explorer/testnet/tx/76d61285aa7659e84bc4830cb17cc16447fe7611e311a12008f9f209ebe1d5ad) |
| **repo** | cash for an hour against the share, hour after hour; and if nobody repays on a Saturday, the lender has dollars on Saturday | [a repo account](#a-repo-that-nobody-repays), on Testnet: rolled and repaid, then not repaid |

And this is how the year shows up in the code. The funds are the real ones, on [a copy of mainnet's ledger](#twenty-funds-one-vault):

| In 2026 on Stellar | In this repository |
|:--|:--|
| February: one $5.35 trade on a Sunday drains a lending pool | [the same price, served by the same oracle](#the-sunday-somebody-moved-the-price), and the vault pays nothing |
| March: Amundi and Spiko bring SAFO, by October the world's largest tokenized fund, says Spiko | it exits through the vault, in its 5 decimals and with its separate contract of approvals |
| September: State Street and Galaxy bring SWEEP | it exits too, with every holder registered and the NAV its contract keeps |
| October: Ascend and M1X Global do the first institutional repo on Stellar, rolled 72 times, once an hour, through a weekend | [the same shape](#a-repo-that-nobody-repays), with the same 2% haircut, and the end nobody hopes for: the lender is paid when the borrower does not come back |
| October: Janus Henderson and Centrifuge launch JQQQ, on Stellar only | it exits too, with 18 decimals and an allowlist. No oracle prices it on the ledger yet, so the test takes $1 |
| November: Protocol 30 reaches mainnet | the contracts are built for it, and pay into muxed addresses (CAP-84) |

## Take it, it is yours

This is not a company and there is nothing to sign up for. It is MIT-licensed code that Stellar, an issuer or anybody else can use whole or in parts, and no fee in it comes to us. Start with one question, for any token on mainnet:

```
$ node tools/ready.mjs SAFO
SAFO, Spiko Amundi Overnight Swap Fund
  CDGSC6BA4TCAOVSFQCUEHDMOIIHYYVNYBT6YEARS4MX3ITAHUINVGQHX, 5 decimals
  RedStone  no price
  Reflector no price
  XOXNO     $1.033611, 5.3 hours old

Nobody on Stellar's exchanges buys it now: a lender who seized it could not sell it for USDC there.

The vault's code takes it: it went through every step, on a copy of mainnet's ledger.
Before a vault with real money, it still needs:
  - a second price, from somebody independent of the first
  - the issuer's approval of one address, the vault's
  - somebody to put USDC in it
  - an independent audit of this code
```

Then open a vault for it. There is nothing to compile and no key to ask for: the contracts are created from the code that is already on Testnet, and they are yours.

```
$ node examples/open_vault.mjs
Your vault  CDXK37UC3JY7TWZ4R5BSBP5G3R4W7CAAF5J23LMNXUG7YYSSSMNMAN4B
```

**[Put it in front of your fund](docs/ADOPT.md)** is the whole path in six steps, and what to think about before choosing each number.

| If you | Take | And you get |
|:--|:--|:--|
| issue a fund | [the vault](contracts/clearexit_vault/src/lib.rs), one per fund | a weekend exit that keeps your approval, your freeze and your clawback working |
| lend or borrow overnight | [the repo account](contracts/repo/src/lib.rs) | terms both sides sign, rolls that move nothing, and a lender who is paid in dollars without being approved to hold the fund |
| run a lending market | [the liquidator](contracts/liquidator/src/lib.rs) and [the guard](contracts/oracle_guard/src/lib.rs) | liquidators who need cash and not the issuer's approval, and a price that one bad trade cannot move |
| build a wallet or a custodian | [forty lines](examples/redeem.mjs) | a "cash out now" button, paid down to the client's number |
| publish prices | [the feed](contracts/price_feed/src/lib.rs) | a NAV that earns its yield over the weekend and says when it expires |
| study or grow this market | [the exit meter](https://github.com/AndriyAmaro/clearexit/tree/exit-data) | how much of BENJI, USDY and USTRY could be sold, hour by hour, in one file anybody can read |
| write any contract for regulated tokens | [the mainnet copy](contracts/clearexit_vault/tests/mainnet.rs) | twenty real funds in `cargo test`, with their approvals, freezes and clawbacks |

## Check it in 5 minutes

1. **Be the issuer.** Open the page at [*I am the issuer, and I want my tokens back*](https://andriyamaro.github.io/clearexit/#issuer) and press the button. You issue a real Stellar
   asset with clawback on and get a vault for it, you claw back 200 of its 500 tokens and freeze the rest, and the LP still leaves with all the cash, 480 of the 1,000 it put in, and its frozen tokens in its name. What you clawed back is a loss, shown as one. Then be the insider: [*I control every price feed, and I lie*](https://andriyamaro.github.io/clearexit/#insider). Or [*lend to somebody who will not repay*](https://andriyamaro.github.io/clearexit/#lender). The other two tabs redeem 100 tTBILL and take an unapproved LP in and out.
2. **Audit it.** `python3 tools/check.py` (standard library only, no key, about a minute). It ends with `167/167 checks passed`; step 3 adds four and ends with 171. `python3 tools/check.py --mainnet` does the same for the vault with real money, in 16 checks.
3. **Rebuild it.** `stellar contract build && python3 tools/check.py --wasm target/wasm32v1-none/release` proves the live contracts run the code you just read. CI does this on every push.
4. **Read the two files that matter:** the vault, [`clearexit_vault/src/lib.rs`](contracts/clearexit_vault/src/lib.rs), and the twelve bugs we found in ourselves, [`regressions.rs`](contracts/clearexit_vault/src/regressions.rs).

## Real, mocked, unfinished

| | |
|:--|:--|
| **Real** | Every Testnet transaction. [The vault on mainnet](#on-mainnet-with-real-money), whose USDC, USTRY and two oracles are other people's. The asset controls: tTBILL is a classic Stellar asset whose issuer account requires approval, can revoke it and can claw back, so every freeze and clawback here is done by the network's own asset contract, not by a token we wrote. The XLM and the Reflector price in the [second vault](#real-infrastructure) |
| **A copy** | The [twenty funds](#twenty-funds-one-vault), the [February attack](#the-sunday-somebody-moved-the-price) and the loan in [Etherfuse's pool](#on-mainnets-own-ledger). The tokens, the oracles and their data are mainnet's; what our tests do with them happens in the copy only |
| **Mocked** | The money on Testnet: tTBILL and tUSDC are our test assets, and one click approves you to hold tTBILL, in place of an issuer's KYC. Its NAV: three operators with separate keys sign it, and we are all three, so they show the guard at work, not independent data. The statement is valid for 45 days, so that the page outlives the judging; a real fund would sign one per business day. When you play the issuer, your asset is priced by the tTBILL feeds. The Blend market is ours |
| **Simulated** | The month behind [the fee that learns](#a-fee-that-learns), on the real contract, with holders and a desk we wrote |
| **Unfinished** | No outside audit. No issuer, liquidity provider or lending market has committed to this. One key is the admin, not a multisig: it can pause redemptions and deposits, never an exit. Eleven of the twenty funds need a signature from their issuer, and only three have two independent prices |

## What the judges asked for, and where it is

**Built during the hackathon.** Building opened on 14 December 2026, and all of this was written from scratch after that. The repository starts on 28 December, and [every commit](https://github.com/AndriyAmaro/clearexit/commits/main) since is public.

| Asked for | Where it is |
|:--|:--|
| **Working product** (30) | the [live page](https://andriyamaro.github.io/clearexit/) runs complete journeys with real transactions, no wallet and no server; a vault [on mainnet](#on-mainnet-with-real-money) that has bought a real Treasury; ten contracts on Testnet, with [a Blend market](#a-loan-that-goes-bad) and [a repo account](#a-repo-that-nobody-repays) beside them; [three robots](#three-robots-no-keys) use it and look after it; the same bytes run on [mainnet's own ledger](#on-mainnets-own-ledger), in a copy, and [refuse a real attack](#the-sunday-somebody-moved-the-price); [`check.py`](tools/check.py) audits all of it from public data |
| **Innovation** (25) | [four ideas](#what-is-new-here), each one a button on the page or a test; [a NAV that earns its yield until it expires](#a-price-for-sunday), so Sunday has an honest price; and [proofs that outlive RPC history](#proofs-that-do-not-expire) |
| **Market fit** (25) | [the problem](#the-problem), [measured on mainnet](#the-problem) and from the issuers' own documents, with [twenty real funds and $4.3 billion of them](#twenty-funds-one-vault) that the vault already takes: under $1M of it can be sold today at 95 cents or better, about [0.1% of the network's assets back a loan](#what-the-missing-exit-stops), redemptions keep business days, and lending pools have no answer to a clawback. [What an LP earns](#a-fee-that-learns), with today's volumes. [Borrowing against a fund](#a-loan-that-goes-bad), with a way out when the loan goes bad, and [the repo](#a-repo-that-nobody-repays) the network did for the first time in October |
| **Code quality** (20) | six small contracts, 126 tests including randomized runs that check who owns every unit, clippy with warnings denied, reproducible WASM, and [our own bugs on display](#twelve-bugs-we-found-in-ourselves) |

## The problem

**The holder.** Tokenized funds trade around the clock and redeem in office hours. Franklin Templeton's BENJI, whose main chain is Stellar, takes requests at any time and
[processes them only in business hours on business days](https://www.franklintempleton.com/forms-literature/download-preview/9001-P). Redeeming Ondo's USDY on Stellar is
[manual, reviewed one by one, with a $5,000 minimum](https://docs.ondo.finance/general-access-products/usdy/minting-and-redeeming.md). A margin call on a Saturday does not wait.

**The gap, measured.** On 30 December 2026, Stellar mainnet had about $1.6 billion of BENJI, USDY and USTRY issued. $499,575 of it could be sold at 95 cents on the dollar or better, counting every USDC order on the network's own exchange and the USDC pools of Aquarius. The page asks the network again each time it opens, and shows what a sale of any size would bring ([code](web/src/lib/depth.ts)):

<p align="center"><img src="docs/exit.png" width="860" alt="The exit card of the page on 30 December 2026: of $1.6B of tokenized Treasuries, $499,575 could be sold now at 95 cents on the dollar or better. $100,000 of BENJI sells for nothing, there is no buyer; of USDY for $91,650, 8.4% less; of USTRY for $99,938."></p>

Across [all twenty funds](#twenty-funds-one-vault) it is less than $1 million of $4.3 billion, in four of them: USTRY, CETES, TESOURO and USDY. The other sixteen, SAFO, BENJI and SWEEP included, have no buyer at that price. A small sale needs no help from us: about $15,000 of USDY and $330,000 of USTRY lost 1% or less when we took that picture.

**Then the buyer left.** The same card, that evening, said $120,201 instead of $499,575. Somebody had withdrawn the orders that bought USTRY, and $100,000 of it went from bringing $99,938 to bringing $91,729. Nothing had happened to the fund. An exit made of somebody else's orders lasts as long as they feel like it. We know of nobody who publishes that number over time, so now [a robot measures it every hour](.github/workflows/exit.yml), the page draws it, and [every measurement is open data](https://github.com/AndriyAmaro/clearexit/blob/exit-data/exit.jsonl).

We count orders and pools against USDC, not routes through a third token, and not private desks.

#### What the missing exit stops

Loans. In October [RedStone Research counted](https://www.redstone.finance/research/next-phase-rwa-stellar-2026/) $3.56 billion of real-world assets on Stellar and $4.2 million of them, about 0.1%, backing a loan. 83% have no market on the ledger at all, so whoever seizes them has "nowhere onchain to sell them". These are the reasons it gives, and what this code does about each:

| Why nobody lends against a gated fund | Here |
|:--|:--|
| A liquidator needs the issuer's approval to receive the collateral | [it never holds it](#a-loan-that-goes-bad): the issuer approves three contracts, the pool, the vault and the liquidator, and anybody with cash can do the rest |
| Redeeming it takes a day or more | the vault pays in the same transaction |
| The pools are shallow, and a large sale moves their price | the vault pays the fund's price, [whatever the size](#the-same-cash-goes-further), while it has cash |
| The issuer can freeze or claw back what the lender holds | the vault [books the loss at once](#how-an-lp-leaves-a-frozen-vault), and its cash can always leave. A lending pool still has to do its own part |
| A thin market can be pushed, as in February | [the same price, replayed](#the-sunday-somebody-moved-the-price), gets nothing from the vault |

People do ask at those hours: at Meridian, Spiko's chief executive said that [more than 40% of its instant redemptions](https://stellar.org/blog/foundation-news/meridian-2026-institutional-briefing), across its platform, happen in the evening, at night or on weekends. The figure is Spiko's own.

#### The same cash goes further

A pool finds its price by moving it, so most of its cash is never used near the real one. Aquarius's pool for USDY held $1,024,229 of USDC on 30 December, and as much again in USDY. It takes $52,881 of the fund before the seller has lost 5%. A vault with the same USDC takes $921,806, and the seller loses the fee, which starts at 0.25%: 17 times more, for a smaller loss. [A test](contracts/clearexit_vault/src/claims.rs) runs that sale on a vault with Testnet's settings, against the pool's formula.

The price of it is trust in the oracles, which the pool does not need. That is why [a quorum of them has to agree](#a-price-for-sunday), and why a price that moves too far in a day stops the vault instead of draining it.

**The liquidity provider.** Someone has to hold cash against those tokens on a Sunday, and on Stellar the tokens answer to their issuer: it can freeze an account, refuse one, or claw a balance back. The
[Blend v3 proposal](https://github.com/zenith-protocols/blend-v3-proposal) says what that does to a pool today: v2 has no accounting for a clawback, so the last to withdraw absorb the loss. Money that can be trapped does not come.

**Why now.** Real-world assets on Stellar passed $6 billion on 17 December, more than six times where [the year](https://stellar.org/blog/foundation-news/stellar-2026-year-in-review) began, and [putting them to work](#stellars-2026-inside-this-repository) comes next. The newest funds show the limit themselves: SWEEP redeems around the clock, [subject to the stablecoins in its portfolio](https://stellar.org/press/state-street-galaxy-onchain-liquidity-sweep-fund-goes-live-on-stellar). And DTCC plans to bring [securities it holds in custody](https://www.dtcc.com/press-releases/2026/tokenization-service-to-connect-with-stellar-public-blockchain-as-dtc-advances-multi-chain-strategy) to Stellar in the first half of 2027.

**What a holder can choose today,** and what we add:

| | On a Sunday | Price | When the issuer claws tokens back |
|:--|:--|:--|:--|
| The issuer's own redemption | BENJI waits for business hours, USDY for a manual review, SWEEP pays while it has stablecoins | the fund's NAV | does not apply |
| Stellar's exchanges | open | what orders and pools pay: $91,650 for $100,000 of USDY, nothing for BENJI | the buyer bears it, and in a pool the last to leave |
| **ClearExit** | about 5 seconds, while it has cash | guarded NAV, less 0.125% to 1% | booked at once, shared by all, and everyone can still leave |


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
    Note over V: more tokens than cash: the fee climbs until a desk comes
    D->>V: settle_rwa: USDC in, tokens out at NAV minus a reward
    Note over V: issuer claws back or freezes
    V->>V: reconcile_clawback: loss booked, vault quarantined (anyone can call)
    LP->>V: withdraw_pro_rata: always open
    V->>LP: USDC now, tokens now or as a claim
```

### A fee that learns

An instant-exit vault has a weak hour: the cash is gone, and someone has to bring more on a Sunday. Only the desks know what that is worth, so an admin with a fixed fee is guessing.

ClearExit does not guess. **Half of every fee waits in a pot for whoever restocks the vault.** While the pool holds more tokens than cash the fee climbs, up to double in a day; while it holds more cash it falls. It stays between half and four times the starting fee, and never above 5%. A desk that finds the reward too small only has to wait, and its waiting is what raises it. No vote, no keeper, no oracle for the price of liquidity.

A simulated month on the real contract, in which the desk raises its price on day 15 and nobody tells the vault:

| Same contract, same holders, same desk | Redemptions refused | Holders paid, on average |
|:--|--:|--:|
| Fixed at 0.30%, a little low | 155 of 180 | 0.30% |
| Fixed at 0.40%, a perfect guess until day 15 | 65 of 180 | 0.40% |
| Fixed at 1.00%, to be safe | 0 of 180 | 1.00% |
| **The fee that learns** | **6 of 180** | **0.68%** |

It is a [test of the contract](contracts/clearexit_vault/src/learning.rs), a model and not a forecast. [What keeps it honest, and when an LP is better off here than holding the fund](docs/DESIGN.md#a-fee-that-learns): today's trading does not pay for a large vault, and we show the sum.

### How an LP leaves a frozen vault

A pool that holds a regulated token owes each LP some cash and some tokens. If the token refuses to move, most designs either lock the LP in or make it give up the tokens. ClearExit splits the two:

- **Cash leaves at once.** Withdrawals ignore the pause, the quarantine and the oracle.
- **Tokens leave if they can.** If the transfer is refused, they become a **claim**: set aside from the pool, in the LP's name.
- **The claim has two ways out.** `claim_rwa` delivers it to an account the issuer accepts, such as the LP's custodian. `redeem_claim` sells it to the vault for USDC, for an LP that will never be approved.
- **Nobody escapes a clawback by leaving first.** The issuer takes tokens from one balance, so the loss is split between the pool and the claims in proportion.

### A price for Sunday

A fund strikes its NAV on business days. A feed that repeats Friday's number looks stale by Sunday; a feed that stamps it as new is lying. `attest_nav` publishes the NAV with its yield and an **expiry**: the price accrues by the second and stops being valid on time. The [guard](contracts/oracle_guard/src/lib.rs) reads any SEP-40 feeds, drops the stale and the broken, and answers only when a quorum agrees. And the price may be at most 0.5% from the one the day started with: **no role can lift that**, not the feeds, not the admin, not all of them together. [The details](docs/DESIGN.md#a-price-for-sunday).

### If somebody steals the keys

TRM Labs puts [about 76% of the money stolen in crypto in the first half of 2026](https://trmlabs.com/resources/blog/h1-2026-crypto-hacks-reach-record-high-as-losses-fall-below-usd-1-billion) on infrastructure and operations: credentials, signing keys, the systems around them. So we handed our own keys to a thief, in [tests](contracts/clearexit_vault/src/stolen_keys.rs) on a vault of $1 million:

| The thief has | What it gets |
|:--|:--|
| The admin's key | no money: no function moves funds, upgrades the code, or changes the oracle or the price limit. It can stop redemptions, and LPs still leave |
| Two of the three feeds, and pushes the price up and down inside the limit | a loss. The vault buys at the lower and sells at the higher of the price now and the one the day started with |
| Every feed, and nobody notices | $3,352 of the million after a day and $29,754 after a week, in public, if no LP leaves in all that time and the issuer has approved the thief |

The second row took $111,764 from our own earlier version. [How we found it, and the attack repeated on Testnet](docs/DESIGN.md#if-somebody-steals-the-keys).

### Stellar pieces it depends on

| Piece | What it does here |
|:--|:--|
| CAP-84 muxed addresses in contracts | a holder redeems into a custodian's shared account as client 42001, and the USDC transfer itself carries the number |
| Clawback, revocation and required approval, on a classic asset | the reason the vault is built this way: it survives all three |
| SEP-40 oracles | the guard reads any provider with the standard interface, and does read Reflector |
| SEP-41 and the Stellar Asset Contract | every token in this deployment, tTBILL included, moves through the protocol's own contract |
| Storage rent anyone can pay | why the robot needs no keys to keep the deployment alive |

## On the ledger

**The contracts, on Stellar Testnet:**

| Contract | ID |
|:--|:--|
| **Vault** | [`CCXX4F4K2LA7YTULKPIWEZBMFWMBYM2Y54UEKVQHFJ7D5N7F4S2GF4OB`](https://stellar.expert/explorer/testnet/contract/CCXX4F4K2LA7YTULKPIWEZBMFWMBYM2Y54UEKVQHFJ7D5N7F4S2GF4OB) |
| Oracle guard | [`CBKCEWA5KQUZLF2SS4O5DSALAOPKDA2NKSOW4YT4VDJIA2TEUTNKVSBV`](https://stellar.expert/explorer/testnet/contract/CBKCEWA5KQUZLF2SS4O5DSALAOPKDA2NKSOW4YT4VDJIA2TEUTNKVSBV) |
| **Liquidator** | [`CAYFCJGET4T2DSU7BO5RLZEKH3JE6YYK4YLVAIO2HLPBWOXEQ2RAHJFA`](https://stellar.expert/explorer/testnet/contract/CAYFCJGET4T2DSU7BO5RLZEKH3JE6YYK4YLVAIO2HLPBWOXEQ2RAHJFA) |
| tTBILL, the test fund | [`CDDPDIF2ITGRFLN7QRYRAF6RTTFHE7SOBGV4F25R34755LHTVL3BA6AI`](https://stellar.expert/explorer/testnet/contract/CDDPDIF2ITGRFLN7QRYRAF6RTTFHE7SOBGV4F25R34755LHTVL3BA6AI) |
| tUSDC, the test dollar | [`CD6JHXDAVHAQWNF66D6EQXPYKLEQ4XIC7BSCLZYMIPTNKE3V4N5OMSD3`](https://stellar.expert/explorer/testnet/contract/CD6JHXDAVHAQWNF66D6EQXPYKLEQ4XIC7BSCLZYMIPTNKE3V4N5OMSD3) |
| Price feed A | [`CA5Y62I32EFYRQWOO5FAE2GISIB6BAGX6BN7MFFCFJGHSA6SD2G2RPVO`](https://stellar.expert/explorer/testnet/contract/CA5Y62I32EFYRQWOO5FAE2GISIB6BAGX6BN7MFFCFJGHSA6SD2G2RPVO) |
| Price feed B | [`CB5QKQAL4U3IKQRYANWPCOIHXJ4QDQ772PGFYVYJSXNAJ2V2EJTI6J6G`](https://stellar.expert/explorer/testnet/contract/CB5QKQAL4U3IKQRYANWPCOIHXJ4QDQ772PGFYVYJSXNAJ2V2EJTI6J6G) |
| Price feed C | [`CC5MPLQFICRPLNQZS2VMVMLQ3PROAKFL4SHAYD4URK3YVOVSDIYRQPPB`](https://stellar.expert/explorer/testnet/contract/CC5MPLQFICRPLNQZS2VMVMLQ3PROAKFL4SHAYD4URK3YVOVSDIYRQPPB) |
| Issuer of the test assets | [`CDVMGXQZC5MKBAE5JLKORN6NLLAPKG2EZB4C6HSWX77PNFEWPNAQDXHN`](https://stellar.expert/explorer/testnet/contract/CDVMGXQZC5MKBAE5JLKORN6NLLAPKG2EZB4C6HSWX77PNFEWPNAQDXHN) |
| Vault for XLM, on the live Reflector price | [`CBO67XMFBG6OLZDMXWPMM7Q55SW25JYLJZGTSMCLCHU4SJYE7UYV5QDE`](https://stellar.expert/explorer/testnet/contract/CBO67XMFBG6OLZDMXWPMM7Q55SW25JYLJZGTSMCLCHU4SJYE7UYV5QDE) |
| Its guard | [`CBCLTR2W3WDJQZCAB642YYGF4KKID4GZEGAXJM4OUWDPQBIHUWYTAJTZ`](https://stellar.expert/explorer/testnet/contract/CBCLTR2W3WDJQZCAB642YYGF4KKID4GZEGAXJM4OUWDPQBIHUWYTAJTZ) |
| Blend pool, from Blend's own bytes | [`CDZQ7ESLIQFVGS7B7VZJ32BVQ6EUDFUERK545NQNGTG2CUDH4FMMRSLM`](https://stellar.expert/explorer/testnet/contract/CDZQ7ESLIQFVGS7B7VZJ32BVQ6EUDFUERK545NQNGTG2CUDH4FMMRSLM) |
| Repo account, for the tTBILL vault | [`CCT333VDGIJPYOFM7TTGWHOOG5JE2UWRXDLGRWTNBEFUD46IROQHJTL7`](https://stellar.expert/explorer/testnet/contract/CCT333VDGIJPYOFM7TTGWHOOG5JE2UWRXDLGRWTNBEFUD46IROQHJTL7) |

The rest of the Blend market is in [`blend.json`](deployment/blend.json). On mainnet: the [vault](#on-mainnet-with-real-money) [`CA45DYHTDEHMB4K7S63QBE372PGNXVW6TFYIWBBOAQKQUYSSS6WLWV4J`](https://stellar.expert/explorer/public/contract/CA45DYHTDEHMB4K7S63QBE372PGNXVW6TFYIWBBOAQKQUYSSS6WLWV4J) and its guard [`CANURZ2ULGYPB7V6A2WGGFFWLP2KHU7ER44CAAKGUWMCYDPSYHMJJBTG`](https://stellar.expert/explorer/public/contract/CANURZ2ULGYPB7V6A2WGGFFWLP2KHU7ER44CAAKGUWMCYDPSYHMJJBTG).

Eleven recorded events, from the first deposit to a clawback, a freeze and three lying feeds, are in [the evidence](docs/EVIDENCE.md#what-happened-on-testnet), each with its transaction.

### A loan that goes bad

When a loan goes bad, Blend pays whoever repays it with the collateral, and a regulated fund can only go to an account its issuer approved. That leaves few liquidators, which is one reason [just over $2 million](https://thedefiant.io/news/defi/stellar-rwa-3-billion-defi-tvl-gap-redstone-report) sat in the Blend pools that accept these assets in July.

Our answer is that the liquidator does not need the fund. [One small contract](contracts/liquidator/src/lib.rs) takes the auction with the liquidator's cash, repays Blend, sells the collateral to the vault and returns the cash with the profit, or undoes everything. On a Blend v2 market made from Blend's own bytes, [an account that was never approved](https://stellar.expert/explorer/testnet/tx/d53533b4212efa4b3987860a2ff5870aa5ee262b4a7293399f4d9f1ba82a19c6) repaid 4,456.77 tUSDC and made 144.37. [Every step, and what it still needs](docs/EVIDENCE.md#a-loan-that-goes-bad).

### A repo that nobody repays

In October Stellar had [its first institutional repo](https://stellar.org/blog/foundation-news/stellar-2026-year-in-review), rolled 72 times through a weekend and repaid. That is the good end. In the other one the lender holds a fund it may not be allowed to own, on a day its issuer is closed.

[One small contract](contracts/repo/src/lib.rs) covers both. The borrower leaves the shares in its own repo account, any lender signs the exact terms, and rolling moves nothing. If the borrower does not repay, `settle` sends the shares to the vault and the dollars to the lender, in one transaction. **The issuer approves the account of a client it already knows, and never the lender.** On Testnet one deal was rolled three times and [repaid](https://stellar.expert/explorer/testnet/tx/73faa801a84d013e265df1bd396213fd75924d98a95543e785734914f8d99a00), and in another [nobody repaid and the lender got its 1,021.65 tUSDC](https://stellar.expert/explorer/testnet/tx/a6683de370b43986724500b03f8bac452ff15af2dcf005d4470e767fb142556e). [Every step, and what the lender still risks](docs/EVIDENCE.md#a-repo-that-nobody-repays).

### Real infrastructure

The same vault and guard code, with nothing of ours on the redeemed side: [`CBO67X…5QDE`](https://stellar.expert/explorer/testnet/contract/CBO67XMFBG6OLZDMXWPMM7Q55SW25JYLJZGTSMCLCHU4SJYE7UYV5QDE) holds **XLM through the network's own Stellar Asset Contract**, and [`CBCLTR…AJTZ`](https://stellar.expert/explorer/testnet/contract/CBCLTR2W3WDJQZCAB642YYGF4KKID4GZEGAXJM4OUWDPQBIHUWYTAJTZ) prices it from the
**live Reflector feed** alone. Its limits are its own: one feed, and 20% a day, because XLM moves like that. 1,000 XLM redeemed for 106.4015401 tUSDC at Reflector's price of that minute: [`4c440c78…`](https://stellar.expert/explorer/testnet/tx/4c440c78de293b1f2fff76293196a731026b4e906bb3e23f6cc97dbbc5c189e1). When Reflector stops for more than an hour, this vault refuses to redeem, and the auditor reports it.

### On mainnet, with real money

On 30 December 2026 the bytes Testnet runs were created on mainnet too, as a small vault for USTRY. Nothing in it is a stand-in: the dollars are Circle's, the Treasury is Etherfuse's, and the price is the one RedStone and Reflector publish, both within 2% of each other or there is no sale.

| On vault [`CA45DY…WV4J`](https://stellar.expert/explorer/public/contract/CA45DYHTDEHMB4K7S63QBE372PGNXVW6TFYIWBBOAQKQUYSSS6WLWV4J) | Transaction |
|:--|:--|
| 5 USDC go in | [41788be5…](https://stellar.expert/explorer/public/tx/41788be517700167e6a3783a89617ab25bacbbba88ddf61d187ff7c0407f775f) |
| **A holder redeems 2 USTRY and is paid 2.1637239 USDC,** the oracles' price less a fee of 0.25% | [f80bc54e…](https://stellar.expert/explorer/public/tx/f80bc54e3c948ce65040746e716b8853f3327af7c3a0290c36817a5e156d5116) |
| A desk buys 1 USTRY back for 1.0832177 USDC, 0.0013556 under its price, out of that fee | [41af5ccd…](https://stellar.expert/explorer/public/tx/41af5ccd7f11647f99e4713aa046f8a14cdcc998586f15eb8b8ac0160159cc28) |
| **The provider takes out 20%,** on 31 December: 0.7836276 USDC and 0.2 USTRY, its part of both, with no price asked | [d527a407…](https://stellar.expert/explorer/public/tx/d527a407f733cebf40fd65288a8bd2e8febf40f629444d3e5530fb95fb9e6b3c) |

`python3 tools/check.py --mainnet` proves it from public data: the vault runs the recorded bytes, the events are the ledger's, and they rebuild its books to the last unit, 3.1345105 USDC and 0.8 USTRY after the withdrawal. The [page](https://andriyamaro.github.io/clearexit/#mainnet) reads it live.

**What it is not.** A service. The holder, the desk and the provider were all us, with about $7 of our own; one key administers it; the code has no outside audit. Please do not deposit. Its code is on mainnet's ledger now, so whoever does have an audit, an issuer and a multisig can create a vault from it without uploading anything.

### On mainnet's own ledger

A test asset does not prove that the vault gets along with the tokens and oracles that exist. So [`tests/mainnet.rs`](contracts/clearexit_vault/tests/mainnet.rs) runs **the bytes Testnet runs** on ledger entries copied from mainnet: Circle's USDC, [twenty tokenized funds](#twenty-funds-one-vault) with their flags, and the oracles of RedStone, Reflector and XOXNO with their data. All twenty redeem, and all twenty back a repo. A bad loan in Etherfuse's own pool on Blend is liquidated for 166.50 USDC of profit; the real pool is frozen by its admin, so the test opens it first. The heartbeat repeats all of it on a fresh copy, twice a day. The tests send nothing to mainnet. [Results, prices and assumptions](docs/EVIDENCE.md#on-mainnets-own-ledger).

### The Sunday somebody moved the price

On Sunday, 22 February 2026, somebody [paid $5.35 for 0.05 USTRY](https://stellar.expert/explorer/public/op/263454423513071617), a hundred times its price. Almost nobody else was trading, Reflector reported it, and fourteen minutes later about $10 million had been borrowed against USTRY from a lending pool that took the number as it came.

So a test serves that same price, through Reflector's own code, to our deployed bytes. With two oracles the vault pays nothing, because they disagree. With Reflector alone it pays nothing, because the price moved too fast. The same vault with a guard that believes the number pays **8,943.52 USDC for USTRY worth about $91**. [The replay, step by step](docs/EVIDENCE.md#the-sunday-somebody-moved-the-price).

### Three robots, no keys

Everything a vault needs from the outside is open to anyone, so the robots have no key and no role. They run on GitHub Actions with a throwaway account, and the page shows their last run: a **[watchman](tools/watch.mjs)** every half hour, which books clawbacks nobody reported and trips the breaker when feeds disagree; a **[heartbeat](tools/heartbeat.mjs)** twice a day, which plays all five roles for real and pays the storage 180 days ahead; and a **[liquidator](tools/liquidate.mjs)** once a day, which lets a loan go bad and closes it for a profit. GitHub starts them when it can, sometimes hours late, and no vault depends on them. [The drills](docs/EVIDENCE.md#three-robots-no-keys).

### Proofs that do not expire

Testnet RPC deletes contract events after 7 days, so most on-chain claims in a hackathon cannot be checked by the time someone reads them. The transaction result keeps `sha256(return value + events)` for good. We store the events in
[`deployment/testnet.json`](deployment/testnet.json), [`blend.json`](deployment/blend.json) and [`repo.json`](deployment/repo.json), and the auditor (and the page, in your browser) hashes them against the ledger before believing a single number. It then replays them from zero and must land on the vault's books to the last unit.
A Testnet reset would still erase it all: none is [announced](https://developers.stellar.org/docs/networks), and one command redeploys everything.

## When something breaks

Redemptions stop when the price is not safe or the cash is low. **Withdrawals stay open**: no pause, quarantine or silent oracle blocks them, and tokens that cannot move become a claim in the LP's name. The one thing that can hold up the cash is Circle freezing the vault's USDC, and then no shares are burned. [Thirteen failures, and what the vault does in each](docs/DESIGN.md#when-something-breaks). Operators have a [runbook](docs/INCIDENT.md); the full threat model is in [SECURITY.md](SECURITY.md).

## Hard questions

**Why would anyone fund it?** The first money most likely comes from whoever gains when the fund can be left on a Sunday: its issuer, or a lender that takes it as collateral. That is our reading, and none has said yes. What the contract gives them is a cost they can see beforehand: the cash stays theirs, turns into shares of the fund at its own price, and earns half of every fee and the fund's yield meanwhile. For an outside provider it beats holding the fund only if people use the exit: [the break-even is here](#a-fee-that-learns), and today's volumes do not reach it.

**Why would an issuer approve a contract?** It is a real decision, and it takes a signature. But it is one address to review instead of a crowd of them, it answers to the freeze and the clawback like any holder, and it delivers shares only to accounts the issuer's own token accepts. The issuer can take the approval back on any day, and the liquidity providers still leave with the cash.

**What if the vault runs out of cash?** Redemptions stop at a 10% reserve, the fee climbs until a desk finds it worth coming, and holders are back where they are today: waiting for the issuer. Nobody loses a share by trying.

**What if the price is wrong?** The feeds have to agree, and even when they do, the price may not leave a band of 0.5% a day. A big lie gets a stop, and a [real attack](#the-sunday-somebody-moved-the-price) is replayed to show it. A small one loses money inside the day. What is left is a thief with every key who moves the price one step a day while nobody looks, and [we measured that](#if-somebody-steals-the-keys). A fund that really falls faster also stops, on purpose.

**Why not RedStone Settle, Symbiotic's Liquid Lane or Multiliquid?** They are good, and they answer the same question with professional market makers. We found none of them live on Stellar. Here the cash is in the open for anybody to provide, and the contract is built around what Stellar adds: an issuer that can take back what the vault has just bought.

**Who earns, and from what?** Anybody can take any of these seats, there is no list to be on, except where the fund's own issuer has to approve who holds it. None of them is a promise: on mainnet today there is no volume, and each can lose.

| Seat | Earns | Can lose |
|:--|:--|:--|
| Liquidity provider | half of every fee, and the fund's yield on the shares the vault holds | its part of a clawback or of a fall in the fund, and patience while the cash is out |
| Desk that brings cash back | the other half, saved up for whoever comes | the wait until it can redeem the shares it bought |
| Liquidator | what the vault pays for the collateral above the debt it repaid | the network fee, if somebody is faster |
| Repo lender | the interest both sides signed | a clawback in the middle of the deal |
| Us | nothing: no owner's cut, no token | |

**Is it ready for real money?** For [a few dollars of ours](#on-mainnet-with-real-money), yes. For anybody else's, no. It has not been audited by a third party, the admin is one key and not a multisig, and no issuer has approved it. [What mainnet takes](#how-to-run) is listed, and none of it is a rewrite.

## Tested like it matters

126 contract tests, run against the network's real asset contract with approval, revocation and clawback on. Eight of them run the deployed bytes on [mainnet's ledger](#on-mainnets-own-ledger), two of those with [twenty funds](#twenty-funds-one-vault). Ten are for [our own bugs](contracts/clearexit_vault/src/regressions.rs), thirteen for [claims](contracts/clearexit_vault/src/claims.rs), eleven for [the fee](contracts/clearexit_vault/src/learning.rs), five run [the liquidation](contracts/liquidator/src/test.rs) on the bytes of Blend's own pool, eleven [the repo](contracts/repo/src/test.rs), and four hand [our keys to a thief](contracts/clearexit_vault/src/stolen_keys.rs). Four others run long random sequences of deposits, redemptions, exits, freezes and clawbacks and check after every step
that the vault is solvent and that each unit has an owner.

**The tests are tested too.** On every contract change, [cargo-mutants](https://github.com/AndriyAmaro/clearexit/actions/workflows/mutants.yml) breaks the code in 740 ways that compile and runs the tests against each. They notice 738. The two they miss change nothing: each turns `>` into `>=` where a tie gives the same result on both sides.
[The first run](https://github.com/AndriyAmaro/clearexit/actions/runs/52381110915) missed 84, and closing them is how we found the order of the feeds and the exact limits had no test.

### Twelve bugs we found in ourselves

Our first version was live, with every test and every public check green, and it had twelve defects. Each one now has [a test](contracts/clearexit_vault/src/regressions.rs). The three that taught us most:

| Defect | What it could do |
|:--|:--|
| Leaving in cash burned the whole share | the LP's tokens went to the other LPs. Our showcase exit did exactly this |
| Every token was assumed to have 7 decimals | a vault for SAFO would pay 1% of its price, and one for JQQQ would give its cash away. None was ever deployed |
| The daily limit let a price go up and down inside it all day | with two stolen feed keys, a thief could take $111,764 of a million in four minutes. It was on Testnet until 30 December |

[All twelve](docs/EVIDENCE.md#twelve-bugs-we-found-in-ourselves).

## How to run

The [live page](https://andriyamaro.github.io/clearexit/) needs no setup. To run the same demo from a clone, with Node 22.18+, one command:

```bash
git clone https://github.com/AndriyAmaro/clearexit && cd clearexit
npm ci --prefix web && npm start --prefix web   # then open http://localhost:4173/clearexit/
```

There are no environment variables to set and no key to provide. [AGENTS.md](AGENTS.md) says how long each command takes and how it ends. The rest, with Python 3 as well:

```bash
python3 tools/check.py                          # audit the live deployment, about a minute
python3 tools/check.py --mainnet                # audit the vault on mainnet, a few seconds
node tools/exit_log.mjs                         # how much of three Treasury funds could be sold right now
node tools/heartbeat.mjs                        # the five journeys from a terminal, about 5 minutes
node tools/watch.mjs                            # what the watchman sees right now
node tools/ready.mjs USTRY                      # how much of any token could be sold now, and what an exit still needs
node examples/open_vault.mjs                    # a vault of your own on Testnet, in under a minute
node tools/liquidate.mjs                        # a loan goes bad and is liquidated, about 40 minutes
```

The contracts, with Rust 1.101.0 (target `wasm32v1-none`) and [Stellar CLI](https://developers.stellar.org/docs/tools/cli) 30.0.1:

```bash
cargo test                                      # 126 tests
stellar contract build
node scripts/deploy_testnet.mjs                 # your own deployment, eight scenarios included, about 5 minutes
node scripts/deploy_blend.mjs                   # a Blend market beside it, and the liquidation, about 35 minutes
node scripts/deploy_repo.mjs                    # a repo account, a deal repaid and one that is not, about 3 minutes
```

**Redeem from your own app.** The Stellar SDK builds the client from the contract on the ledger, so there is nothing to generate. A quote and one call, with no approval step; the user signs the token amount and a minimum, so a fee that moved cannot surprise them. [`examples/redeem.mjs`](examples/redeem.mjs) is the whole program, and CI runs it on every push:

```js
const vault = await contract.Client.from({ contractId, rpcUrl, networkPassphrase, publicKey, signTransaction });
const quote = (await vault.preview_redeem({ rwa_amount })).result.unwrap();      // executable: false when it would fail
const redemption = await vault.redeem_muxed({ from, to: 'M…', rwa_amount, min_usdc_out: (quote.net_usdc * 995n) / 1000n });
await redemption.signAndSend();
```

| Path | What is in it |
|:--|:--|
| `contracts/clearexit_vault` | the vault: deposits, redemptions, exits, claims, the learned fee, clawback accounting |
| `contracts/oracle_guard` | SEP-40 median, quorum, daily price limit, circuit breaker |
| `contracts/liquidator` | liquidates a Blend loan and sells the collateral to the vault, in one transaction |
| `contracts/repo` | cash against shares until a date, and dollars for the lender if nobody repays |
| `contracts/price_feed` | a SEP-40 feed with attested NAV |
| `contracts/test_issuer` | administers the two test assets: faucet, approval, clawback |
| `web`, `examples` | the page: static, reads and signs from the browser; a redemption from another app; a vault of your own |
| `tools`, `scripts` | auditor, watchman, heartbeat, liquidator, mainnet copy, exit meter, deployment to Testnet and to mainnet |

**Going to mainnet with other people's money** takes an audit, feeds operated by independent providers, an issuer that approves the vault, a multisig admin, and LPs. None of it needs a rewrite. `node scripts/deploy_mainnet.mjs` shows what a vault would cost there and sends nothing; [ADOPT.md](docs/ADOPT.md) is the whole path.

Built for [Stellar Hacks: Full Orbit](https://dorahacks.io/hackathon/stellar-hacks-full-orbit/detail) by Andri Amaro with Claude as a coding agent. [MIT license](LICENSE).
