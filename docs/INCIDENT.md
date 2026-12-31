# Incident runbook

The [watchman](../tools/watch.mjs) takes step 1 of "A feed is wrong" and of "The issuer claws tokens back" by itself each time it runs (scheduled every half hour, when GitHub starts it) for the vaults of this deployment.

Who acts, with which call, and what stays open meanwhile. Withdrawals stay open in every case below. The first four were rehearsed on Testnet; the transactions are in [the evidence](EVIDENCE.md#what-happened-on-testnet).

## A feed is wrong

**Signal:** `get_safe_price` fails with `OracleDeviationExceeded` (7). Redemptions already stopped by themselves.

1. Anyone calls `evaluate_and_trip()` on the guard, so a feed that "recovers" does not reopen the vault before someone looks.
2. The operator of the wrong feed corrects it.
3. The admin calls `reset_circuit_breaker()`. It fails while the feeds still disagree.

## The price moved more than the daily limit

**Signal:** `get_safe_price` fails with `PriceMovedTooFast` (10). The feeds may agree with each other.

1. Anyone calls `evaluate_and_trip()`.
2. The feed operators check the NAV against the fund. If it is wrong, each corrects its feed, and the admin calls `reset_circuit_breaker()`.
3. If the fund really moved, nobody can force the price through. The limit grows by 0.5% for each day since the anchor; once it covers the move, the admin resets the breaker. LPs can leave the whole time.

## A feed key was stolen

**Signal:** a feed publishes a price its operator did not sign, or the median climbs or falls by close to 0.5% every day with no news from the fund.

1. The admin calls `manual_trip()` on the guard. Redemptions, sales to desks and deposits that need a price stop at once.
2. The operator moves its feed to a new key and publishes the right price. The admin calls `reset_circuit_breaker()`.
3. If the operator cannot get its feed back, leave the breaker tripped. Nobody can replace a feed in a live guard, so the way out is a new guard and a new vault, and LPs move by withdrawing, which never asks for a price.
4. Publish what happened and how much was sold at the wrong price: every redemption is an event, with its price.

## The issuer claws tokens back

**Signal:** `check_invariants().no_unreconciled_clawback` is false.

1. Anyone calls `reconcile_clawback()`. The `ClawbackReconciled` event has the amount, and the loss is shared by the pool and the claims. Above 5% of the inventory the vault enters quarantine: no deposits, no redemptions.
2. The admin asks the issuer for the reason and publishes it. A court order against one holder is not a problem with the fund.
3. Desks can still buy the remaining tokens with `settle_rwa`, which brings cash in for the LPs that are leaving.
4. The admin calls `clear_quarantine()`. Losses start counting from zero.

## The issuer freezes the vault

**Signal:** redemptions and `settle_rwa` fail inside the asset contract; `withdraw_pro_rata` starts to return `claimed_rwa`.

1. The admin calls `set_paused(true)`: no new money should enter a frozen vault.
2. LPs that want to leave do so at once. They get their cash, and a claim on the tokens.
3. When the freeze is lifted, each LP calls `claim_rwa(owner, to)`, or `redeem_claim` to be paid in USDC.
4. The admin calls `set_paused(false)`.

## No price

**Signal:** quotes come back with `executable: false` and redemptions fail with `OracleUnavailable` (20). Either fewer than two feeds are fresh, or the breaker is latched.

- **The NAV attestation expired.** Each feed operator calls `attest_nav` with the fund's latest NAV. For this deployment that is due by the `nav_attestation` date in `deployment/testnet.json`.
- **Reflector stopped** (live XLM vault only). Wait. The vault pays again when a price less than an hour old arrives.

## The cash ran out

**Signal:** quotes come back with `executable: false` while `get_safe_price` answers, and redemptions fail with the vault's liquidity error.

1. Nothing is broken, and nobody has to act: the fee, and the reward for desks with it, climbs up to double each day until one comes. `get_liquidity()` shows both, and what is in the pot.
2. To shorten the wait, tell the desks the issuer has approved. `preview_settle(amount)` gives them the exact price and reward.
3. If the reward sits at its maximum and nobody comes, the base fee is too low for this token. The admin can propose a higher one, public for a day before it applies.

## A loan backed by the fund goes bad

**Signal:** Blend accepts `new_auction` for the borrower.

1. Anyone opens the auction, then calls `liquidate` on the liquidator contract with the cash and the least profit it wants. It fails with `ProfitTooSmall` (3) until the auction offers enough, usually a quarter of an hour in, and a failed call costs only the network fee.
2. If it fails inside the vault, the vault is short of cash or has no safe price: see the two sections above. A smaller `percent` takes part of the auction.

[`tools/liquidate.mjs`](../tools/liquidate.mjs) is a working robot to start from: from the auction on, it does exactly this.

## The deployment is about to expire

Contract storage on Stellar has to be paid for. `tools/check.py` prints the days left, and the [heartbeat](../.github/workflows/heartbeat.yml) extends it each time it runs. By hand: `node tools/heartbeat.mjs`, from any computer, without keys.

## Testnet was reset

Everything on Testnet is gone, ours included. `stellar contract build && node scripts/deploy_testnet.mjs` deploys the contracts and repeats the first eight scenarios in about 5 minutes, and `node scripts/deploy_blend.mjs` the liquidation in about 35; commit the new files in `deployment/` and the page and the auditor follow it.
