// A repo account on Testnet and two deals in it, recorded in deployment/repo.json: one is rolled
// three times and repaid, and in the other the borrower never comes back.
//
//   node scripts/deploy_repo.mjs     about 5 minutes: the second deal has to fall due
//
// The collateral is the tTBILL of deployment/testnet.json and the buyer is its vault. The issuer of
// tTBILL has to approve the repo account, so this needs the keys that deploy_testnet.mjs left in
// ~/.clearexit-keys.
import { createHash, randomBytes } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import {
  ONE, addr, bool, call, fund, i128, newKeys, read, refusal, savedKey, sdk, submit, u64, untilAccepted, vec,
} from './ledger.mjs';

const { Address, Operation, nativeToScVal, scValToNative } = sdk;
const root = new URL('..', import.meta.url).pathname;
const main = JSON.parse(readFileSync(join(root, 'deployment/testnet.json')));
const [VAULT, TBILL, TUSDC, ISSUER] = ['clearexit_vault', 'tTBILL', 'tUSDC', 'test_issuer'].map((n) => main.contracts[n].contract_id);
const WASM = join(process.env.WASM_DIR || join(root, 'target/wasm32v1-none/release'), 'clearexit_repo.wasm');
const NOT_DUE_YET = 8;
const HOUR = 3_600n;

const keys = newKeys('repo', ['borrower', 'lender']);
const G = Object.fromEntries(Object.entries(keys).map(([r, k]) => [r, k.publicKey()]));
Object.assign(keys, { issuer: savedKey(main.accounts, 'issuer'), custodian: savedKey(main.accounts, 'custodian') });

const run = async (list, label, who, contract, method, args, note, cosigner) => {
  const { tx, value } = await submit(label, keys[who], call(contract, method, args), note, keys[cosigner]);
  list.push(tx);
  return scValToNative(value);
};
const fmt = (v) => (Number(v) / 1e7).toLocaleString('en-US', { maximumFractionDigits: 7 });
const terms = (t) => nativeToScVal(t, {
  type: { collateral: ['symbol', 'i128'], cash: ['symbol', 'i128'], repurchase: ['symbol', 'i128'], term: ['symbol', 'u64'] },
});

console.log('== A borrower with a fund, a lender with cash');
const setup = [];
await Promise.all([keys.borrower, keys.lender].map(fund));
const faucet = (who, grants, note) =>
  run(setup, `faucet_${who}`, who, ISSUER, 'faucet', [addr(G[who]), vec(grants.map(([a, v]) => vec([addr(a), i128(v)])))], note);
await faucet('borrower', [[TBILL, 1_000n * ONE], [TUSDC, 10n * ONE]], 'the issuer approves the borrower, who gets 1,000 tTBILL');
await faucet('lender', [[TUSDC, 1_100n * ONE]], 'the lender gets 1,100 tUSDC and no approval to hold tTBILL');

const wasm = readFileSync(WASM);
const wasmHash = createHash('sha256').update(wasm).digest('hex');
const upload = await submit('upload_clearexit_repo', keys.borrower, Operation.uploadContractWasm({ wasm }));
const deployed = await submit('deploy_repo', keys.borrower, Operation.createCustomContract({
  address: Address.fromString(G.borrower), wasmHash: Buffer.from(wasmHash, 'hex'),
  constructorArgs: [addr(G.borrower), addr(VAULT)], salt: randomBytes(32),
}));
const repo = scValToNative(deployed.value);
await run(setup, 'issuer_approves_repo', 'issuer', ISSUER, 'set_authorized', [addr(TBILL), addr(repo), bool(true)],
  'the issuer approves the repo account of a client it already knows');

// 1,000 tTBILL for 98% of their price, which is the haircut of the repo that Ascend and M1X did in October.
const price = (await read(VAULT, 'preview_redeem', [i128(ONE)])).oracle_price;
const cash = (1_000n * price * 98n) / 100n;
const interest = (hours) => (cash * 398n * BigInt(hours)) / (10_000n * 24n * 360n) + 1n; // 3.98% a year
const deal = (term, hours) => ({ collateral: 1_000n * ONE, cash, repurchase: cash + interest(hours), term });

console.log('== Rolled and repaid');
const story = [];
const good = terms(deal(HOUR, 1));
await run(story, 's10_offer', 'borrower', repo, 'offer', [good], `1,000 tTBILL for ${fmt(cash)} tUSDC, for an hour at 3.98% a year`);
await run(story, 's10_lend', 'lender', repo, 'lend', [addr(G.lender), good], 'the lender signs the terms and the cash goes straight to the borrower');
for (const hours of [2, 3, 4]) {
  await run(story, `s10_roll_${hours - 1}`, 'lender', repo, 'roll', [i128(cash + interest(hours)), u64(HOUR)],
    'one more hour, signed by both; no money and no share moves', 'borrower');
}
await run(story, 's10_repay', 'borrower', repo, 'repay', [], `${fmt(cash + interest(4))} tUSDC to the lender, 1,000 tTBILL back to the borrower`);

console.log('== Nobody repays');
const short = deal(60n, 1);
await run(story, 's10_offer_again', 'borrower', repo, 'offer', [terms(short)], 'the same deal, for a minute');
await run(story, 's10_lend_again', 'lender', repo, 'lend', [addr(G.lender), terms(short)], 'the lender takes it again');
const settle = [i128(short.collateral), i128(short.repurchase)];
const early = await refusal(repo, 'settle', settle, NOT_DUE_YET);
console.log('  waiting for the deal to fall due');
await untilAccepted(repo, 'settle', settle);
await run(story, 's10_settle', 'lender', repo, 'settle', settle,
  'the borrower never came: the shares go to the vault, the lender is paid in tUSDC and the rest is the borrower\'s');
const paid = await run(story, 's10_desk_refills_the_vault', 'custodian', VAULT, 'settle_rwa',
  [addr(main.accounts['clearexit-custodian']), i128(short.collateral), i128(2n * cash)]);
story.at(-1).note = `a desk takes the 1,000 tTBILL off the vault for ${fmt(paid)} tUSDC`;

writeFileSync(join(root, 'deployment/repo.json'), JSON.stringify({
  accounts: G,
  contracts: {
    repo: { contract_id: repo, wasm: 'clearexit_repo', wasm_hash: wasmHash, wasm_upload_tx: upload.tx, deploy_tx: deployed.tx },
  },
  setup_transactions: setup,
  scenarios: {
    scenario_10_repo: {
      description: 'A borrower raises cash against 1,000 tTBILL from a lender the issuer never approved. The first deal is rolled three times and repaid. In the second nobody repays, and the lender is paid in tUSDC by the vault.',
      transactions: story,
      too_early_simulation: { submitted_on_chain: false, error: early, error_meaning: 'RepoError::NotDueYet' },
    },
  },
}, null, 2) + '\n');
console.log('== deployment/repo.json written. Now: python3 tools/check.py');
