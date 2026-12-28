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
  { name: 'Fixed fee', className: 'fixed', run: month.fixed },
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
          aria-label={`Both pools run out of cash on day 4. With a fixed fee it stays at zero and ${month.fixed.refused} of ${STEPS} redemptions are refused. With the fee that learns it is back at about half within hours and ${month.learned.refused} is refused.`}
          onPointerMove={point}
          onPointerLeave={() => setStep(null)}
          onKeyDown={key}
          onFocus={() => setStep((s) => s ?? 0)}
          onBlur={() => setStep(null)}
        >
          <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden>
            {[0, 50, 100].map((y) => <path key={y} className="grid" d={`M0 ${y}H100`} />)}
            {[...SERIES].reverse().map((s) => <path key={s.name} className={s.className} d={line(s.run.cash_percent)} />)}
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
        {[0, 10, 20, 30].map((d) => <span key={d} className="month-x mono" style={{ left: `${(d / 30) * 100}%` }}>{d ? d : 'day 0'}</span>)}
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
          <p className="section-subtitle">
            The same contract, the same holders, and a desk that wants 0.20% when the vault offers 0.15%. Redemptions
            refused: <strong>{month.fixed.refused} of {STEPS}</strong> with a fixed fee,{' '}
            <strong>{month.learned.refused} of {STEPS}</strong> with this one.{' '}
            <a href="https://github.com/AndriyAmaro/clearexit/blob/main/contracts/clearexit_vault/src/learning.rs" target="_blank" rel="noreferrer">The test that draws this</a>
          </p>
          <details>
            <summary>As a table</summary>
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
