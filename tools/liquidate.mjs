// A liquidation robot with no key and no approval from the issuer, on the Blend market in deployment/blend.json.
//
//   node tools/liquidate.mjs     (Node 22.18+, after npm ci in web/)   about 40 minutes, in real time
//
// Testnet has no strangers whose loans go bad, so it first takes out a loan itself, as large as the
// market allows, and the interest does the rest. From there it does what any liquidator would do:
// opens the auction once Blend agrees that the loan is bad, waits until the auction pays, and
// repays the debt, sells the fund and takes the profit in one transaction. Then a desk refills the
// vault and the borrower repays what is left, so the next run finds the market as this one did.
import { appendFileSync, readFileSync } from 'node:fs';
import { BLEND_REQUEST, EXPLORER, ONE, addr, blendSubmit, call, fund, i128, read, sdk, submit, u32, untilAccepted, vec } from '../scripts/ledger.mjs';

const { Keypair, scValToNative, xdr } = sdk;
const load = (name) => JSON.parse(readFileSync(new URL(`../deployment/${name}.json`, import.meta.url)));
const [main, blend] = [load('testnet').contracts, load('blend').contracts];
const [VAULT, TBILL, TUSDC, ISSUER] = ['clearexit_vault', 'tTBILL', 'tUSDC', 'test_issuer'].map((n) => main[n].contract_id);
const [POOL, FEED, LIQUIDATOR] = ['pool', 'pool_feed', 'liquidator'].map((n) => blend[n].contract_id);
const RATE = 1_000_000_000_000n; // Blend's rates have 12 decimals
const EVERYTHING = 100_000n * ONE;
const LIQUIDATE_PERCENT = 50;
const MIN_LOAN = 1_000n * ONE;
const MIN_PROFIT_PERCENT = 2n;

const fmt = (v) => (Number(v) / 1e7).toLocaleString('en-US', { maximumFractionDigits: 7 });
const report = (line) => {
  console.log(line);
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${line}\n\n`);
};
const [borrower, liquidator, desk] = [0, 0, 0].map(() => Keypair.random());
await Promise.all([borrower, liquidator, desk].map(fund));

const run = async (label, who, contract, method, args) => {
  const { tx, value } = await submit(label, who, call(contract, method, args));
  return { url: `${EXPLORER}/tx/${tx.hash}`, value: scValToNative(value), preimage: tx.preimage };
};
const faucet = (who, ...grants) => run('faucet', who, ISSUER, 'faucet',
  [addr(who.publicKey()), vec(grants.map(([asset, amount]) => vec([addr(asset), i128(amount)])))]);
const onBlend = (label, who, ...requests) => run(label, who, POOL, 'submit', blendSubmit(who.publicKey(), requests));

/** What the market can still lend: Blend stops at 95% of what was deposited. */
async function credit() {
  const { data, config } = await read(POOL, 'get_reserve', [addr(TUSDC)]);
  const supplied = (data.b_supply * data.b_rate) / RATE;
  const lent = (data.d_supply * data.d_rate) / RATE;
  return (supplied * BigInt(config.max_util)) / ONE - lent;
}

let loan = await credit();
if (loan < MIN_LOAN) {
  // An earlier run stopped halfway and its loan is still out. A lender makes room for a new one.
  const lender = Keypair.random();
  await fund(lender);
  await faucet(lender, [TUSDC, 2n * MIN_LOAN]);
  await onBlend('lend', lender, [BLEND_REQUEST.supplyCollateral, TUSDC, 2n * MIN_LOAN]);
  loan = await credit();
}
loan = (loan * 9_999n) / 10_000n; // the interest since this quote also counts against the limit
const { price } = await read(FEED, 'lastprice', [vec([xdr.ScVal.scvSymbol('Stellar'), addr(TBILL)])]);
// A loan at the limit: 90% of the fund and 95% of the dollar, less the 0.001% Blend insists on.
const collateral = (loan * 100_000_000n * ONE) / (price * 855n * 99_998n) + 1n;

await faucet(borrower, [TBILL, collateral], [TUSDC, ONE]);
await faucet(liquidator, [TUSDC, loan]);
const borrowed = await onBlend('borrow', borrower,
  [BLEND_REQUEST.supplyCollateral, TBILL, collateral], [BLEND_REQUEST.borrow, TUSDC, loan]);
report(`A loan of ${fmt(loan)} tUSDC against ${fmt(collateral)} tTBILL: ${borrowed.url}`);

const auction = [u32(0), addr(borrower.publicKey()), vec([addr(TUSDC)]), vec([addr(TBILL)]), u32(LIQUIDATE_PERCENT)];
await untilAccepted(POOL, 'new_auction', auction);
const opened = await run('open_auction', liquidator, POOL, 'new_auction', auction);
report(`The interest outgrew the collateral, so ${LIQUIDATE_PERCENT}% of the loan is up for auction: ${opened.url}`);

const minProfit = (loan * BigInt(LIQUIDATE_PERCENT) * MIN_PROFIT_PERCENT) / 10_000n;
const liquidate = [liquidator.publicKey(), POOL, borrower.publicKey()].map(addr)
  .concat(u32(100), addr(VAULT), i128(loan), i128(minProfit));
const approved = await read(TBILL, 'authorized', [addr(liquidator.publicKey())]).catch(() => false);
if (approved) throw new Error('the liquidator should not be approved to hold tTBILL');
await untilAccepted(LIQUIDATOR, 'liquidate', liquidate);
const won = await run('liquidate', liquidator, LIQUIDATOR, 'liquidate', liquidate);
const cash = await read(TUSDC, 'balance', [addr(liquidator.publicKey())]);
if (won.value < minProfit || cash !== loan + won.value) throw new Error(`profit ${won.value}, cash ${cash}`);
report(`**Liquidated, with ${fmt(won.value)} tUSDC of profit for an account the issuer never approved:** ${won.url}`);

const events = xdr.InvokeHostFunctionSuccessPreImage.fromXDR(won.preimage, 'base64').events();
const sold = scValToNative(events.at(-1).body().v0().data()).rwa_sold;
await faucet(desk, [TUSDC, 2n * sold], [TBILL, 0n]);
const refill = await run('refill_the_vault', desk, VAULT, 'settle_rwa', [addr(desk.publicKey()), i128(sold), i128(2n * sold)]);
const closed = await onBlend('repay_the_rest', borrower,
  [BLEND_REQUEST.repay, TUSDC, loan], [BLEND_REQUEST.withdrawCollateral, TBILL, EVERYTHING]);
report(`A desk refilled the vault (${refill.url}) and the borrower closed the loan (${closed.url})`);
if (Object.keys(closed.value.liabilities).length) throw new Error('the loan is still open');
report('LIQUIDATOR: PASS');
