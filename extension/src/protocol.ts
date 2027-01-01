// What the extension and ZDM say to each other over native messaging. Every message is here; the bridge follows this file.
export const HOST = 'io.github.ameralreyahi.zdm';
export const WAIT_MS = 5000;

// `name` comes from a site: ZDM makes it safe again before it becomes a path. `page` is for showing only, never sent to a site.
export type Ask =
  | { type: 'hello'; browser: string; version: string } // version: the extension's
  | { type: 'add'; url: string; name?: string; size?: number; referrer?: string; cookies?: string; userAgent?: string; page?: string }
  | { type: 'addMany'; links: { url: string; name?: string }[]; page: string }
  | { type: 'choose'; url: string } // ZDM shows its own window for it
  | { type: 'open'; what: 'app' | 'download'; download?: DownloadRef };
export type Request = Ask & { v: 1; id: string };
/** Names a download in ZDM's list. */
export type DownloadRef = number | string;

export type Reply =
  | { ok: true; app?: string; download?: DownloadRef; count?: number }
  | { ok: false; reason: string; message: string };
export type Status = 'connected' | 'not-running' | 'not-installed';

export const request = (ask: Ask): Request => ({ ...ask, v: 1, id: crypto.randomUUID() });

const text = (x: unknown, max = 1000): x is string => typeof x === 'string' && x.length <= max;
const count = (x: unknown): x is number => Number.isSafeInteger(x) && (x as number) >= 0;

/** The answer to request `id`, or null if it isn't a valid one. Only known fields are kept. */
export function parseReply(type: Ask['type'], id: string, raw: unknown): Reply | null {
  if (typeof raw !== 'object' || raw === null) return null;
  const r = raw as Record<string, unknown>;
  if (r.v !== 1 || r.id !== id) return null;
  if (r.ok === false) return text(r.reason, 100) && text(r.message) ? { ok: false, reason: r.reason, message: r.message } : null;
  if (r.ok !== true) return null;
  if (type === 'hello') return text(r.app, 100) ? { ok: true, app: r.app } : null;
  if (type === 'add') return count(r.download) || text(r.download, 100) ? { ok: true, download: r.download } : null;
  if (type === 'addMany') return count(r.count) ? { ok: true, count: r.count } : null;
  return { ok: true };
}

export type Transport = (host: string, message: Request) => Promise<unknown>;

/** Asks ZDM and always comes back within `ms`: every failure is a refusal with a reason. */
export async function send(message: Request, transport: Transport, ms = WAIT_MS): Promise<Reply> {
  const no = (reason: string, why = ''): Reply => ({ ok: false, reason, message: why });
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<Reply>((done) => { timer = setTimeout(() => done(no('timeout')), ms); });
  const answer = (async () => parseReply(message.type, message.id, await transport(HOST, message)) ?? no('bad-reply'))()
    .catch((e: unknown) => {
      const why = e instanceof Error ? e.message : String(e);
      // Chrome: "Specified native messaging host not found." Firefox: "No such native application …"
      return no(/host not found|no such native application/i.test(why) ? 'not-installed' : 'not-running', why);
    });
  try { return await Promise.race([answer, late]); } finally { clearTimeout(timer); }
}

export const status = (r: Reply): Status =>
  r.ok ? 'connected' : r.reason === 'not-installed' ? 'not-installed' : 'not-running';
/** ZDM was not reached at all. It saying no is something else. */
export const unreached = (r: Reply): boolean => !r.ok && ['not-installed', 'not-running', 'timeout'].includes(r.reason);
