import { useEffect, useState, type KeyboardEvent, type PointerEvent } from 'react';
import { exitLog, type Measured } from '../lib/depth';

const dollars = (n: number) => `$${Math.round(n).toLocaleString('en-US')}`;
const when = new Intl.DateTimeFormat('en-US', { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', hour12: false, timeZone: 'UTC' });
const time = (row: Measured) => `${when.format(Date.parse(row.at))} UTC`;
/** The next round number, so that the axis ends above the line. */
const ceiling = (n: number) => {
  const unit = 10 ** Math.floor(Math.log10(n));
  return Math.ceil(n / unit) * unit;
};

/** What the robot of .github/workflows/exit.yml has measured, one point an hour. Nothing until there are two. */
export function ExitHistory() {
  const [rows, setRows] = useState<Measured[]>([]);
  const [at, setAt] = useState<number | null>(null);
  useEffect(() => {
    exitLog().then(setRows, () => undefined);
  }, []);
  const first = rows[0];
  const last = rows.at(-1);
  if (!first || !last || first === last) return null;

  const start = Date.parse(first.at);
  const span = Date.parse(last.at) - start;
  const top = ceiling(Math.max(1, ...rows.map((row) => row.sellable)));
  const x = (row: Measured) => ((Date.parse(row.at) - start) / span) * 100;
  const y = (row: Measured) => 100 - (row.sellable / top) * 100;
  const least = rows.reduce((a, b) => (b.sellable < a.sellable ? b : a));
  const most = rows.reduce((a, b) => (b.sellable > a.sellable ? b : a));
  const shown = at === null ? undefined : rows[at];

  const point = (e: PointerEvent<HTMLDivElement>) => {
    const box = e.currentTarget.getBoundingClientRect();
    const wanted = ((e.clientX - box.left) / box.width) * 100;
    setAt(rows.reduce((best, row, i) => (Math.abs(x(row) - wanted) < Math.abs(x(rows[best]) - wanted) ? i : best), 0));
  };
  const key = (e: KeyboardEvent) => {
    const move = { ArrowLeft: -1, ArrowRight: 1, Home: -rows.length, End: rows.length }[e.key];
    if (!move) return;
    e.preventDefault();
    setAt((i) => Math.min(rows.length - 1, Math.max(0, (i ?? 0) + move)));
  };

  return (
    <figure className="month exit-history">
      <figcaption>
        <strong>What could be sold at 95&cent; or better, measured every hour</strong>
        <span className="month-legend">from {dollars(least.sellable)} to {dollars(most.sellable)} so far</span>
      </figcaption>
      <div className="month-plot">
        {[1, 0.5, 0].map((part) => (
          <span key={part} className="month-y mono" style={{ top: `${100 - part * 100}%` }}>${part ? `${((top * part) / 1000).toLocaleString('en-US')}K` : 0}</span>
        ))}
        <div
          className="month-area"
          role="img"
          tabIndex={0}
          aria-label={`${rows.length} measurements. The most was ${dollars(most.sellable)}, on ${time(most)}. The least was ${dollars(least.sellable)}, on ${time(least)}. The last is ${dollars(last.sellable)}.`}
          onPointerMove={point}
          onPointerLeave={() => setAt(null)}
          onKeyDown={key}
          onFocus={() => setAt((i) => i ?? rows.length - 1)}
          onBlur={() => setAt(null)}
        >
          <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden>
            {[0, 50, 100].map((line) => <path key={line} className="grid" d={`M0 ${line}H100`} />)}
            <path className="learns" d={rows.map((row, i) => `${i ? 'L' : 'M'}${x(row)} ${y(row)}`).join('')} />
            {shown && <path className="cross" d={`M${x(shown)} 0V100`} />}
          </svg>
          {[first, last, shown].map((row, i) => row && <i key={i} className="exit-dot" style={{ left: `${x(row)}%`, top: `${y(row)}%` }} aria-hidden />)}
          {shown && (
            <div className={`month-tip ${x(shown) > 55 ? 'left' : ''}`} style={{ left: `${x(shown)}%` }}>
              <div>{time(shown)}</div>
              <strong className="mono">{dollars(shown.sellable)}</strong>
            </div>
          )}
        </div>
        <span className="month-x mono" style={{ left: 0, transform: 'none' }}>{time(first)}</span>
        <span className="month-x mono" style={{ left: '100%', transform: 'translateX(-100%)' }}>{time(last)}</span>
      </div>
      <p className="section-subtitle">
        An exit made of other people&rsquo;s orders lasts as long as they leave them there.{' '}
        <a href="https://github.com/AndriyAmaro/clearexit/blob/exit-data/exit.jsonl" target="_blank" rel="noreferrer">Every measurement, as open data</a>
      </p>
    </figure>
  );
}
