import { useEffect, useState } from 'react';
import { Bot, ExternalLink } from 'lucide-react';
import { formatTimestampAge } from '../lib/stellar';

const REPO = 'AndriyAmaro/clearexit';
const ROBOTS = [
  {
    file: 'watch.yml',
    name: 'Watchman',
    schedule: 'on a 30-minute schedule',
    job: 'Books a clawback the vault has not noticed, keeps the daily price limit measured from a recent price, trips the breaker if the feeds disagree.',
  },
  {
    file: 'heartbeat.yml',
    name: 'Heartbeat',
    schedule: 'on a twice-a-day schedule',
    job: 'Runs all four journeys above for real, pays the storage of the contracts, and runs them on a fresh copy of mainnet’s ledger.',
  },
  {
    file: 'liquidate.yml',
    name: 'Liquidator',
    schedule: 'on a daily schedule',
    job: 'Takes out a loan on the Blend market, waits until the interest makes it a bad one, then liquidates it through this vault for a profit. The issuer never approved it.',
  },
];

interface Run {
  html_url: string;
  conclusion: string;
  event: string;
  updated_at: string;
}

/** The last finished run on main, from GitHub's public API. Null if GitHub does not say. */
async function lastRun(file: string): Promise<Run | null> {
  const url = `https://api.github.com/repos/${REPO}/actions/workflows/${file}/runs?branch=main&status=completed&per_page=1`;
  const res = await fetch(url).catch(() => null);
  if (!res?.ok) return null;
  const { workflow_runs } = (await res.json()) as { workflow_runs: Run[] };
  return workflow_runs[0] ?? null;
}

export function Robots() {
  const [runs, setRuns] = useState<(Run | null)[] | null>(null);
  useEffect(() => {
    void Promise.all(ROBOTS.map((r) => lastRun(r.file))).then(setRuns);
  }, []);

  return (
    <div className="card" style={{ marginTop: 14 }}>
      <h3 style={{ display: 'flex', alignItems: 'center', gap: 8, fontWeight: 600, fontSize: '0.9rem' }}>
        <Bot size={16} color="#38bdf8" aria-hidden />
        Three robots use it and look after it. None has a key
      </h3>
      <div className="feeds-grid robots-grid">
        {ROBOTS.map((robot, i) => {
          const run = runs?.[i];
          const passed = run?.conclusion === 'success';
          return (
            <div key={robot.file} className="feed-card">
              <div className="feed-top">
                <span className="feed-name">{robot.name}</span>
                <span className="pill mono">{robot.schedule}</span>
              </div>
              <p className="section-subtitle">{robot.job}</p>
              <div className="feed-row">
                <span>
                  {runs === null && 'Asking GitHub…'}
                  {run && `Last run ${formatTimestampAge(BigInt(Math.floor(Date.parse(run.updated_at) / 1000)))}: `}
                  {run && <strong style={{ color: passed ? '#34d399' : '#fb7185' }}>{passed ? 'passed' : run.conclusion}</strong>}
                  {run && (run.event === 'schedule' ? ', on schedule' : ', started by hand')}
                </span>
                <a href={run?.html_url ?? `https://github.com/${REPO}/actions/workflows/${robot.file}`} target="_blank" rel="noreferrer">
                  {run ? 'log' : 'all runs'} <ExternalLink size={12} aria-hidden />
                </a>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
