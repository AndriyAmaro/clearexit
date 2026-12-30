// What a sale of each tokenized Treasury would bring on Stellar mainnet right now: every USDC order on
// the network's own exchange, and the USDC pools of Aquarius, the largest exchange inside contracts.
// Public data only. Routes through a third token are not counted.
import { Address, xdr } from '@stellar/stellar-sdk';
import { read } from './funds.ts';
import { patientJson } from './patient.ts';

const HORIZON = 'https://horizon.stellar.org';
const USDC = 'GA5ZSEJYB37JRC5AVCIA5MOP4RHTM335X2KGX3IHOJAPP5RE34K4KZVN';
const USDC_CONTRACT = 'CCW67TSZV3SSS2HXMBQ5JFGCKJNXKZM7UQUWUZPUTHXSTZLEO7SJMI75';
const AQUARIUS = 'CBQDHNBFBZYE4MKPWBSJOPIYLW4SFSXAXUTSXJN76GNKYVYPCKWC6QUK'; // its router

/** Issuers as published in the stellar.toml of each company. */
const FUNDS = [
  { code: 'BENJI', company: 'Franklin Templeton', issuer: 'GBHNGLLIE3KWGKCHIKMHJ5HVZHYIK7WTBE4QF5PLAKL4CJGSEU7HZIW5' },
  { code: 'USDY', company: 'Ondo', issuer: 'GAJMPX5NBOG6TQFPQGRABJEEB2YE7RFRLUKJDZAZGAD5GFX4J7TADAZ6' },
  { code: 'USTRY', company: 'Etherfuse', issuer: 'GCRYUGD5NVARGXT56XEZI5CIFCQETYHAPQQTHO2O3IQZTHDH4LATMYWC' },
];

export interface Bid {
  price: number;
  /** Dollars this order still wants to spend. */
  usdc: number;
}

export interface ExitDepth {
  code: string;
  company: string;
  issued: number;
  /** Dollars. The best bid prices the issue; without a bid, $1 a token. */
  value: number;
  /** Dollars of it that can be sold now for 95 cents on the dollar or better. */
  sellable: number;
  /** Orders and pools together, best price first. */
  book: Bid[];
}

/**
 * A pool that keeps the product of its reserves, as small orders: each buys until the price is 0.1%
 * lower. The last one is 95% below the first, where nobody would still be selling.
 */
export function poolBids(tokens: number, usdc: number, fee: number): Bid[] {
  const step = 1.0005;
  return Array.from({ length: 3000 }, (_, i) => {
    const before = step ** i;
    const paid = usdc / before - usdc / (before * step);
    const sold = (tokens * before * (step - 1)) / (1 - fee);
    return { price: paid / sold, usdc: paid };
  });
}

/** Dollars the orders pay today for `worth` dollars of tokens, valued at its best bid. */
export function sell(book: Bid[], worth: number): number {
  if (!book[0]) return 0;
  let tokens = worth / book[0].price;
  let paid = 0;
  for (const bid of book) {
    const sold = Math.min(tokens, bid.usdc / bid.price);
    paid += sold * bid.price;
    tokens -= sold;
  }
  return paid;
}

/** The largest sale, in dollars at the best bid, that loses no more than `loss` on average. */
export function room(book: Bid[], loss: number): number {
  let low = 0;
  let high = book.reduce((sum, bid) => sum + bid.usdc, 0) / (1 - loss);
  for (let i = 0; i < 60; i++) {
    const worth = (low + high) / 2;
    if (sell(book, worth) >= worth * (1 - loss)) low = worth;
    else high = worth;
  }
  return low;
}

/** Aquarius's pools of this token against USDC. Those of another kind held $3,086 on 30 December 2026. */
export async function pools(contract: string, decimals: number): Promise<Bid[]> {
  const pair = [USDC_CONTRACT, contract]
    .map((id) => ({ id, address: new Address(id) }))
    .sort((a, b) => a.address.toBuffer().compare(b.address.toBuffer())); // the router wants them in order
  const found = await read<Record<string, string>>(AQUARIUS, 'get_pools', xdr.ScVal.scvVec(pair.map((t) => t.address.toScVal())));
  const books = await Promise.all(
    Object.values(found).map(async (id) => {
      if ((await read<string>(id, 'pool_type')) !== 'constant_product') return [];
      const [reserves, fee] = await Promise.all([read<bigint[]>(id, 'get_reserves'), read<number>(id, 'get_fee_fraction')]);
      const held = (token: string, places: number) => Number(reserves[pair.findIndex((t) => t.id === token)]) / 10 ** places;
      return poolBids(held(contract, decimals), held(USDC_CONTRACT, 7), fee / 10_000);
    }),
  );
  return books.flat();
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
interface OrderBook {
  bids: { price: string; amount: string }[];
}

const get = <T>(path: string) => patientJson<T>(HORIZON + path);

/** Everything that buys a token for USDC right now, best price first. Only a classic asset has orders. */
export async function buyers(contract: string, decimals: number, classic?: { code: string; issuer: string }): Promise<Bid[]> {
  const orders = async () => {
    if (!classic) return [];
    const { code, issuer } = classic;
    const { bids } = await get<OrderBook>(
      `/order_book?selling_asset_type=${code.length > 4 ? 'credit_alphanum12' : 'credit_alphanum4'}&selling_asset_code=${code}` +
        `&selling_asset_issuer=${issuer}&buying_asset_type=credit_alphanum4&buying_asset_code=USDC&buying_asset_issuer=${USDC}&limit=200`,
    );
    return bids.map((bid) => ({ price: Number(bid.price), usdc: Number(bid.amount) }));
  };
  return (await Promise.all([orders(), pools(contract, decimals)])).flat().sort((a, b) => b.price - a.price);
}

/** One measurement of the exit, as tools/exit_log.mjs writes it: a line of JSON. Dollars. */
export interface Measured {
  at: string;
  value: number;
  sellable: number;
}

const LOG = 'https://api.github.com/repos/AndriyAmaro/clearexit/contents/exit.jsonl?ref=exit-data';

/** The lines that can be read, oldest first. */
export function parseLog(text: string): Measured[] {
  return text
    .split('\n')
    .flatMap((line) => {
      try {
        const row = JSON.parse(line) as Measured;
        return Number.isFinite(Date.parse(row.at)) && Number.isFinite(row.sellable) ? [row] : [];
      } catch {
        return [];
      }
    })
    .sort((a, b) => Date.parse(a.at) - Date.parse(b.at));
}

/** Every measurement the robot has taken since 30 December 2026. */
export async function exitLog(): Promise<Measured[]> {
  const res = await fetch(LOG, { headers: { Accept: 'application/vnd.github.raw+json' } });
  if (!res.ok) throw new Error(`GitHub answered ${res.status}`);
  return parseLog(await res.text());
}

export const exitDepth = (): Promise<ExitDepth[]> =>
  Promise.all(
    FUNDS.map(async ({ code, company, issuer }) => {
      const asset = (await get<AssetPage>(`/assets?asset_code=${code}&asset_issuer=${issuer}`))._embedded.records[0];
      if (!asset) throw new Error(`Horizon does not list ${code}`);
      const issued = [
        ...Object.values(asset.balances),
        asset.claimable_balances_amount,
        asset.liquidity_pools_amount,
        asset.contracts_amount,
      ].reduce((sum, amount) => sum + Number(amount), 0);
      const bids = await buyers(asset.contract_id, 7, { code, issuer });
      return {
        code,
        company,
        issued,
        value: issued * (bids[0]?.price ?? 1),
        sellable: room(bids, 0.05),
        book: bids,
      };
    }),
  );
