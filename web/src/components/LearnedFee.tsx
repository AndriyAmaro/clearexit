import { useState, type KeyboardEvent, type PointerEvent } from 'react';
import { GraduationCap } from 'lucide-react';
import month from '../../../contracts/clearexit_vault/src/month.json';
import { formatUnits, type Liquidity } from '../lib/stellar';

const STEPS = month.learned.cash_percent.length;
const LAST = STEPS - 1;
const day = (step: number) => ((step + 1) * 4) / 24;
const percent = (ppm: number) => `${(ppm / 10_000).toFixed(3)}%`;
const line = (values: number[]) =>
  [100, ...values].map((v, i) => `${i ? 'L' : 'M'}${(i / STEPS) * 100} ${100 - v}`).join('');

const SERIES = [
  { name: 'Fee that learns', className: 'learns', run: month.learned },
  { name: 'Fixed at 0.40%', className: 'fixed', run: month.fixed_40 },
];

const RUNS = [
  { name: 'Fixed at 0.30%, a little low', run: month.fixed_30 },
  { name: 'Fixed at 0.40%, a perfect guess until day 15', run: month.fixed_40 },
  { name: 'Fixed at 1.00%, to be safe', run: month.fixed_100 },
  { name: 'The fee that learns', run: month.learned },
];

function direction({ imbalance_bps, fee_ppm, fee_min_ppm, fee_max_ppm }: Liquidity): string {
  if (fee_ppm <= fee_min_ppm && imbalance_bps <= 0) return 'at its lowest: plenty of cash';
  if (fee_ppm >= fee_max_ppm && imbalance_bps >= 0) return 'at its highest: cash is needed';
  if (imbalance_bps > 0) return 'climbing: more tTBILL than cash';
  return imbalance_bps < 0 ? 'falling: more cash than tTBILL' : 'steady: half and half';
}

function MonthChart() {
  const [step, setStep] = useState<number | null>(null);
  const point = (e: PointerEvent<HTMLDivElement>) => {
    const box = e.currentTarget.getBoundingClientRect();
    setStep(Math.min(LAST, Math.max(0, Math.round(((e.clientX - box.left) / box.width) * STEPS) - 1)));
  };
  const key = (e: KeyboardEvent) => {
    const move = { ArrowLeft: -1, ArrowRight: 1, Home: -STEPS, End: STEPS }[e.key];
    if (!move) return;
    e.preventDefault();
    setStep((s) => Math.min(LAST, Math.max(0, (s ?? 0) + move)));
  };
  const at = step === null ? 0 : ((step + 1) / STEPS) * 100;

  return (
    <figure className="month">
      <figcaption>
        <strong>Cash left in the pool, simulated for 30 days</strong>
        <span className="month-legend">
          {SERIES.map((s) => (
            <span key={s.name}><i className={s.className} aria-hidden />{s.name}</span>
          ))}
        </span>
      </figcaption>
      <div className="month-plot">
        {[100, 50, 0].map((v) => <span key={v} className="month-y mono" style={{ top: `${100 - v}%` }}>{v}%</span>)}
        <div
          className="month-area"
          role="img"
          tabIndex={0}
          aria-label={`A fee fixed at 0.40% keeps the pool full until day 15, when the desk wants more; the cash is gone by day 19 and never returns. With the fee that learns, the cash runs out for a few hours on days 4 and 17, comes back both times, and otherwise stays near half of the pool.`}
          onPointerMove={point}
          onPointerLeave={() => setStep(null)}
          onKeyDown={key}
          onFocus={() => setStep((s) => s ?? 0)}
          onBlur={() => setStep(null)}
        >
          <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden>
            {[0, 50, 100].map((y) => <path key={y} className="grid" d={`M0 ${y}H100`} />)}
            {[...SERIES].reverse().map((s) => <path key={s.name} className={s.className} d={line(s.run.cash_percent)} />)}
            <path className="turn" d="M50 0V100" />
            {step !== null && <path className="cross" d={`M${at} 0V100`} />}
          </svg>
          {step !== null && (
            <div className={`month-tip ${at > 55 ? 'left' : ''}`} style={{ left: `${at}%` }}>
              <div>Day {day(step).toFixed(1)}</div>
              {SERIES.map((s) => (
                <div key={s.name}><i className={s.className} aria-hidden /><strong className="mono">{s.run.cash_percent[step]}%</strong> {s.name}</div>
              ))}
            </div>
          )}
        </div>
        {[0, 15, 30].map((d) => <span key={d} className="month-x mono" style={{ left: `${(d / 30) * 100}%` }}>{d === 15 ? 'day 15: the desk wants more' : d || 'day 0'}</span>)}
      </div>
    </figure>
  );
}

/** The fee of the live vault, and what learning it is worth. */
export function LearnedFee({ liquidity }: { liquidity?: Liquidity }) {
  const now = [
    ['Fee now', liquidity && percent(liquidity.fee_ppm), liquidity && direction(liquidity)],
    ['A desk earns', liquidity && percent(liquidity.desk_reward_ppm), 'on the cash it brings back'],
    ['Waiting for desks', liquidity && `${formatUnits(liquidity.desk_pot, 7, 2)} tUSDC`, 'set aside from earlier fees'],
  ];
  return (
    <div className="card" style={{ marginTop: 14 }}>
      <h3 style={{ display: 'flex', alignItems: 'center', gap: 8, fontSize: '0.9rem' }}>
        <GraduationCap size={16} color="#38bdf8" aria-hidden />
        A fee nobody sets
      </h3>
      <p className="section-subtitle">
        Someone has to bring cash back on a Sunday, and only they know what it takes. While the pool is short of cash, the
        fee climbs until it is worth their trip. While it has plenty, the fee falls.
        {liquidity && ` No role can push it out of ${percent(liquidity.fee_min_ppm)} to ${percent(liquidity.fee_max_ppm)} without a day's notice.`}
      </p>
      <div className="learned">
        <dl>
          {now.map(([label, value, note]) => (
            <div key={label}>
              <dt className="kpi-label">{label}</dt>
              <dd><span className="learned-value">{value ?? '…'}</span><span className="kpi-meta">{note}</span></dd>
            </div>
          ))}
        </dl>
        <div>
          <MonthChart />
          <table className="month-runs">
            <thead><tr><th>Same contract, same holders, same desk</th><th>Refused</th><th>Holders paid</th></tr></thead>
            <tbody>
              {RUNS.map(({ name, run }) => (
                <tr key={name}><td>{name}</td><td>{run.refused} of {STEPS}</td><td>{(run.paid_ppm / 10_000).toFixed(2)}%</td></tr>
              ))}
            </tbody>
          </table>
          <p className="section-subtitle">
            The desk comes for 0.20% until day 15 and for 0.50% after it. Nobody tells the vault either number.{' '}
            <a href="https://github.com/AndriyAmaro/clearexit/blob/main/contracts/clearexit_vault/src/learning.rs" target="_blank" rel="noreferrer">The test that draws this</a>
          </p>
          <details>
            <summary>Cash per day, as a table</summary>
            <table className="mono">
              <thead><tr><th>Day</th>{SERIES.map((s) => <th key={s.name}>{s.name}</th>)}</tr></thead>
              <tbody>
                {Array.from({ length: 30 }, (_, i) => i * 6 + 5).map((s) => (
                  <tr key={s}><td>{day(s)}</td>{SERIES.map((x) => <td key={x.name}>{x.run.cash_percent[s]}%</td>)}</tr>
                ))}
              </tbody>
            </table>
          </details>
        </div>
      </div>
    </div>
  );
}
