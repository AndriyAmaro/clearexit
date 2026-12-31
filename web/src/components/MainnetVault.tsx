import { ExternalLink, Landmark } from 'lucide-react';
import record from '../../../deployment/mainnet.json';
import { read } from '../lib/funds';
import { formatUnits, shortId } from '../lib/stellar';
import { useAnswer } from '../lib/useAnswer';

const EXPLORER = 'https://stellar.expert/explorer/public';
const { vault, guard } = record.contracts;
const tx = (label: string) => `${EXPLORER}/tx/${record.transactions.find((t) => t.label.startsWith(label))?.hash}`;

interface Now {
  usdc: bigint;
  ustry: bigint;
  solvent: boolean;
  /** Absent while the guard refuses to give a price. */
  price?: { median_price: bigint; spread_bps: number };
}

async function readVault(): Promise<Now> {
  const [state, books, price] = await Promise.all([
    read<{ actual_usdc: bigint; actual_rwa: bigint }>(vault, 'get_state'),
    read<{ all_hold: boolean }>(vault, 'check_invariants'),
    read<NonNullable<Now['price']>>(guard, 'get_safe_price').catch(() => undefined),
  ]);
  return { usdc: state.actual_usdc, ustry: state.actual_rwa, solvent: books.all_hold, price };
}

/** The one vault with real money in it, read from mainnet when the page opens. */
export function MainnetVault() {
  const { answer: now, busy } = useAnswer(readVault);
  const waiting = busy ? 'server busy, asking again…' : '…';
  const figures = [
    ['Holds now', now ? `${formatUnits(now.usdc, 7, 2)} USDC and ${formatUnits(now.ustry, 7, 2)} USTRY` : waiting],
    ['USTRY is worth', now ? (now.price ? `$${formatUnits(now.price.median_price, 7, 4)}` : 'the oracles disagree or are late') : waiting],
    ['Its books', now ? (now.solvent ? 'every invariant holds' : 'an invariant is broken') : waiting],
  ];

  return (
    <section className="section" id="mainnet">
      <div className="card">
        <h2 style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: '0.9rem' }}>
          <Landmark size={16} color="#38bdf8" aria-hidden />
          On mainnet too: real dollars, a real Treasury
        </h2>
        <p className="depth-line">
          On 30 December 2026 this vault bought 2 USTRY, Etherfuse&rsquo;s tokenized Treasury, for <strong className="mono">2.1637 USDC</strong>.
          The next day its provider took out a fifth of what the vault held.
        </p>
        <p className="section-subtitle">
          Circle&rsquo;s USDC, a price that RedStone and Reflector have to agree on, and the same bytes the journeys above run on Testnet.{' '}
          <a href={tx('deposit')} target="_blank" rel="noreferrer">Deposit</a>, <a href={tx('redeem')} target="_blank" rel="noreferrer">redemption</a>,{' '}
          <a href={tx('restock')} target="_blank" rel="noreferrer">sale back</a>,{' '}
          <a href={tx('withdraw')} target="_blank" rel="noreferrer">withdrawal</a>.
        </p>
        <dl className="mainnet-now" role="status">
          {figures.map(([label, value]) => (
            <div key={label}>
              <dt className="kpi-label">{label}</dt>
              <dd className="mono">{value}</dd>
            </div>
          ))}
        </dl>
        <p className="section-subtitle">
          <a href={`${EXPLORER}/contract/${vault}`} target="_blank" rel="noreferrer">
            Vault {shortId(vault)} <ExternalLink size={12} aria-hidden />
          </a>{' '}
          It is a proof, not a service: the money in it is ours, one key administers it, and nobody outside has audited the code. Please do not deposit.
        </p>
      </div>
    </section>
  );
}
