import { useEffect, useState } from 'react';
import { DoorOpen } from 'lucide-react';
import { exitDepth, sell, type ExitDepth as Depth } from '../lib/depth';
import { ExitHistory } from './ExitHistory';

const short = new Intl.NumberFormat('en-US', { notation: 'compact', maximumFractionDigits: 1 });
const dollars = (n: number) => `$${n >= 1_000_000 ? short.format(n) : Math.round(n).toLocaleString('en-US')}`;
const total = (funds: Depth[], key: 'value' | 'sellable') => funds.reduce((sum, fund) => sum + fund[key], 0);
const SIZES = [1_000, 10_000, 100_000, 1_000_000];

/** Two squares drawn to scale: everything issued, and what of it could be sold now. */
function ToScale({ value, sellable }: { value: number; sellable: number }) {
  const side = Math.sqrt(sellable / value) * 100;
  return (
    <svg className="depth-scale" viewBox="0 0 100 100" role="img" aria-label={`Drawn to scale: a square for ${dollars(value)} of tokens, and in its corner a square for the ${dollars(sellable)} that could be sold now, ${side.toFixed(1)}% as wide.`}>
      <rect width="100" height="100" rx="1" />
      <rect className="buyers" x={96 - side} y={96 - side} width={side} height={side} />
    </svg>
  );
}

function Offer({ fund, worth }: { fund: Depth; worth: number }) {
  const paid = sell(fund.book, worth);
  const short = (1 - paid / worth) * 100;
  if (!paid) return <span className="depth-bad">nothing: no buyer</span>;
  return short < 0.5 ? <>{dollars(paid)}</> : <span className="depth-bad">{dollars(paid)}, {short < 10 ? short.toFixed(1) : Math.floor(short)}% less</span>;
}

/** The gap this project fills, read from Stellar mainnet when the page opens. */
export function ExitDepth() {
  const [funds, setFunds] = useState<Depth[] | null>(null);
  const [failed, setFailed] = useState(false);
  const [worth, setWorth] = useState(100_000);
  useEffect(() => {
    exitDepth().then(setFunds, () => setFailed(true));
  }, []);

  return (
    <section className="section">
      <div className="card depth">
        <h2 style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: '0.9rem' }}>
          <DoorOpen size={16} color="#38bdf8" aria-hidden />
          Why it exists: the exit on Stellar mainnet, right now
        </h2>
        <div className="depth-top">
          {funds && <ToScale value={total(funds, 'value')} sellable={total(funds, 'sellable')} />}
          <div>
            <p className="depth-line" role="status">
              {failed && 'Stellar mainnet did not answer. Reload the page to ask again.'}
              {!failed && !funds && 'Reading Stellar mainnet…'}
              {funds && (
                <>
                  Of <strong className="mono">{dollars(total(funds, 'value'))}</strong> of tokenized Treasuries,{' '}
                  <strong className="mono">{dollars(total(funds, 'sellable'))}</strong> could be sold now at 95 cents on the dollar or better.
                </>
              )}
            </p>
            {funds && (
              <>
                <p className="section-subtitle">The square is every token issued. The green dot in its corner is what could be sold now, to scale. It is also the most a lender could count on tonight, if a loan against these funds went bad.</p>
                <div className="depth-sizes" role="group" aria-label="How much to sell">
                  <span>Sell now, on Stellar&rsquo;s exchanges:</span>
                  {SIZES.map((size) => (
                    <button key={size} type="button" className="btn btn-sm mono" aria-pressed={size === worth} onClick={() => setWorth(size)}>
                      ${short.format(size)}
                    </button>
                  ))}
                </div>
              </>
            )}
          </div>
        </div>
        {funds && (
          <table className="month-runs">
            <thead><tr><th>Token</th><th>Issued</th><th>Can be sold at 95&cent; or better</th><th>{dollars(worth)} of it sells for</th></tr></thead>
            <tbody aria-live="polite">
              {funds.map((f) => (
                <tr key={f.code}>
                  <td>{f.code}, {f.company}</td>
                  <td>{dollars(f.value)}</td>
                  <td>{f.sellable ? dollars(f.sellable) : 'none'}</td>
                  <td><Offer fund={f} worth={worth} /></td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        <ExitHistory />
        <p className="section-subtitle">
          Every USDC order on the network&rsquo;s own exchange and Aquarius&rsquo;s USDC pools, read from the ledger and valued at
          the best price. Routes through a third token are not counted, and each issuer also redeems, on its own days and terms. A ClearExit vault pays the fund&rsquo;s own
          price less a fee, while it has the cash.
        </p>
      </div>
    </section>
  );
}
