// A Blend v2 lending market on Testnet that takes tTBILL as collateral, one loan in it that goes bad,
// and its liquidation through the vault in deployment/testnet.json, recorded in deployment/blend.json.
//
//   node scripts/deploy_blend.mjs     about 35 minutes: the interest and the auction run in real time
//
// Every Blend contract is created from the bytes Blend itself uploaded to Testnet. The market is our
// own because the public one asks for a deposit of BLND, which only Blend can issue: ours is tBLND.
// The issuer of tTBILL has to approve the pool and the liquidator contract, so this needs the keys
// that deploy_testnet.mjs left in ~/.clearexit-keys.
import { createHash, randomBytes } from 'node:crypto';
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { ONE, PASSPHRASE, addr, bool, call, fund, i128, other, read, sdk, sleep, submit, u32, u64, vec } from './ledger.mjs';

const { Address, Asset, Keypair, Operation, hash, nativeToScVal, scValToNative, xdr } = sdk;
const root = new URL('..', import.meta.url).pathname;
const main = JSON.parse(readFileSync(join(root, 'deployment/testnet.json')));
const id = (name) => main.contracts[name].contract_id;
const [VAULT, TBILL, TUSDC, ISSUER] = ['clearexit_vault', 'tTBILL', 'tUSDC', 'test_issuer'].map(id);
const WASM = join(process.env.WASM_DIR || join(root, 'target/wasm32v1-none/release'), 'clearexit_liquidator.wasm');
// github.com/blend-capital/blend-utils, testnet.contracts.json
const COMET_FACTORY = 'CDX2TKELFKHP2MWISDCXWWZ73CL7F57GHYRJAWJWNOTLNJNNM7XLT4JY';
const BLEND = {
  pool_factory: '31328050548831f63d2b72e37bcfd0bb7371b7907135755dbe09ed434d755ca9',
  backstop: 'c1f4502a757e25c611f5a159bc1ab0eef64085adac6c68123dca66e87faffbc2',
  comet: '8abc28913035c07411ed5d134e6bfeab4723d97ddd4d1a22a0605d35c94d1a36',
  pool: 'a41fc53d6753b6c04eb15b021c55052366a4c8e0e21bc72700f461264ec1350e',
};
const COLLATERAL = 10_000n * ONE;
const CASH = 5_000n * ONE;
const MIN_PROFIT = 100n * ONE;
const PROFIT_TOO_SMALL = 'Error(Contract, #3)';

const KEY_DIR = join(homedir(), '.clearexit-keys');
const saved = readdirSync(KEY_DIR).map((f) => JSON.parse(readFileSync(join(KEY_DIR, f))));
const owner = (role) => {
  const wanted = main.accounts[`clearexit-${role}`];
  const secret = saved.map((k) => k[`clearexit-${role}`]).find((s) => s && Keypair.fromSecret(s).publicKey() === wanted);
  if (!secret) throw new Error(`no key of ${role} in ${KEY_DIR}`);
  return Keypair.fromSecret(secret);
};
const NEW = ['pool_admin', 'pool_feed_operator', 'tblnd_issuer', 'lender', 'borrower', 'liquidator'];
const keys = Object.fromEntries(NEW.map((r) => [r, Keypair.random()]));
const secrets = Object.fromEntries(NEW.map((r) => [`clearexit-${r}`, keys[r].secret()]));
writeFileSync(join(KEY_DIR, `blend-${Date.now()}.json`), JSON.stringify(secrets, null, 2), { mode: 0o600 });
const G = Object.fromEntries(NEW.map((r) => [r, keys[r].publicKey()]));
Object.assign(keys, { issuer: owner('issuer'), custodian: owner('custodian') });

const setup = [];
const story = [];
const contracts = {};
const run = async (list, label, who, contract, method, args, note) => {
  const { tx, value } = await submit(label, keys[who], call(contract, method, args), note);
  list.push(tx);
  return scValToNative(value);
};
async function create(name, wasmHash, args, salt = randomBytes(32)) {
  const { tx, value } = await submit(`deploy_${name}`, keys.pool_admin, Operation.createCustomContract({
    address: Address.fromString(G.pool_admin), wasmHash: Buffer.from(wasmHash, 'hex'), constructorArgs: args, salt,
  }));
  contracts[name] = { contract_id: scValToNative(value), wasm_hash: wasmHash, deploy_tx: tx };
  return contracts[name].contract_id;
}
/** Where a contract will live. The factory and the backstop each have to know the other's address. */
const futureId = (salt) => Address.contract(hash(xdr.HashIdPreimage.envelopeTypeContractId(
  new xdr.HashIdPreimageContractId({
    networkId: hash(Buffer.from(PASSPHRASE)),
    contractIdPreimage: xdr.ContractIdPreimage.contractIdPreimageFromAddress(
      new xdr.ContractIdPreimageFromAddress({ address: Address.fromString(G.pool_admin).toScAddress(), salt }),
    ),
  }),
).toXDR())).toString();
const bytes = (b) => xdr.ScVal.scvBytes(b);
const stellar = (a) => vec([xdr.ScVal.scvSymbol('Stellar'), addr(a)]);
const struct = (types, value) =>
  nativeToScVal(value, { type: Object.fromEntries(Object.keys(value).map((k) => [k, ['symbol', types[k] ?? types.rest]])) });
const faucet = (who, asset, amount, note) =>
  run(setup, `faucet_${who}_${asset === TBILL ? 'tTBILL' : 'tUSDC'}`, who, ISSUER, 'faucet',
    [addr(G[who]), vec([vec([addr(asset), i128(amount)])])], note);
const fmt = (v) => (Number(v) / 1e7).toLocaleString('en-US', { maximumFractionDigits: 7 });

console.log('== Accounts');
await Promise.all(NEW.map((r) => fund(keys[r])));
await faucet('tblnd_issuer', TUSDC, 50_000n * ONE);
await faucet('lender', TUSDC, 9_400n * ONE);
await faucet('borrower', TUSDC, 0n);
await faucet('borrower', TBILL, COLLATERAL, 'the issuer approves the borrower, who gets 10,000 tTBILL');
await faucet('liquidator', TUSDC, CASH, 'the liquidator gets 5,000 tUSDC and no approval to hold tTBILL');

console.log('== Blend, from its own bytes');
const blnd = new Asset('tBLND', G.tblnd_issuer);
const sac = await submit('deploy_tBLND', keys.pool_admin, Operation.createStellarAssetContract({ asset: blnd }));
const TBLND = scValToNative(sac.value);
contracts.tBLND = { contract_id: TBLND, asset: `tBLND:${G.tblnd_issuer}`, deploy_tx: sac.tx };
const comet = await run(setup, 'create_comet_pool', 'tblnd_issuer', COMET_FACTORY, 'new_c_pool', [
  bytes(randomBytes(32)), addr(G.tblnd_issuer), vec([addr(TBLND), addr(TUSDC)]),
  vec([i128(8_000_000), i128(2_000_000)]), vec([i128(200_000n * ONE), i128(50_000n * ONE)]), i128(30_000),
], 'the 80:20 pool whose shares insure a Blend market');
contracts.comet = { contract_id: comet, wasm_hash: BLEND.comet, deploy_tx: setup.pop() };
const factorySalt = randomBytes(32);
const backstop = await create('backstop', BLEND.backstop,
  [addr(comet), addr(G.tblnd_issuer), addr(TBLND), addr(TUSDC), addr(futureId(factorySalt)), vec([])]);
const factory = await create('pool_factory', BLEND.pool_factory, [xdr.ScVal.scvMap([
  ['backstop', addr(backstop)], ['blnd_id', addr(TBLND)], ['pool_hash', bytes(Buffer.from(BLEND.pool, 'hex'))],
].map(([k, val]) => new xdr.ScMapEntry({ key: xdr.ScVal.scvSymbol(k), val })))], factorySalt);

console.log('== The market: borrow tUSDC against tTBILL');
const feed = await create('pool_feed', main.contracts.feed_a.wasm_hash,
  [addr(G.pool_feed_operator), addr(G.pool_feed_operator), u32(7), stellar(TUSDC)]);
const nav = (await read(id('feed_a'), 'lastprice', [other('tTBILL')])).price;
const until = u64(main.nav_attestation.valid_until);
const attest = (asset, value, bps, note) =>
  run(setup, `pool_feed_${asset === TBILL ? 'tTBILL' : 'tUSDC'}`, 'pool_feed_operator', feed, 'attest_nav',
    [addr(G.pool_feed_operator), stellar(asset), i128(value), u32(bps), until], note);
await attest(TUSDC, ONE, 0, 'a dollar is a dollar');
await attest(TBILL, nav, main.nav_attestation.yield_bps, `NAV ${fmt(nav)}, accruing 4.20% a year`);
const pool = await run(setup, 'deploy_pool', 'pool_admin', factory, 'deploy',
  [addr(G.pool_admin), nativeToScVal('ClearExit test market'), bytes(randomBytes(32)), addr(feed), u32(1_000_000), u32(4), i128(ONE)]);
contracts.pool = { contract_id: pool, wasm_hash: BLEND.pool, deploy_tx: setup.pop() };
const wasm = readFileSync(WASM);
const wasmHash = createHash('sha256').update(wasm).digest('hex');
const upload = await submit('upload_clearexit_liquidator', keys.pool_admin, Operation.uploadContractWasm({ wasm }));
const liquidator = await create('liquidator', wasmHash, []);
Object.assign(contracts.liquidator, { wasm: 'clearexit_liquidator', wasm_upload_tx: upload.tx });
for (const [name, holder] of [['pool', pool], ['liquidator_contract', liquidator]]) {
  await run(setup, `issuer_approves_${name}`, 'issuer', ISSUER, 'set_authorized', [addr(TBILL), addr(holder), bool(true)],
    `the issuer approves the ${name.replace('_', ' ')} as a holder of tTBILL`);
}
for (const [asset, factor] of [[TUSDC, 9_500_000], [TBILL, 9_000_000]]) {
  const config = struct({ supply_cap: 'i128', enabled: 'bool', rest: 'u32' }, {
    c_factor: factor, decimals: 7, enabled: true, index: 0, l_factor: factor, max_util: 9_500_000, r_base: 100_000,
    r_one: 500_000, r_three: 15_000_000, r_two: 5_000_000, reactivity: 20, supply_cap: 100_000_000n * ONE, util: 8_000_000,
  });
  const name = asset === TBILL ? 'tTBILL' : 'tUSDC';
  await run(setup, `queue_reserve_${name}`, 'pool_admin', pool, 'queue_set_reserve', [addr(asset), config]);
  await run(setup, `set_reserve_${name}`, 'pool_admin', pool, 'set_reserve', [addr(asset)]);
}
await run(setup, 'insure_the_pool', 'tblnd_issuer', backstop, 'deposit', [addr(G.tblnd_issuer), addr(pool), i128(100n * ONE)]);
await run(setup, 'activate_pool', 'pool_admin', pool, 'set_status', [u32(0)], 'Blend opens a market only once it is insured');

console.log('== A loan that goes bad');
const lend = (label, who, list, note) => run(story, label, who, pool, 'submit', [
  addr(G[who]), addr(G[who]), addr(G[who]),
  vec(list.map(([request_type, address, amount]) =>
    struct({ request_type: 'u32', address: 'address', amount: 'i128' }, { address, amount, request_type }))),
], note);
await lend('s9_lend', 'lender', [[2, TUSDC, 9_400n * ONE]], 'a lender puts 9,400 tUSDC into the market');
const priced = (await read(feed, 'lastprice', [stellar(TBILL)])).price;
// All the credit there is, less the 0.001% Blend insists on. The interest does the rest.
const debt = (((COLLATERAL * priced) / ONE) * 855n * 99_998n) / 100_000_000n;
await lend('s9_borrow', 'borrower', [[2, TBILL, COLLATERAL], [4, TUSDC, debt]],
  `a borrower puts up 10,000 tTBILL and borrows ${fmt(debt)} tUSDC, all the market allows`);

/** Asks every few seconds, for up to an hour, until the network would accept the call. */
async function until_accepted(contract, method, args, onRefusal = () => {}) {
  for (const start = Date.now(); Date.now() - start < 3_600_000; await sleep(4000)) {
    try {
      return await read(contract, method, args);
    } catch (e) {
      onRefusal(/Error\(Contract, #\d+\)/.exec(e.message)?.[0] ?? e.message);
    }
  }
  throw new Error(`${method} was still refused after an hour`);
}
const auction = [u32(0), addr(G.borrower), vec([addr(TUSDC)]), vec([addr(TBILL)]), u32(50)];
console.log('  waiting for the interest to pass what the collateral covers');
await until_accepted(pool, 'new_auction', auction);
const opened = await run(story, 's9_open_auction', 'lender', pool, 'new_auction', auction,
  'the debt has outgrown the collateral: anyone may put half of the loan up for auction');

const liquidate = [addr(G.liquidator), addr(pool), addr(G.borrower), u32(100), addr(VAULT), i128(CASH), i128(MIN_PROFIT)];
let refused;
console.log(`  waiting for a profit of ${fmt(MIN_PROFIT)} tUSDC`);
await until_accepted(liquidator, 'liquidate', liquidate, (error) => {
  if (error === PROFIT_TOO_SMALL) refused ??= error;
});
if (!refused) throw new Error('an early liquidation was never refused');
const profit = await run(story, 's9_liquidate', 'liquidator', liquidator, 'liquidate', liquidate);
const liquidated = story.at(-1);
liquidated.note = `one transaction: the loan repaid to Blend, the tTBILL sold to the vault, ${fmt(profit)} tUSDC of profit for an account that may not hold tTBILL`;
const events = xdr.InvokeHostFunctionSuccessPreImage.fromXDR(liquidated.preimage, 'base64').events();
const { rwa_sold } = scValToNative(events.at(-1).body().v0().data());
const paid = await run(story, 's9_desk_refills_the_vault', 'custodian', VAULT, 'settle_rwa',
  [addr(main.accounts['clearexit-custodian']), i128(rwa_sold), i128(COLLATERAL)]);
story.at(-1).note = `a desk takes the ${fmt(rwa_sold)} tTBILL off the vault for ${fmt(paid)} tUSDC`;

writeFileSync(join(root, 'deployment/blend.json'), JSON.stringify({
  accounts: G,
  contracts,
  setup_transactions: setup,
  scenarios: {
    scenario_9_blend_liquidation: {
      description: 'A loan on a Blend v2 market backed by tTBILL goes bad. The issuer never approved the liquidator to hold tTBILL, and in one transaction it repays Blend, sells the collateral to the vault and has its cash back with a profit.',
      transactions: story,
      auction_opened_at_ledger: opened.block,
      too_early_simulation: { submitted_on_chain: false, error: `HostError: ${refused}`, error_meaning: 'LiquidatorError::ProfitTooSmall' },
    },
  },
}, null, 2) + '\n');
console.log('== deployment/blend.json written. Now: python3 tools/check.py');
