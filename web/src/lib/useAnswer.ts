import { useEffect, useState } from 'react';

const PAUSE = 12_000;

/** What `ask` answers. A public server that turned us away is asked again until it does; `busy` says so meanwhile. */
export function useAnswer<T>(ask: () => Promise<T>): { answer: T | null; busy: boolean } {
  const [answer, setAnswer] = useState<T | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let timer: number | undefined;
    let gone = false;
    const attempt = () => {
      ask().then(
        (value) => {
          if (!gone) setAnswer(() => value);
        },
        () => {
          if (gone) return;
          setBusy(true);
          timer = window.setTimeout(attempt, PAUSE);
        },
      );
    };
    attempt();
    return () => {
      gone = true;
      window.clearTimeout(timer);
    };
  }, [ask]);
  return { answer, busy: busy && answer === null };
}
