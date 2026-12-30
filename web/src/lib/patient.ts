import type { rpc } from '@stellar/stellar-sdk';

type Call = (...args: unknown[]) => Promise<unknown>;
type Answer = { status?: string; ledger?: number; latestLedger?: number };
const TRIES = 6;

/**
 * The public RPC sometimes answers "preflight queue full; retry later", or not at all. This
 * makes a server ask again. A contract that refuses is an answer, not an error, so it is not asked
 * twice; and sending the same signed transaction twice cannot run it twice.
 *
 * It is also many machines behind one address, and one of them can be a few ledgers behind: asked
 * right after a transaction, it describes the world before it. So once a transaction is confirmed,
 * an answer from an older ledger counts as no answer.
 */
export function patient(server: rpc.Server, pause = 700): rpc.Server {
  const methods = server as unknown as Record<string, Call>;
  let confirmed = 0;

  // Every read of the ledger goes through one of these two, getAccount and its sequence number included.
  for (const method of ['simulateTransaction', '_getLedgerEntries']) {
    const call = methods[method].bind(server);
    methods[method] = async (...args) => {
      const answer = (await call(...args)) as Answer;
      if ((answer.latestLedger ?? confirmed) < confirmed) {
        throw new Error(`it is at ledger ${answer.latestLedger}, and ${confirmed} is already confirmed`);
      }
      return answer;
    };
  }

  for (const method of ['getAccount', 'getLedgerEntries', 'simulateTransaction', 'sendTransaction', 'getTransaction', 'getLatestLedger']) {
    const call = methods[method].bind(server);
    methods[method] = async (...args) => {
      for (let attempt = 1; ; attempt++) {
        try {
          const answer = (await call(...args)) as Answer;
          if (method === 'getTransaction' && answer.status === 'SUCCESS') confirmed = Math.max(confirmed, answer.ledger ?? 0);
          return answer;
        } catch (err) {
          if (attempt === TRIES) {
            const reason = err instanceof Error ? err.message : (err as { message?: string } | null)?.message;
            throw new Error(`The public RPC is not answering (${method}): ${reason ?? String(err)}`);
          }
          await new Promise((resolve) => setTimeout(resolve, pause * attempt));
        }
      }
    };
  }
  return server;
}

/** Fetches JSON, and asks again when the server is busy, broken or silent. */
export async function patientJson<T>(url: string, init?: RequestInit, pause = 700): Promise<T> {
  for (let attempt = 1; ; attempt++) {
    const res = await fetch(url, init).catch((err: unknown) => err as Error);
    if (res instanceof Response && res.ok) return (await res.json()) as T;
    const final = res instanceof Response && res.status < 500 && res.status !== 429;
    if (final || attempt === TRIES) {
      throw new Error(`${new URL(url).host} ${res instanceof Response ? `answered ${res.status}` : `did not answer: ${res.message}`}`);
    }
    await new Promise((resolve) => setTimeout(resolve, pause * attempt));
  }
}
