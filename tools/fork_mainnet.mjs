// Copies from Stellar mainnet the ledger entries that contracts/clearexit_vault/tests/mainnet.rs
// runs on, and from Testnet the bytes of the contracts we deployed. Reads only: no keys, no account.
//
//   node tools/fork_mainnet.mjs     (Node 22.18+, after npm ci in web/)
import { readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const { Account, Address, Asset, Contract, Keypair, Networks, TransactionBuilder, rpc, scValToNative, xdr } =
  createRequire(import.meta.url)('../web/node_modules/@stellar/stellar-sdk');

const OUT = new URL('../contracts/clearexit_vault/tests/mainnet.txt', import.meta.url);
const deployed = ['testnet', 'blend', 'repo'].map((name) =>
  JSON.parse(readFileSync(new URL(`../deployment/${name}.json`, import.meta.url))).contracts);
const contracts = Object.assign({}, ...deployed);
const mainnet = new rpc.Server('https://mainnet.sorobanrpc.com');
const testnet = new rpc.Server('https://soroban-testnet.stellar.org');

// Issuers checked against the asset lists of Circle, Etherfuse, Franklin Templeton and Ondo (stellar.toml).
const ETHERFUSE = 'GCRYUGD5NVARGXT56XEZI5CIFCQETYHAPQQTHO2O3IQZTHDH4LATMYWC';
const ASSETS = {
  USDC: 'GA5ZSEJYB37JRC5AVCIA5MOP4RHTM335X2KGX3IHOJAPP5RE34K4KZVN',
  USTRY: ETHERFUSE,
  CETES: ETHERFUSE,
  TESOURO: ETHERFUSE,
  EUROB: ETHERFUSE,
  GILTS: ETHERFUSE,
  KTB: ETHERFUSE,
  BENJI: 'GBHNGLLIE3KWGKCHIKMHJ5HVZHYIK7WTBE4QF5PLAKL4CJGSEU7HZIW5',
  USDY: 'GAJMPX5NBOG6TQFPQGRABJEEB2YE7RFRLUKJDZAZGAD5GFX4J7TADAZ6',
};
// Funds that are contracts of their own. Spiko's are in stellar.expert's directory and DefiLlama's
// adapter, Centrifuge's in centrifuge.io/.well-known/stellar.toml.
const FUNDS = {
  SAFO: 'CDGSC6BA4TCAOVSFQCUEHDMOIIHYYVNYBT6YEARS4MX3ITAHUINVGQHX',
  eurSAFO: 'CBOOCGZSVRSZFRE4U2NWR2B4RXYVJWRCBTGOUD2JPI2TDJPWMTJX7FZP',
  USTBL: 'CARUUX2FZNPH6DGJOEUFSIUQWYHNL5AVDV7PMVSHWL7OBYIBFC76F4TO',
  EUTBL: 'CBGV2QFQBBGEQRUKUMCPO3SZOHDDYO6SCP5CH6TW7EALKVHCXTMWDDOF',
  UKTBL: 'CDT3KU6TQZNOHKNOHNAFFDQZDURVC3MSTL4ML7TUTZGNOPBZCLABP4FR',
  gbpSAFO: 'CAGYRRKPFSWKM6SJOE4QAAVYMOSHMDS5WOQ4T5A2E6XNCU7LZZKUNQKP',
  SPKCC: 'CDS2GCAQTNQINSCJUJIVBJXILKBWP5PU7LOBGHMP3X47QCQBFKPMTCNT',
  eurSPKCC: 'CDWOB6T7SVSMMQN5V3P2OPTBAXOP7DAZHGVW3PYTZIKHVFKN6TBSXR6A',
  JQQQ: 'CAQYPRTX2E6H6BM57QRBYZWP667FPDYDUHMOQXGXM2HA64KO6AISRFEK',
  deJTRSY: 'CBI7UCH5KGSVQRO5H4SUCZUTZABCITZLRHQQZTWL2TK4RZ72TAR6IHRV',
  deJAAA: 'CC64WBDGS6QQP22QTTIACYIXT3WF7BBQEYOQPLTP7GTKYY7PZ74QYGSL',
  SWEEP: 'CB6PIAMD6VPZEI7CMS4PMN6RL5LBTRNAO2ICB7SFXATKKIETOWFZILW3',
};
const SPIKO = ['SAFO', 'eurSAFO', 'gbpSAFO', 'USTBL', 'EUTBL', 'UKTBL', 'SPKCC', 'eurSPKCC'];
const SPIKO_ROLES = 'CBGHLRSX5D5YMBPNK4ZGMUTJUHFIT7YGXGJURM5LFNZ7B6WNSXLGS26M'; // who may hold, mint and burn them
const SWEEP_ADMIN = 'GABWGA26VHNFIBFBK7U56CIG7M7STBZ7C4K4DQN2FIWWRNVOIRJRRLT4';
const FEEDS = {
  redstone: 'CBMGLKUQZVSAIL5CPDDAWSUY7MAKXISHMOZEVLMBUWBMFGHRJSR4WYRF', // SEP-40 adapter, from RedStone's own relayer manifest
  reflector: 'CALI2BYU2JE6WVRUFYTS6MSBNEHGJ35P4AVCZYF3B6QOE3QKOB2PLE6M', // Stellar DEX prices in USDC
  xoxno: 'CDA3XS2HETVCW5GSRN3FH4X3YJ45IA6DNVSZTEOYDFGOCXQK4ZJG22JM', // the NAVs XOXNO signs for its lending market
};
// Etherfuse's lending pool on Blend, which takes USTRY as collateral, and the oracle it reads.
const LENDING = {
  blend_pool: 'CDMAVJPFXPADND3YRL4BSM3AKZWCTFMX27GLLXCML3PD62HEQS5FPVAI',
  blend_oracle: 'CAVRP26CWW6IUEXBRA3Q2T2SHBUVBC2DF43M4E23LEZGW5ZEIB62HALS',
};

const sac = (code) => FUNDS[code] ?? new Asset(code, ASSETS[code]).contractId(Networks.PUBLIC);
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

/** A read, run by the network on the ledger of the moment. */
async function simulate(contract, method, ...args) {
  const tx = new TransactionBuilder(new Account(ASSETS.USDC, '0'), {
    fee: '100',
    networkPassphrase: Networks.PUBLIC,
  })
    .addOperation(new Contract(contract).call(method, ...args))
    .setTimeout(30)
    .build();
  let sim;
  for (let pause = 1000; ; pause *= 2) {
    try {
      sim = await mainnet.simulateTransaction(tx);
      break;
    } catch (err) {
      if (pause > 32_000) throw err; // a public RPC counts requests, and this asks for many
      await new Promise((r) => setTimeout(r, pause * (1 + Math.random())));
    }
  }
  if (rpc.Api.isSimulationError(sim)) throw new Error(`${contract}.${method}: ${sim.error}`);
  return sim;
}
const read = async (...call) => scValToNative((await simulate(...call)).result.retval);

/** Every ledger entry a read touches, as the network itself reports it. */
async function footprint(...call) {
  const { readOnly, readWrite } = (await simulate(...call)).transactionData.build().resources().footprint()._attributes;
  return [...readOnly, ...readWrite];
}

const token = (code) => new Address(sac(code)).toScVal();
const priceOf = (feed, code) => footprint(feed, 'lastprice', xdr.ScVal.scvVec([xdr.ScVal.scvSymbol('Stellar'), token(code)]));
const { blend_pool, blend_oracle } = LENDING;
const PRICED = {
  redstone: ['USTRY', 'CETES', 'TESOURO', 'EUROB', 'GILTS', 'KTB', 'USDY', 'deJTRSY', 'deJAAA'],
  reflector: ['USTRY', 'CETES', 'TESOURO'],
  xoxno: SPIKO,
};
const sweep = await read(FUNDS.SWEEP, 'get_user', new Address(SWEEP_ADMIN).toScVal());
const reads = await Promise.all([
  ...Object.values(FEEDS).map((feed) => footprint(feed, 'decimals')),
  ...Object.entries(PRICED).flatMap(([feed, codes]) => codes.map((code) => priceOf(FEEDS[feed], code))),
  ...Object.values(FUNDS).flatMap((fund) => [footprint(fund, 'decimals'), footprint(fund, 'total_supply')]),
  footprint(SPIKO_ROLES, 'get_admin'),
  footprint(FUNDS.SWEEP, 'get_current_nav'),
  footprint(FUNDS.SWEEP, 'get_user', new Address(SWEEP_ADMIN).toScVal()),
  footprint(FUNDS.SWEEP, 'get_role', xdr.ScVal.scvBytes(sweep.role_id)),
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

/** Shares in circulation, in the token's own units. */
async function supply(code) {
  if (FUNDS[code]) return read(FUNDS[code], 'total_supply');
  const res = await fetch(`https://horizon.stellar.org/assets?asset_code=${code}&asset_issuer=${ASSETS[code]}`);
  const { balances, claimable_balances_amount, liquidity_pools_amount, contracts_amount } = (await res.json())._embedded.records[0];
  return [...Object.values(balances), claimable_balances_amount, liquidity_pools_amount, contracts_amount]
    .reduce((sum, amount) => sum + BigInt(amount.replace('.', '')), 0n);
}

async function closeTime(sequence) {
  for (let i = 0; i < 10; i++) {
    const res = await fetch(`https://horizon.stellar.org/ledgers/${sequence}`);
    if (res.ok) return Math.floor(Date.parse((await res.json()).closed_at) / 1000);
    await new Promise((r) => setTimeout(r, 2000));
  }
  throw new Error(`Horizon does not have ledger ${sequence}`);
}

const codes = [...Object.keys(ASSETS), ...Object.keys(FUNDS)].filter((code) => code !== 'USDC');
const supplies = await Promise.all(codes.map(async (code) => `supply ${code} ${await supply(code)}`));
const lines = [
  '# Stellar mainnet, copied by tools/fork_mainnet.mjs. entry: live-until ledger, LedgerEntry XDR.',
  `ledger ${latestLedger} ${await closeTime(latestLedger)}`,
  ...Object.keys(ASSETS).map((code) => `address ${code} ${sac(code)}`),
  ...supplies,
  `address spiko_roles ${SPIKO_ROLES}`,
  `address sweep_admin ${SWEEP_ADMIN}`,
  ...Object.entries({ ...FUNDS, ...FEEDS, ...LENDING }).map(([name, id]) => `address ${name} ${id}`),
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
const OURS = { price_feed: 'feed_a', oracle_guard: 'oracle_guard', vault: 'clearexit_vault', liquidator: 'liquidator', repo: 'repo' };
for (const [name, key] of Object.entries(OURS)) {
  const wasm = await testnet.getContractWasmByContractId(contracts[key].contract_id);
  lines.push(`wasm ${name} ${wasm.toString('hex')}`);
}
writeFileSync(OUT, lines.join('\n') + '\n');
console.log(`mainnet ledger ${latestLedger}: ${entries.length} entries, ${Object.keys(OURS).length} contracts from Testnet`);
