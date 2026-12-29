// How many dollars stand ready to buy each tokenized Treasury on Stellar mainnet right now.
// Public Horizon data only. Counts the network's own exchange, not pools inside contracts.
const HORIZON = 'https://horizon.stellar.org';
const USDC = 'GA5ZSEJYB37JRC5AVCIA5MOP4RHTM335X2KGX3IHOJAPP5RE34K4KZVN';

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
  bids: number;
  /** Best price first. */
  book: Bid[];
}

/** Dollars the order book pays today for `worth` dollars of tokens, valued at its best bid. */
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

interface AssetPage {
  _embedded: {
    records: {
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

async function get<T>(path: string): Promise<T> {
  const res = await fetch(HORIZON + path);
  if (!res.ok) throw new Error(`Horizon answered ${res.status}`);
  return (await res.json()) as T;
}

export const exitDepth = (): Promise<ExitDepth[]> =>
  Promise.all(
    FUNDS.map(async ({ code, company, issuer }) => {
      const type = code.length > 4 ? 'credit_alphanum12' : 'credit_alphanum4';
      const [assets, book] = await Promise.all([
        get<AssetPage>(`/assets?asset_code=${code}&asset_issuer=${issuer}`),
        get<OrderBook>(
          `/order_book?selling_asset_type=${type}&selling_asset_code=${code}&selling_asset_issuer=${issuer}` +
            `&buying_asset_type=credit_alphanum4&buying_asset_code=USDC&buying_asset_issuer=${USDC}&limit=200`,
        ),
      ]);
      const asset = assets._embedded.records[0];
      if (!asset) throw new Error(`Horizon does not list ${code}`);
      const issued = [
        ...Object.values(asset.balances),
        asset.claimable_balances_amount,
        asset.liquidity_pools_amount,
        asset.contracts_amount,
      ].reduce((sum, amount) => sum + Number(amount), 0);
      const bids = book.bids.map((bid) => ({ price: Number(bid.price), usdc: Number(bid.amount) }));
      return {
        code,
        company,
        issued,
        value: issued * (bids[0]?.price ?? 1),
        bids: bids.reduce((sum, bid) => sum + bid.usdc, 0),
        book: bids,
      };
    }),
  );
