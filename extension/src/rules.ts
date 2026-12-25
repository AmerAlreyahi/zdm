// Which downloads are caught. No browser calls here.
export interface Item {
  id: number; url: string; finalUrl?: string; referrer?: string; totalBytes: number; incognito: boolean;
  state: string; startTime: string; byExtensionId?: string;
}
export interface Ctx {
  enabled: boolean; minBytes: number; off: string[]; incognito: boolean; selfId: string; now: number;
  /** Was this address the target of a form? */
  posted: (url: string) => boolean;
}

export function isWeb(url: string): boolean {
  try { return /^https?:$/.test(new URL(url).protocol); } catch { return false; }
}
/** What a browser would tell `target` about `page`: never the whole address to another site, nothing without https. */
export function referrerFor(page: string, target: string): string {
  if (!isWeb(page) || !isWeb(target)) return '';
  const from = new URL(page);
  const to = new URL(target);
  if (from.protocol === 'https:' && to.protocol === 'http:') return '';
  return from.origin === to.origin ? from.origin + from.pathname + from.search : `${from.origin}/`;
}
export const hostOf = (url: string): string => (isWeb(url) ? new URL(url).hostname : '');
export const isOff = (host: string, off: string[]): boolean => off.some((s) => host === s || host.endsWith(`.${s}`));

export function normalizeSite(input: string): string | null {
  const s = input.trim();
  if (!s || /\s/.test(s)) return null;
  try { return hostOf(s.includes('://') ? s : `https://${s}`) || null; } catch { return null; }
}

export function shouldCatch(item: Item, c: Ctx): boolean {
  const url = item.finalUrl || item.url;
  if (!c.enabled || !isWeb(item.url) || !isWeb(url)) return false;
  if (item.state !== 'in_progress' || item.byExtensionId === c.selfId) return false;
  // Old ones come back when the browser resumes them; what was a form then is no longer known.
  if (c.now - Date.parse(item.startTime) > 60_000) return false;
  if (item.incognito && !c.incognito) return false;
  if (c.posted(item.url) || c.posted(url)) return false; // a form can't be sent again
  if (item.totalBytes > 0 && item.totalBytes < c.minBytes) return false; // unknown size is caught
  return ![item.url, url, item.referrer ?? ''].some((u) => isOff(hostOf(u), c.off));
}

const KEEP_MS = 10 * 60_000;
/** The last addresses a form was sent to. */
export class PostSeen {
  #seen: Map<string, number>;
  constructor(entries: [string, number][] = []) { this.#seen = new Map(entries.slice(-50)); }
  add(url: string, now: number): void {
    this.#seen.delete(url);
    this.#seen.set(url, now);
    if (this.#seen.size > 50) this.#seen.delete(this.#seen.keys().next().value as string);
  }
  has(url: string, now: number): boolean { return now - (this.#seen.get(url) ?? -KEEP_MS) < KEEP_MS; }
  entries(): [string, number][] { return [...this.#seen]; }
}
