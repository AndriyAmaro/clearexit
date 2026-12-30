# Security

ClearExit runs on Testnet, plus one small vault on mainnet with our own money, and has not been audited. Please do not deposit in it. This page says what it defends against, what it trusts, and what it does not solve.
The steps an operator takes during an incident are in [docs/INCIDENT.md](docs/INCIDENT.md).

## What must always hold

`check_invariants()` answers these at any ledger, the randomized tests check them after every step, and `tools/check.py` checks them on Testnet:

1. The vault holds at least the USDC in its books, pool and desks' pot together.
2. The vault holds at least the RWA in its books, pool and claims together.
3. No book is negative.
4. No clawback is waiting to be booked.
5. No value is left in the books without an LP to own it.

The first version checked 1 to 4, passed, and lost LPs' tokens anyway. The fifth is what that taught us.

## Threats

| Threat | Defense |
|:--|:--|
| One price feed is manipulated | median of the fresh feeds, at least two of three, all within 2% of each other. One honest fresh feed is enough to stop a price that two others agree on. We replay [the USTRY attack of February 2026](README.md#the-sunday-somebody-moved-the-price) against the deployed bytes |
| Every feed operator and the admin collude, or lose their keys | the tTBILL price may be at most 0.5% from its anchor, and no function lifts that. The anchor rolls once a day, on use, so at worst they reprice by two steps in 24 hours (about 1%) and then one a day, in public, while LPs leave. After N days without use, N + 1 steps fit at once, so the [watchman](tools/watch.mjs) is there to use it on quiet days. [Measured](contracts/clearexit_vault/src/stolen_keys.rs) on a vault of $1 million where nobody notices and nobody leaves: $3,352 gone after one day, $29,754 after a week |
| Stolen feed keys push the price up and down inside the daily limit, selling to the vault at the top and buying back at the bottom | the guard also returns the price the day started with. The vault pays the lower of the two for the fund and charges the higher, for sales, purchases, claims and deposits alike, so a lap loses money. The version before this one lost $111,764 of a million to 50 laps |
| A feed is stale, dated in the future, or its contract crashes | it is left out; without a quorum there is no price and no redemption |
| The same feed is registered twice to form a quorum | rejected at setup, by address; that each feed has a different operator is for the admin to ensure |
| Feeds disagree for a moment, then "recover" | anyone can latch the breaker with `evaluate_and_trip`; the admin can reset it only while the feeds are healthy |
| The issuer claws tokens back | `reconcile_clawback` books the loss, split between the pool and the claims; anyone can call it, every state change does it first, and the watchman looks too, every half hour or as often as GitHub starts it |
| Clawbacks sliced to stay under the quarantine limit | losses add up until the admin clears the quarantine, measured against what the vault held |
| The issuer freezes the vault, or refuses an LP | `withdraw_pro_rata` pays the cash and turns the tokens into a claim |
| An LP leaves early to push a loss on the others | it takes its share of both assets, and its claim still shares later clawbacks |
| Share price bent by a donation | shares follow the booked amounts; a donated token changes nothing |
| A token that counts in other units | the vault asks the token for its decimals once, when it is created, and refuses more than 18, or cash that does not have 7 |
| Someone redeems and restocks in a circle to farm the reward | at any one moment a lap costs the whole fee and pays back at most half of it. Redeeming, waiting for the fee to climb and then restocking can earn more than it cost, out of the pot, if no other desk comes first. That is what the pot is for: paying whoever brings cash to a dry vault. The LPs get the full price either way |
| Someone drains the pool to push the reward up | they pay the fee on the way, any desk can take the reward first, and it can never be more than the pot. What they can do is keep the vault dry until it is worth a desk's trip |
| The learned fee runs away | it stays between half and four times the base fee, and under 5%; holders sign a minimum |
| New money diluted by a wiped-out pool | deposits are refused while old shares exist over an empty pool |
| Price moves between signing and execution | the holder signs a minimum, a desk signs a maximum; the vault pays or takes the real price inside that limit |
| A hostile or stolen admin key | it can pause entries, lift a quarantine and trip the guard's breaker at once. After a public delay of one day it can change the base fee (up to 5%), which restarts the learning, the quarantine limit and the cash reserve (up to 50%, which stops redemptions sooner). It has no function that moves funds, blocks a withdrawal, changes the tokens, the oracle or the price limit, or upgrades the code. The feeds and the issuer have other keys |
| Someone uses the liquidator contract to get tTBILL, or another liquidator's cash | it holds nothing between calls and ends each one empty in both tokens. It can send the fund only to the vault named in the call, and the asset contract refuses any receiver the issuer did not approve. A caller who names a false pool or vault can lose only the cash it signed for |
| A repo borrower does not repay, or changes the offer before the lender's transaction lands | after the deal is due the lender alone can have the shares sold to the vault, and is paid first; it signs the exact terms, so any other offer is refused, and so is one whose shares were clawed back meanwhile |
| One side of a repo cannot receive USDC, on purpose or not | its money waits in the contract, in its name, and the other side gets its shares or its cash |
| A clawback aimed at one repo borrower reaches another's lender | it cannot: each borrower has a contract of its own, with one deal at a time |
| Someone configures a fresh contract before its owner does | there is no `initialize`: the constructor runs in the transaction that deploys |

## What the vault trusts

- **The USDC issuer.** Circle can freeze USDC like any issuer. If it froze the vault's USDC, nobody could be paid in cash until it was lifted. Claims do not help there. The exit fails whole, so no shares are burned.
- **The issuer's say over its own token.** A clawback is a real loss for LPs. ClearExit makes it visible and fair; it does not undo it.
- **The feeds' operators, up to the guard's limits.** A credit event that no feed reports yet lets holders exit at the old NAV, at the LPs' cost. The quarantine, the breaker and the 10% reserve limit that; they do not remove it.
- **Desks to restock at a fair moment.** `settle_rwa` is open to anyone at the oracle price, minus a reward paid by earlier fees. A desk that knows the next NAV will be higher buys at the old one, at the LPs' cost; at a yield of 4.2% a year, one day of that is about 0.01%.
- **The admin to be prompt.** Clearing a quarantine and resetting the breaker need its signature. Meanwhile holders wait, LPs do not.

## Who can do what

| Key | Can | Cannot |
|:--|:--|:--|
| Vault and guard admin | pause entries, lift a quarantine, trip and (on healthy prices) reset the breaker; after a public day, change the base fee, the quarantine limit and the cash reserve | move funds, stop a withdrawal, change a token, the oracle or the price limit, upgrade |
| Feed operator | publish its own price or NAV statement | move the price alone, or beyond the daily limit with the others |
| Issuer | approve, freeze and claw back its own token | touch the USDC, or stop an LP from taking its share of it |
| Liquidator contract | nothing: it has no admin and no storage | |
| Repo borrower | withdraw an offer nobody took, repay and take the shares back | take the shares while it owes, or change terms alone |
| Repo lender | have the shares sold to the vault once the deal is due | touch the shares, sell them early, or choose another buyer |
| Anyone | book a clawback, trip the breaker on a bad price, restock, liquidate, pay for storage | |

## What it is built on

`soroban-sdk` 30.1.0 and nothing else inside the contracts; versions are pinned in [`Cargo.lock`](Cargo.lock) and [`web/package-lock.json`](web/package-lock.json). On the ledger: the network's Stellar Asset Contract, the SEP-40 feeds the guard was given, and, for the liquidator only, a [Blend v2](https://github.com/blend-capital/blend-contracts-v2) pool. The vault does not depend on Blend.

## Known limits

- A liquidation is only as good as the vault's cash. If it cannot buy the whole lot at a safe price, the call is undone, and Blend's auction goes on without us. A lending market should cap its loans against a fund at what the vault can absorb.
- Our Blend market reads one feed, because Blend asks one contract for its prices. The vault that buys the collateral does not trust it: it asks its own guard.
- A repo has no margin call: until the deal is due, the haircut is all that covers a fall in the price. A clawback in the middle of a deal is the lender's loss, up to what the borrower still pays.
- A repo lender trusts the vault the borrower chose. Before lending, check that the account runs [the recorded code](deployment/repo.json) and that `get_parties` names a vault you know.
- If the issuer freezes a repo account, or its vault has no cash or no safe price, the lender waits. The debt does not grow meanwhile.
- A real fall of more than the daily limit also stops redemptions, until enough days pass. That is the price of the limit: holders wait, LPs do not.
- A holder can be paid a price up to a day old, and a desk can pay one: that is what the two prices cost honest users, about 0.01% for a fund that yields 4.2% a year. In the XLM vault, whose limit is 20% a day, it can be much more on a day that moves.
- Nobody can replace a feed in a live guard, the admin included. If a feed key is stolen for good, the way out is a new vault ([runbook](docs/INCIDENT.md#a-feed-key-was-stolen)).
- The admin, the issuer and the three feed operators have different keys on Testnet, but all of them are ours. With real money the admin should be a Stellar multisig account and the feeds should belong to different companies.
- The fee learns only as fast as time passes: after a sudden rush the vault can wait a day or two for a desk that wants much more than the last one did. If no desk is allowed to hold the token, no fee helps.
- A clawback changes the mix of the pool without a price, so the fee takes its new direction at the next trade.
- The desks' pot goes to the last LP out, when there is nothing left to restock.
- A claim is only as good as the token. If the issuer never lifts a freeze, the claim cannot be delivered; it can be sold to the vault while the pool has cash for it.
- The [vault on mainnet](README.md#on-mainnet-with-real-money) has one admin key, kept outside the repository, and a quorum of two feeds out of two: if either goes silent for a day, redemptions stop, and providers can still leave. No robot looks after it, because on mainnet one would need money to pay fees. Its price may move 1% a day from the last one used.
- The second vault prices XLM from one feed, with a daily limit of 20%.
- Our NAV statements last 45 days, so that this deployment outlives the judging. During that time the guard's one-hour freshness limit does not notice an operator who went silent; the expiry does. A real fund should sign one per business day.
- The code cannot be upgraded. A fix means a new vault, and LPs move by withdrawing.
- `test_issuer` approves and pays anyone who asks, so that anyone can try the page. A real issuer approves holders itself.

## Supply chain

CI builds the WASM on every push and proves that Testnet runs those exact bytes. It also scans for secrets and runs `cargo audit` and `npm audit`; the findings we accept, and why, are in
[tools/SECURITY_EXCEPTIONS.md](tools/SECURITY_EXCEPTIONS.md). The deployment keys live outside the repository, and the three robots need none. The exit meter writes to the branch `exit-data` with the token GitHub lends each run, in a job that installs no package. Every GitHub Action is pinned to a commit, not to a tag that its owner can move.

**The page.** In February 2025 [altered JavaScript in a wallet's page](https://www.nccgroup.com/research/in-depth-technical-analysis-of-the-bybit-hack/) had Bybit's signers approve a transaction they did not mean to, and about $1.5 billion left. Two things limit that here. The page's Content-Security-Policy runs scripts from its own origin only, so an injected or third-party script does not load. And there is nothing for a signature to replace: the contracts cannot be upgraded, and no call moves the vault's funds to an address of the admin's choice. What this does not cover is somebody who can publish the page itself. A real operator should sign on a device that shows the call, and not trust any page, ours included.

## Report a vulnerability

Open a [GitHub security advisory](https://github.com/AndriyAmaro/clearexit/security/advisories/new); it stays private until there is a fix. Say what you did, what happened and which contract it was. Please test on your own deployment (`node scripts/deploy_testnet.mjs` makes one in about 5 minutes), not on somebody else's money. Contracts cannot be upgraded, so a fix is a new vault, and the notice asks LPs to leave the old one. There is no bounty.
