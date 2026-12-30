// Proves the public deployment still works, and keeps it alive. No keys, no secrets.
//
//   node tools/heartbeat.mjs     (Node 22.18+, after npm ci in web/)
//
// Runs the page's own code (web/src/lib/journeys.ts) with a throwaway account: a holder redeems,
// an LP the issuer never approved leaves with its whole share, a lender whose borrower disappears is
// paid in dollars, and an issuer fails to trap an LP in a vault of its own. Then it pays for 180 days of storage for every contract in deployment/ and
// for what a redemption or a loan reads: on Stellar anyone may extend anyone's TTL.
import { BLEND, DEPLOYMENT, NETWORK_PASSPHRASE, REPO, fetchAllLiveTelemetry, server } from '../web/src/lib/stellar.ts';
import { insiderJourney, issuerJourney, lenderJourney, redeemJourney, throwawayAccount, unapprovedLpJourney } from '../web/src/lib/journeys.ts';
import { createRequire } from 'node:module';

const { Account, Contract, Operation, SorobanDataBuilder, TransactionBuilder, nativeToScVal, rpc, xdr } =
  createRequire(import.meta.url)('../web/node_modules/@stellar/stellar-sdk');

const EXTEND_TO = 180 * 17_280 - 1; // the most the network sells, so a robot that stops breaks nothing for months
const on = {
  start: () => {},
  done: (s) => console.log(`  ${s.title}${s.detail ? ` (${s.detail})` : ''}${s.hash ? `\n    ${s.hash}` : ''}`),
};

function ensure(ok, message) {
  if (!ok) throw new Error(message);
}

/** Every ledger entry a call reads, as the network itself reports it. */
async function footprint(contract, method, ...args) {
  const tx = new TransactionBuilder(new Account(DEPLOYMENT.accounts['clearexit-demo'], '0'), {
    fee: '100',
    networkPassphrase: NETWORK_PASSPHRASE,
  })
    .addOperation(new Contract(contract).call(method, ...args))
    .setTimeout(30)
    .build();
  const sim = await server.simulateTransaction(tx);
  if (rpc.Api.isSimulationError(sim)) {
    console.log(`  skipped ${method}: ${sim.error.split('\n')[0]}`); // e.g. Reflector is down
    return [];
  }
  const { readOnly, readWrite } = sim.transactionData.build().resources().footprint()._attributes;
  return [...readOnly, ...readWrite].map((k) => k.toXDR('base64'));
}

async function extendStorage() {
  const one = nativeToScVal(10_000_000n, { type: 'i128' });
  const { clearexit_vault, live_vault, oracle_guard, live_guard, tUSDC, tTBILL } = DEPLOYMENT.contracts;
  const found = await Promise.all([
    footprint(clearexit_vault.contract_id, 'get_state'),
    footprint(clearexit_vault.contract_id, 'preview_redeem', one),
    footprint(oracle_guard.contract_id, 'get_config'),
    footprint(live_vault.contract_id, 'get_state'),
    footprint(live_guard.contract_id, 'get_config'),
    footprint(BLEND.contracts.pool.contract_id, 'get_reserve_list'),
    ...[tUSDC, tTBILL].flatMap((token) => {
      const asset = nativeToScVal(token.contract_id, { type: 'address' });
      const priced = xdr.ScVal.scvVec([xdr.ScVal.scvSymbol('Stellar'), asset]);
      return [
        footprint(BLEND.contracts.pool.contract_id, 'get_reserve', asset),
        footprint(BLEND.contracts.pool_feed.contract_id, 'lastprice', priced),
      ];
    }),
  ]);
  // Every contract and its code. The token of a classic asset has no code of its own.
  const contracts = [DEPLOYMENT, BLEND, REPO].flatMap((d) => Object.values(d.contracts)).flatMap((c) => [
    new Contract(c.contract_id).getFootprint(),
    ...('wasm_hash' in c ? [xdr.LedgerKey.contractCode(new xdr.LedgerKeyContractCode({ hash: Buffer.from(c.wasm_hash, 'hex') }))] : []),
  ]).map((k) => k.toXDR('base64'));
  // Balances of classic assets and the protocol's own contract code are not ours to rent.
  const keys = [...new Set([...found.flat(), ...contracts])]
    .map((k) => xdr.LedgerKey.fromXDR(k, 'base64'))
    .filter((k) => ['contractData', 'contractCode'].includes(k.switch().name));

  const account = await throwawayAccount();
  const draft = new TransactionBuilder(await server.getAccount(account.publicKey()), {
    fee: '1000000',
    networkPassphrase: NETWORK_PASSPHRASE,
  })
    .addOperation(Operation.extendFootprintTtl({ extendTo: EXTEND_TO }))
    .setSorobanData(new SorobanDataBuilder().setReadOnly(keys).build())
    .setTimeout(60)
    .build();
  const tx = await server.prepareTransaction(draft);
  tx.sign(account);
  const { hash } = await server.sendTransaction(tx);
  const result = await server.pollTransaction(hash, { attempts: 40 });
  ensure(result.status === 'SUCCESS', `storage extension ${result.status}: ${hash}`);
  console.log(`  ${keys.length} ledger entries paid for ${Math.round(EXTEND_TO / 17_280)} more days\n    ${hash}`);
}

console.log('Holder redeems 100 tTBILL');
const paid = await redeemJourney(100, 42001, on);
ensure(paid > 1_030_000_000n, `holder was paid ${paid}`);

console.log('An LP the issuer never approved deposits 100 tUSDC and leaves');
const out = await unapprovedLpJourney(100, on);
ensure(out > 997_000_000n && out <= 1_000_000_000n, `LP got ${out} back for 100 tUSDC`);

console.log('A lender on a repo that nobody repays is paid in dollars');
const lent = await lenderJourney(on);
ensure(lent === 5_000_200_000n, `the lender got ${lent} back for 500 tUSDC`);

console.log('An issuer claws back, freezes, and fails to trap the LP');
const escaped = await issuerJourney(on);
ensure(escaped > 470_000_000n * 10n, `the LP only got ${escaped}`);

console.log('An insider lies on every feed at once and gets nothing');
const kept = await insiderJourney(on);
ensure(kept === 1000n * 10_000_000n, `the LP only got ${kept}`);

console.log('Storage');
await extendStorage();

const { vaultState, invariants } = await fetchAllLiveTelemetry();
ensure(invariants.all_hold, 'an invariant does not hold');
console.log(`Vault: ${vaultState.actual_usdc} tUSDC units, ${vaultState.actual_rwa} tTBILL units, invariants hold\nHEARTBEAT: PASS`);
