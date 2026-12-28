// ClearExit dashboard runtime check (Node, uses the web app's own SDK copy).
// Exercises the exact read paths the zero-wallet dashboard runs in the browser:
// get_state, check_invariants, get_safe_price and a live preview_redeem quote
// through Soroban RPC simulation with the public demo account. Read-only.
//
//   node tools/web_runtime_check.mjs
//
// Exit code 0 only if every runtime path returns the expected live values.
import { createRequire } from 'node:module';
const require = createRequire(import.meta.url);
const {
  Account, Contract, Networks, TransactionBuilder, nativeToScVal, rpc, scValToNative,
} = require('../web/node_modules/@stellar/stellar-sdk');
import { readFileSync } from 'node:fs';

const dep = JSON.parse(readFileSync(new URL('../deployment/testnet.json', import.meta.url), 'utf8'));
const server = new rpc.Server('https://soroban-testnet.stellar.org');
const DEMO = dep.accounts['clearexit-demo'];
const VAULT = dep.contracts.clearexit_vault.contract_id;
const GUARD = dep.contracts.oracle_guard.contract_id;

let failed = 0;
function check(name, ok, detail) {
  if (!ok) failed += 1;
  console.log(`${ok ? 'PASS' : 'FAIL'}  ${name}  ${detail}`);
}

async function sim(id, method, args = []) {
  const account = new Account(DEMO, '0');
  const contract = new Contract(id);
  const tx = new TransactionBuilder(account, { fee: '100', networkPassphrase: Networks.TESTNET })
    .addOperation(contract.call(method, ...args))
    .setTimeout(30)
    .build();
  const s = await server.simulateTransaction(tx);
  if (rpc.Api.isSimulationError(s)) throw new Error(`${method}: ${s.error}`);
  return scValToNative(s.result.retval);
}

const state = await sim(VAULT, 'get_state');
check('get_state', BigInt(state.total_shares) > 0n && BigInt(state.actual_usdc) > 0n,
  `shares=${state.total_shares} usdc=${state.actual_usdc}`);

const inv = await sim(VAULT, 'check_invariants');
check('check_invariants all_hold', inv.all_hold === true, JSON.stringify(inv));

const price = await sim(GUARD, 'get_safe_price');
check('get_safe_price quorum', price.fresh_feeds === '3' || price.fresh_feeds === 3 || Number(price.fresh_feeds) >= 2,
  `median=${price.median_price} spread=${price.spread_bps} fresh=${price.fresh_feeds}/${price.total_feeds}`);

const preview = await sim(VAULT, 'preview_redeem', [nativeToScVal(3000n * 10000000n, { type: 'i128' })]);
check('preview_redeem 3000 tTBILL', BigInt(preview.net_usdc) > 0n,
  `net=${preview.net_usdc} executable=${preview.executable}`);

const ledger = await server.getLatestLedger();
check('RPC protocol is 30 (Bell)', Number(ledger.protocolVersion) === 30, `protocol=${ledger.protocolVersion} ledger=${ledger.sequence}`);

console.log(failed === 0 ? '\nWEB RUNTIME: PASS' : '\nWEB RUNTIME: FAIL');
process.exit(failed === 0 ? 0 : 1);
