// Taking a download over. The browser's copy is cancelled only after ZDM answered that it has it.
import type { Reply } from './protocol.ts';

export interface Deps {
  ask: () => Promise<Reply>;
  /** Kept where it survives the service worker being stopped. */
  remember: (id: number) => Promise<void>;
  forget: (id: number) => Promise<void>;
  remembered: () => Promise<number[]>;
  cancel: (id: number) => Promise<void>;
  state: (id: number) => Promise<string | undefined>;
  erase: (id: number) => Promise<void>;
}

async function drop(id: number, d: Deps): Promise<boolean> {
  try {
    await d.cancel(id);
    // Finished before ZDM answered: the file is the person's, leave it in the list.
    if ((await d.state(id)) !== 'complete') await d.erase(id);
    return true;
  } catch {
    return false;
  } finally {
    await d.forget(id);
  }
}

/** ZDM's answer; null if ZDM has it but the browser's download could not be stopped. */
export async function takeOver(id: number, d: Deps): Promise<Reply | null> {
  let reply: Reply;
  try {
    reply = await d.ask();
    if (!reply.ok) return reply;
    await d.remember(id);
  } catch {
    return { ok: false, reason: 'error', message: '' };
  }
  return (await drop(id, d)) ? reply : null;
}

/** After a restart: only downloads ZDM had already said yes to are cancelled. */
export async function finish(d: Omit<Deps, 'ask'>): Promise<void> {
  for (const id of await d.remembered()) await drop(id, { ...d, ask: async () => ({ ok: true }) });
}
