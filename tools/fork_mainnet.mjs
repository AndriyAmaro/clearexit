// Copies from Stellar mainnet the ledger entries that contracts/clearexit_vault/tests/mainnet.rs
// runs on, and from Testnet the bytes of the contracts we deployed. Reads only: no keys, no account.
//
//   node tools/fork_mainnet.mjs     (Node 22.18+, after npm ci in web/)
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const { Account, Address, Asset, Contract, Keypair, Networks, TransactionBuilder, rpc, xdr } =
  createRequire(import.meta.url)('../web/node_modules/@stellar/stellar-sdk');

const OUT = new URL('../contracts/clearexit_vault/tests/mainnet.txt', import.meta.url);
const deployed = ['testnet', 'blend'].map((name) =>
  JSON.parse(readFileSync(new URL(`../deployment/${name}.json`, import.meta.url))).contracts);
const contracts = Object.assign({}, ...deployed);
const mainnet = new rpc.Server('https://mainnet.sorobanrpc.com');
const testnet = new rpc.Server('https://soroban-testnet.stellar.org');

// Issuers checked against the asset lists of Circle, Etherfuse and Franklin Templeton (stellar.toml).
const ASSETS = {
  USDC: 'GA5ZSEJYB37JRC5AVCIA5MOP4RHTM335X2KGX3IHOJAPP5RE34K4KZVN',
  USTRY: 'GCRYUGD5NVARGXT56XEZI5CIFCQETYHAPQQTHO2O3IQZTHDH4LATMYWC',
  BENJI: 'GBHNGLLIE3KWGKCHIKMHJ5HVZHYIK7WTBE4QF5PLAKL4CJGSEU7HZIW5',
};
const FEEDS = {
  redstone: 'CBMGLKUQZVSAIL5CPDDAWSUY7MAKXISHMOZEVLMBUWBMFGHRJSR4WYRF', // SEP-40 adapter, from RedStone's own relayer manifest
  reflector: 'CALI2BYU2JE6WVRUFYTS6MSBNEHGJ35P4AVCZYF3B6QOE3QKOB2PLE6M', // Stellar DEX prices in USDC
};
// Etherfuse's lending pool on Blend, which takes USTRY as collateral, and the oracle it reads.
const LENDING = {
  blend_pool: 'CDMAVJPFXPADND3YRL4BSM3AKZWCTFMX27GLLXCML3PD62HEQS5FPVAI',
  blend_oracle: 'CAVRP26CWW6IUEXBRA3Q2T2SHBUVBC2DF43M4E23LEZGW5ZEIB62HALS',
};

const sac = (code) => new Asset(code, ASSETS[code]).contractId(Networks.PUBLIC);
const instanceKey = (id) =>
  xdr.LedgerKey.contractData(
    new xdr.LedgerKeyContractData({
      contract: new Address(id).toScAddress(),
      key: xdr.ScVal.scvLedgerKeyContractInstance(),
      durability: xdr.ContractDataDurability.persistent(),
    }),
  );
const accountKey = (g) =>
  xdr.LedgerKey.account(new xdr.LedgerKeyAccount({ accountId: Keypair.fromPublicKey(g).xdrAccountId() }));

/** Every ledger entry a read touches, as the network itself reports it. */
async function footprint(contract, method, ...args) {
  const tx = new TransactionBuilder(new Account(ASSETS.USDC, '0'), {
    fee: '100',
    networkPassphrase: Networks.PUBLIC,
  })
    .addOperation(new Contract(contract).call(method, ...args))
    .setTimeout(30)
    .build();
  const sim = await mainnet.simulateTransaction(tx);
  if (rpc.Api.isSimulationError(sim)) throw new Error(`${contract}.${method}: ${sim.error}`);
  const { readOnly, readWrite } = sim.transactionData.build().resources().footprint()._attributes;
  return [...readOnly, ...readWrite];
}

const token = (code) => new Address(sac(code)).toScVal();
const priceOf = (feed, code) => footprint(feed, 'lastprice', xdr.ScVal.scvVec([xdr.ScVal.scvSymbol('Stellar'), token(code)]));
const { blend_pool, blend_oracle } = LENDING;
const reads = await Promise.all([
  ...Object.values(FEEDS).flatMap((feed) => [priceOf(feed, 'USTRY'), footprint(feed, 'decimals')]),
  ...['USDC', 'USTRY'].flatMap((code) => [
    priceOf(blend_oracle, code),
    footprint(blend_pool, 'get_reserve', token(code)),
    footprint(sac(code), 'balance', new Address(blend_pool).toScVal()),
  ]),
  footprint(blend_pool, 'get_reserve_list'),
]);
const wanted = [
  ...Object.keys(ASSETS).flatMap((code) => [instanceKey(sac(code)), accountKey(ASSETS[code])]),
  ...reads.flat(),
];
const keys = [...new Set(wanted.map((k) => k.toXDR('base64')))].map((k) => xdr.LedgerKey.fromXDR(k, 'base64'));

// One request, so every entry is from the same ledger.
const { entries, latestLedger } = await mainnet.getLedgerEntries(...keys);
if (entries.length !== keys.length) throw new Error(`asked for ${keys.length} entries, got ${entries.length}`);

async function closeTime(sequence) {
  for (let i = 0; i < 10; i++) {
    const res = await fetch(`https://horizon.stellar.org/ledgers/${sequence}`);
    if (res.ok) return Math.floor(Date.parse((await res.json()).closed_at) / 1000);
    await new Promise((r) => setTimeout(r, 2000));
  }
  throw new Error(`Horizon does not have ledger ${sequence}`);
}

const lines = [
  '# Stellar mainnet, copied by tools/fork_mainnet.mjs. entry: live-until ledger, LedgerEntry XDR.',
  `ledger ${latestLedger} ${await closeTime(latestLedger)}`,
  ...Object.keys(ASSETS).map((code) => `address ${code} ${sac(code)}`),
  ...Object.entries({ ...FEEDS, ...LENDING }).map(([name, id]) => `address ${name} ${id}`),
];
for (const e of entries) {
  // That pool is frozen and nobody asks its oracle for prices, so mainnet archived it. The network restores an
  // archived entry for whoever uses it next, with 120 days of storage, and so does the copy.
  const stored = e.val.switch().name.startsWith('contract');
  const liveUntil = e.liveUntilLedgerSeq || (stored ? latestLedger + 2_073_599 : 0);
  const entry = new xdr.LedgerEntry({
    lastModifiedLedgerSeq: e.lastModifiedLedgerSeq ?? 0,
    data: e.val,
    ext: new xdr.LedgerEntryExt(0),
  });
  lines.push(`entry ${liveUntil} ${entry.toXDR('hex')}`);
}
const OURS = { price_feed: 'feed_a', oracle_guard: 'oracle_guard', vault: 'clearexit_vault', liquidator: 'liquidator' };
for (const [name, key] of Object.entries(OURS)) {
  const wasm = await testnet.getContractWasmByContractId(contracts[key].contract_id);
  lines.push(`wasm ${name} ${wasm.toString('hex')}`);
}
writeFileSync(OUT, lines.join('\n') + '\n');
console.log(`mainnet ledger ${latestLedger}: ${entries.length} entries, ${Object.keys(OURS).length} contracts from Testnet`);
