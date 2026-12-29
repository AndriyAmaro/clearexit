import { useEffect, useState } from 'react';
import { DoorOpen } from 'lucide-react';
import { exitDepth, type ExitDepth as Depth } from '../lib/depth';

const short = new Intl.NumberFormat('en-US', { notation: 'compact', maximumFractionDigits: 1 });
const dollars = (n: number) => `$${n >= 1_000_000 ? short.format(n) : Math.round(n).toLocaleString('en-US')}`;
const total = (funds: Depth[], key: 'value' | 'bids') => funds.reduce((sum, fund) => sum + fund[key], 0);

/** The gap this project fills, read from Stellar mainnet when the page opens. */
export function ExitDepth() {
  const [funds, setFunds] = useState<Depth[] | null>(null);
  const [failed, setFailed] = useState(false);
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
          <table className="month-runs">
            <thead><tr><th>Token</th><th>Issued</th><th>USDC bids</th></tr></thead>
            <tbody>
              {funds.map((f) => (
                <tr key={f.code}>
                  <td>{f.code}, {f.company}</td>
                  <td>{dollars(f.value)}</td>
                  <td>{f.bids ? dollars(f.bids) : 'none'}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        <p className="section-subtitle">
          Every USDC order on the network&rsquo;s own exchange, from public data. Pools inside contracts are not counted, and
          each issuer also redeems, on its own days and terms.
        </p>
      </div>
    </section>
  );
}
