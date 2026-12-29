// What the tested funds are worth on Stellar mainnet right now, and which tokens their oracles have
// started to price since. Reads only; a read that fails leaves the figure of the test in place.
import { Account, Address, Contract, Networks, TransactionBuilder, rpc, scValToNative, xdr } from '@stellar/stellar-sdk';

export interface Fund {
  code: string;
  contract: string;
  decimals: number;
  shares: number;
  price: number;
  priced_by: string[];
}
export type Reading = Partial<Pick<Fund, 'shares' | 'price'>>;

const HORIZON = 'https://horizon.stellar.org';
const NOBODY = 'GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAWHF';
/** SEP-40, 8 decimals. The two that price funds; the third oracle of the test reports exchange trades. */
const FEEDS: Record<string, string> = {
  redstone: 'CBMGLKUQZVSAIL5CPDDAWSUY7MAKXISHMOZEVLMBUWBMFGHRJSR4WYRF',
  xoxno: 'CDA3XS2HETVCW5GSRN3FH4X3YJ45IA6DNVSZTEOYDFGOCXQK4ZJG22JM',
};
/** Etherfuse, Franklin Templeton and Ondo: their funds are classic assets, which Horizon counts. */
const CLASSIC_ISSUERS = [
  'GCRYUGD5NVARGXT56XEZI5CIFCQETYHAPQQTHO2O3IQZTHDH4LATMYWC',
  'GBHNGLLIE3KWGKCHIKMHJ5HVZHYIK7WTBE4QF5PLAKL4CJGSEU7HZIW5',
  'GAJMPX5NBOG6TQFPQGRABJEEB2YE7RFRLUKJDZAZGAD5GFX4J7TADAZ6',
];
/** What the same feeds priced on 29 December 2026 that is not a fund. */
const NOT_FUNDS = new Set([
  'CAS3J7GYLGXMF6TDJBBYYSE3HQ6BBSMLNUQ34T6TZMYMW2EVH34XOWMA', // XLM
  'CCW67TSZV3SSS2HXMBQ5JFGCKJNXKZM7UQUWUZPUTHXSTZLEO7SJMI75', // USDC
  'CDTKPWPLOURQA2SGTKTUQOWRCBZEORB4BWBOMJ3D3ZTQQSGE5F6JBQLV', // EURC
  'CCCRWH6Q3FNP3I2I57BDLM5AFAT7O6OF6GKQOC6SSJNDAVRZ57SPHGU2', // PYUSD
  'CAPW7JXJ6H6SGJ5MVM25356FAYOVT3ICZUIZRT4KGZHLUNMTWNMUI3RM', // MXNe
  'CBSJZEIO5C7KC2SF3MKSNXXJSW5G3VTNBX4ATMKUI3B2MR4JKM4R26YF', // USDT0
  'CCNOV6XVI2O5BSTA3232GIRUQULDEBV7IWGKM6QKI6II5OIIQTU24JJN', // USDe
  'CACSKWC753QVGC4J6YPDBIR2BEHFVWIAE7CBSS3HOVYMN623OAIQYE2M', // sUSDe
  'CBW5332J2RUTSOIUESSNBNLESPEIEUG6G4LOQOAM6IP3ANORCMN5CPQB', // savUSD
  'CCL3WITWFFXIHV2I52ECV5DPIEOFSTU3PBPR53ILPLF2IP5KHECXRUTY', // earnUSDC
  'CBIJBDNZNF4X35BJ4FFZWCDBSCKOP5NB4PLG4SNENRMLAPYG4P5FM6VN', // SolvBTC
  'CAUP7NFABXE5TJRL3FKTPMWRLC7IAXYDCTHQRFSCLR5TMGKHOOQO772J', // xSolvBTC
  'CC2RBGYNCFBCVENIDL5BFBWPH4OUZM2UA3OD2K2N54GLMWCC4KWPVAGO', // XAUM, gold
  'CAUIKL3IYGMERDRUN6YSCLWVAKIFG5Q4YJHUKM4S4NJZQIA3BAS6OJPK', // AQUA
]);

/** Tokens the feeds price today that are neither tested funds nor known to be something else. */
export function unseen(priced: [kind: string, id: string][], funds: Pick<Fund, 'contract'>[]): string[] {
  const tested = new Set(funds.map((fund) => fund.contract));
  const tokens = priced.filter(([kind]) => kind === 'Stellar').map(([, id]) => id);
  return [...new Set(tokens)].filter((id) => !tested.has(id) && !NOT_FUNDS.has(id));
}

/** What stands between a fund and a vault with real money in it. */
export function missing(prices: number[], asksApproval: boolean | undefined): string[] {
  const apart = prices.length > 1 && Math.max(...prices) > Math.min(...prices) * 1.02;
  return [
    prices.length === 0 && 'a price on the ledger: a SEP-40 feed, or a NAV the issuer signs (contracts/price_feed)',
    prices.length === 1 && 'a second price, from somebody independent of the first',
    apart && 'prices that agree: these are more than 2% apart, and the guard refuses them',
    asksApproval && "the issuer's approval of one address, the vault's",
    asksApproval === undefined && 'an answer from the issuer: does it have to approve who holds the token?',
    'somebody to put USDC in it',
    'an independent audit of this code',
  ].filter((line) => typeof line === 'string');
}

const mainnet = new rpc.Server('https://mainnet.sorobanrpc.com');

export async function read<T>(contract: string, method: string, ...args: xdr.ScVal[]): Promise<T> {
  const tx = new TransactionBuilder(new Account(NOBODY, '0'), { fee: '100', networkPassphrase: Networks.PUBLIC })
    .addOperation(new Contract(contract).call(method, ...args))
    .setTimeout(30)
    .build();
  const sim = await mainnet.simulateTransaction(tx);
  if (!rpc.Api.isSimulationSuccess(sim) || !sim.result) throw new Error(`${contract}.${method} did not answer`);
  return scValToNative(sim.result.retval) as T;
}

interface AssetPage {
  _embedded: {
    records: {
      contract_id: string;
      balances: Record<string, string>;
      claimable_balances_amount: string;
      liquidity_pools_amount: string;
      contracts_amount: string;
    }[];
  };
}

async function classicShares(issuer: string): Promise<Map<string, number>> {
  const res = await fetch(`${HORIZON}/assets?asset_issuer=${issuer}&limit=200`);
  if (!res.ok) throw new Error(`Horizon answered ${res.status}`);
  const page = (await res.json()) as AssetPage;
  return new Map(
    page._embedded.records.map((asset) => [
      asset.contract_id,
      [...Object.values(asset.balances), asset.claimable_balances_amount, asset.liquidity_pools_amount, asset.contracts_amount]
        .reduce((sum, amount) => sum + Number(amount), 0),
    ]),
  );
}

async function priceNow(fund: Fund): Promise<number | undefined> {
  if (fund.code === 'SWEEP') {
    return Number((await read<{ for_redemption: bigint }>(fund.contract, 'get_current_nav')).for_redemption) / 1e8;
  }
  const feed = fund.priced_by.map((name) => FEEDS[name]).find(Boolean);
  if (!feed) return undefined;
  const asset = xdr.ScVal.scvVec([xdr.ScVal.scvSymbol('Stellar'), new Address(fund.contract).toScVal()]);
  const answer = await read<{ price: bigint } | null>(feed, 'lastprice', asset);
  return answer ? Number(answer.price) / 1e8 : undefined;
}

/** Reads every fund, a few at a time because the public RPC counts requests. Reports each as it comes. */
export async function readFunds(
  funds: Fund[],
  onReading: (code: string, reading: Reading) => void,
  onNew: (symbols: string[]) => void,
): Promise<void> {
  const report = async (code: string, key: keyof Reading, value: Promise<number | undefined>) => {
    const got = await value;
    if (got && Number.isFinite(got)) onReading(code, { [key]: got });
  };
  const jobs = [
    async () => {
      const lists = await Promise.all(Object.values(FEEDS).map((feed) => read<[string, string][]>(feed, 'assets')));
      onNew(await Promise.all(unseen(lists.flat(), funds).map((id) => read<string>(id, 'symbol').catch(() => id.slice(0, 8)))));
    },
    ...CLASSIC_ISSUERS.map((issuer) => async () => {
      const issued = await classicShares(issuer);
      for (const fund of funds) await report(fund.code, 'shares', Promise.resolve(issued.get(fund.contract)));
    }),
    // A classic asset's contract has no total_supply; every other fund's does.
    ...funds
      .filter((fund) => fund.decimals !== 7)
      .map((fund) => () =>
        report(fund.code, 'shares', read<bigint>(fund.contract, 'total_supply').then((units) => Number(units) / 10 ** fund.decimals))),
    ...funds.map((fund) => () => report(fund.code, 'price', priceNow(fund))),
  ];
  const worker = async () => {
    for (let job = jobs.shift(); job; job = jobs.shift()) await job().catch(() => undefined);
  };
  await Promise.all([worker(), worker(), worker()]);
}
