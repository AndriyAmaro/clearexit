// Copies from Stellar mainnet the ledger entries that contracts/clearexit_vault/tests/mainnet.rs
// runs on, and from Testnet the bytes of the contracts we deployed. Reads only: no keys, no account.
//
//   node tools/fork_mainnet.mjs     (Node 22.18+, after npm ci in web/)
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const { Account, Address, Asset, Contract, Keypair, Networks, TransactionBuilder, rpc, xdr } =
  createRequire(import.meta.url)('../web/node_modules/@stellar/stellar-sdk');

const OUT = new URL('../contracts/clearexit_vault/tests/mainnet.txt', import.meta.url);
const deployment = JSON.parse(readFileSync(new URL('../deployment/testnet.json', import.meta.url)));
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

const ustry = xdr.ScVal.scvVec([xdr.ScVal.scvSymbol('Stellar'), new Address(sac('USTRY')).toScVal()]);
const reads = await Promise.all(
  Object.values(FEEDS).flatMap((feed) => [footprint(feed, 'lastprice', ustry), footprint(feed, 'decimals')]),
);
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
  ...Object.entries(FEEDS).map(([name, id]) => `address ${name} ${id}`),
];
for (const e of entries) {
  const entry = new xdr.LedgerEntry({
    lastModifiedLedgerSeq: e.lastModifiedLedgerSeq ?? 0,
    data: e.val,
    ext: new xdr.LedgerEntryExt(0),
  });
  lines.push(`entry ${e.liveUntilLedgerSeq ?? 0} ${entry.toXDR('hex')}`);
}
for (const [name, key] of Object.entries({ price_feed: 'feed_a', oracle_guard: 'oracle_guard', vault: 'clearexit_vault' })) {
  const wasm = await testnet.getContractWasmByContractId(deployment.contracts[key].contract_id);
  lines.push(`wasm ${name} ${wasm.toString('hex')}`);
}
writeFileSync(OUT, lines.join('\n') + '\n');
console.log(`mainnet ledger ${latestLedger}: ${entries.length} entries, 3 contracts from Testnet`);
