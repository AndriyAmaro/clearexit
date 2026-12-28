import type { rpc } from '@stellar/stellar-sdk';

type Call = (...args: unknown[]) => Promise<unknown>;
const TRIES = 6;

/**
 * The public Testnet RPC sometimes answers "preflight queue full; retry later", or not at all. This
 * makes a server ask again. A contract that refuses is an answer, not an error, so it is not asked
 * twice; and sending the same signed transaction twice cannot run it twice.
 */
export function patient(server: rpc.Server): rpc.Server {
  for (const method of ['getAccount', 'simulateTransaction', 'sendTransaction', 'getTransaction', 'getLatestLedger'] as const) {
    const call = (server[method] as Call).bind(server);
    const again: Call = async (...args) => {
      for (let attempt = 1; ; attempt++) {
        try {
          return await call(...args);
        } catch (err) {
          if (attempt === TRIES) {
            const reason = err instanceof Error ? err.message : (err as { message?: string } | null)?.message;
            throw new Error(`The Testnet RPC is not answering (${method}): ${reason ?? String(err)}`);
          }
          await new Promise((resolve) => setTimeout(resolve, 700 * attempt));
        }
      }
    };
    Object.assign(server, { [method]: again });
  }
  return server;
}
