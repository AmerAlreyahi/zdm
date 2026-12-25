// The list of links on a page.
import { isWeb } from './rules.ts';

export interface Link { url: string; name: string }
export type Kind = 'image' | 'video' | 'file' | 'page';
export const MAX_LINKS = 2000;

export function nameOf(url: string): string {
  const u = new URL(url);
  let last = u.pathname.split('/').filter(Boolean).pop() ?? '';
  try { last = decodeURIComponent(last); } catch { /* as it stands */ }
  return plainName(last) || u.hostname;
}

/** Only a file name: decoding can bring back slashes, and direction marks can hide the real ending. */
export function plainName(name: string): string {
  const last = name.split(/[\\/]/).pop() ?? '';
  const clean = last.replace(/[\u0000-\u001f\u007f-\u009f\u200e\u200f\u202a-\u202e\u2066-\u2069]/g, '').trim();
  return /^\.*$/.test(clean) ? '' : clean.slice(0, 255);
}

export function tidy(raw: { url: string }[]): Link[] {
  const urls = new Set(raw.map((l) => l.url).filter((u) => typeof u === 'string' && isWeb(u)));
  return [...urls].slice(0, MAX_LINKS).map((url) => ({ url, name: nameOf(url) }));
}

export function kindOf(name: string): Kind {
  const ext = /\.([a-z0-9]{1,8})$/i.exec(name)?.[1]?.toLowerCase();
  if (!ext || /^(html?|php|aspx?|jsp)$/.test(ext)) return 'page';
  if (/^(avif|bmp|gif|jpe?g|png|svg|tiff?|webp)$/.test(ext)) return 'image';
  if (/^(avi|m4a|m4v|mkv|mov|mp3|mp4|ogg|opus|wav|webm|flac)$/.test(ext)) return 'video';
  return 'file';
}

/** `*` and `?` make the filter a pattern for the whole name; otherwise it is text inside it. */
export function matches(name: string, filter: string): boolean {
  if (!/[*?]/.test(filter)) return name.toLowerCase().includes(filter.toLowerCase());
  const re = filter.replace(/[.+^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*').replace(/\?/g, '.');
  return new RegExp(`^${re}$`, 'i').test(name);
}

/** Runs inside the page, only when the person opens the list. It must not use anything from outside. */
export function collect(): { page: string; links: { url: string }[] } {
  const found = document.querySelectorAll<HTMLElement>('a[href], area[href], img[src], video[src], audio[src], source[src]');
  return {
    page: location.href,
    links: Array.from(found, (e) => ({ url: (e as HTMLAnchorElement).href || (e as HTMLImageElement).src })),
  };
}
