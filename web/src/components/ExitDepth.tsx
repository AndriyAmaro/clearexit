import { useEffect, useState } from 'react';
import { DoorOpen } from 'lucide-react';
import { exitDepth, sell, type ExitDepth as Depth } from '../lib/depth';

const short = new Intl.NumberFormat('en-US', { notation: 'compact', maximumFractionDigits: 1 });
const dollars = (n: number) => `$${n >= 1_000_000 ? short.format(n) : Math.round(n).toLocaleString('en-US')}`;
const total = (funds: Depth[], key: 'value' | 'bids') => funds.reduce((sum, fund) => sum + fund[key], 0);
const SIZES = [1_000, 10_000, 100_000, 1_000_000];

/** Two squares drawn to scale: everything issued, and everything waiting to buy it. */
function ToScale({ value, bids }: { value: number; bids: number }) {
  const side = Math.sqrt(bids / value) * 100;
  return (
    <svg className="depth-scale" viewBox="0 0 100 100" role="img" aria-label={`Drawn to scale: a square for ${dollars(value)} of tokens, and in its corner a square for ${dollars(bids)} of buyers, ${side.toFixed(1)}% as wide.`}>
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
          {funds && <ToScale value={total(funds, 'value')} bids={total(funds, 'bids')} />}
          <div>
            <p className="depth-line" role="status">
              {failed && 'Stellar mainnet did not answer. Reload the page to ask again.'}
              {!failed && !funds && 'Reading Stellar mainnet…'}
              {funds && (
                <>
                  <strong className="mono">{dollars(total(funds, 'bids'))}</strong> stand ready to buy{' '}
                  <strong className="mono">{dollars(total(funds, 'value'))}</strong> of tokenized Treasuries.
                </>
              )}
            </p>
            {funds && (
              <>
                <p className="section-subtitle">The square is every token issued. The green dot in its corner is every buyer, to scale.</p>
                <div className="depth-sizes" role="group" aria-label="How much to sell">
                  <span>Sell now, on the network&rsquo;s exchange:</span>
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
            <thead><tr><th>Token</th><th>Issued</th><th>USDC bids</th><th>{dollars(worth)} of it sells for</th></tr></thead>
            <tbody aria-live="polite">
              {funds.map((f) => (
                <tr key={f.code}>
                  <td>{f.code}, {f.company}</td>
                  <td>{dollars(f.value)}</td>
                  <td>{f.bids ? dollars(f.bids) : 'none'}</td>
                  <td><Offer fund={f} worth={worth} /></td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        <p className="section-subtitle">
          Every USDC order on the network&rsquo;s own exchange, from public data, valued at the best bid. Pools inside contracts
          are not counted, and each issuer also redeems, on its own days and terms. A ClearExit vault pays the fund&rsquo;s own
          price less a fee, while it has the cash.
        </p>
      </div>
    </section>
  );
}
