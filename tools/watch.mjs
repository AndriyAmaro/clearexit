// The watchman: does for a vault what anyone is allowed to do, so nobody has to remember to.
// No keys, no secrets, no role: it signs with a throwaway account.
//
//   node tools/watch.mjs [vault id ...]     (Node 22.18+, after npm ci in web/)
//
// It books a clawback the vault has not noticed yet, moves the anchor of the daily price limit
// once a day, and trips the breaker when the feeds disagree. It writes only when there is
// something to do, and fails if an invariant is broken after that.
import { CONTRACT_ERROR, DEPLOYMENT, server, simulateCall } from '../web/src/lib/stellar.ts';
import { invoke, throwawayAccount } from '../web/src/lib/journeys.ts';
import { appendFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const { nativeToScVal, xdr } = createRequire(import.meta.url)('../web/node_modules/@stellar/stellar-sdk');

const DAY = 86_400n;
const DISAGREE = 7; // OracleError::OracleDeviationExceeded
const REFUSALS = { 5: 'the breaker is tripped', 6: 'too few fresh feeds', 7: 'the feeds disagree', 10: 'the price moved too fast' };

const lines = [];
function report(text) {
  console.log(text);
  lines.push(text);
}

let account;
async function act(contract, method, why) {
  account ??= await throwawayAccount();
  const { hash } = await invoke(account, contract, method);
  report(`  acted: ${why}. ${method} ${DEPLOYMENT.network.explorer}/tx/${hash}`);
}

/** 0 if the guard answers with a price, or the number of its error. */
async function refusal(guard) {
  try {
    await simulateCall(guard, 'get_safe_price');
    return 0;
  } catch (error) {
    const code = CONTRACT_ERROR.exec(String(error))?.[1];
    if (!code) throw error;
    return Number(code);
  }
}

async function watch(vault) {
  const { oracle_guard: guard, rwa_token: rwa } = await simulateCall(vault, 'get_state');
  report(`vault ${vault}`);

  const { unreconciled_rwa_shortfall: fund, unreconciled_usdc_shortfall: cash } =
    await simulateCall(vault, 'get_clawback_summary');
  if (fund > 0n || cash > 0n) {
    await act(vault, 'reconcile_clawback', `${fund} fund units and ${cash} dollar units had left without the vault`);
  } else report('  balances match the books');

  const refused = await refusal(guard);
  const { anchor, asset, feeds, circuit_breaker_tripped: tripped } = await simulateCall(guard, 'get_config');
  const { closeTime } = await server.getLatestLedger();
  if (refused === DISAGREE && !tripped) {
    // Feeds that disagree mean one of them is wrong. Hold until a person has looked, even if they
    // agree again. Stale feeds and fast prices need no latch: the guard refuses them by itself.
    await act(guard, 'evaluate_and_trip', 'the feeds disagree');
  } else if (refused) {
    report(`  redemptions are closed: ${REFUSALS[refused] ?? `guard error ${refused}`}`);
    console.log(`::warning::${vault}: ${REFUSALS[refused] ?? refused}`);
  } else if (BigInt(closeTime) - anchor.timestamp >= DAY) {
    // Without this, days nobody redeemed would add up to a wider limit.
    await act(guard, 'check_and_get_price', 'the daily price limit was measured from an old price');
  } else report('  price is safe, and the daily limit is measured from a price of the last 24 hours');

  const key = xdr.ScVal.scvVec([xdr.ScVal.scvSymbol(asset[0]), nativeToScVal(asset[1], { type: asset[0] === 'Other' ? 'symbol' : 'address' })]);
  for (const feed of feeds) {
    const nav = await simulateCall(feed, 'attestation', [key]).catch(() => null); // only our feeds have one
    if (nav && nav.valid_until - BigInt(closeTime) < 7n * DAY) {
      const end = new Date(Number(nav.valid_until) * 1000).toISOString();
      report(`  the NAV of ${rwa} on feed ${feed} ends ${end}`);
      console.log(`::warning::NAV on ${feed} ends ${end}`);
    }
  }

  const { all_hold } = await simulateCall(vault, 'check_invariants');
  report(`  invariants ${all_hold ? 'hold' : 'BROKEN'}`);
  return all_hold;
}

const { clearexit_vault, live_vault } = DEPLOYMENT.contracts;
const asked = process.argv.slice(2).filter(Boolean);
const vaults = asked.length ? asked : [clearexit_vault.contract_id, live_vault.contract_id];
let healthy = true;
for (const vault of vaults) healthy = (await watch(vault)) && healthy;
report(healthy ? 'WATCH: PASS' : 'WATCH: FAIL');
if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `\`\`\`\n${lines.join('\n')}\n\`\`\`\n`);
process.exitCode = healthy ? 0 : 1;
