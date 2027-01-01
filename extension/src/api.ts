// What the pages and the worker share: the browser's API, the settings and talking to ZDM.
import { type Ask, type Reply, request, send } from './protocol.ts';

/** Firefox gives promises on `browser`, Chrome and Edge on `chrome`. */
export const api: typeof chrome = (globalThis as { browser?: typeof chrome }).browser ?? chrome;
export const t = (key: string, ...subs: (string | number)[]): string => api.i18n.getMessage(key, subs.map(String)) || key;

export interface Settings { enabled: boolean; minMB: number; off: string[]; cookies: boolean; incognito: boolean }
const DEFAULTS: Settings = { enabled: true, minMB: 5, off: [], cookies: true, incognito: false };
export const loadSettings = async (): Promise<Settings> => (await api.storage.local.get({ ...DEFAULTS })) as unknown as Settings;
export const saveSettings = (s: Partial<Settings>): Promise<void> => api.storage.local.set(s);

/** The setup for every system. */
export const ZDM_PAGE = 'https://github.com/AmerAlreyahi/zdm#get-it';
/** To pass on a sign-in. Firefox counts what goes to a program on the same computer as leaving the browser, and asks for that too. */
export const SIGN_IN = {
  permissions: ['cookies' as const],
  ...(location.protocol === 'moz-extension:' ? { data_collection: ['authenticationInfo'] } : {}),
};
/** What catching needs, asked together when the person allows it. */
export const ACCESS = { ...SIGN_IN, origins: ['<all_urls>'] };
export const hasAccess = (): Promise<boolean> => api.permissions.contains({ origins: ACCESS.origins });

export const ask = (a: Ask): Promise<Reply> =>
  send(request(a), (host, m) => api.runtime.sendNativeMessage(host, m));

/** A mark on the icon of the extension: something waits for the person in its window. */
export async function mark(text: '!' | ''): Promise<void> {
  await api.action.setBadgeBackgroundColor({ color: '#F0A35E' });
  await api.action.setBadgeText({ text });
}

const browserName = (): string =>
  /Firefox\//.test(navigator.userAgent) ? 'Firefox' : /Edg\//.test(navigator.userAgent) ? 'Edge' : 'Chrome';
export const hello = (): Promise<Reply> => ask({ type: 'hello', browser: browserName(), version: api.runtime.getManifest().version });

/** The sign-in for this one address, if the person allows it. Never stored, never logged. */
export async function cookiesFor(url: string, storeId?: string): Promise<string> {
  try {
    if (!(await loadSettings()).cookies || !(await api.permissions.contains(SIGN_IN))) return '';
    const all = await api.cookies.getAll(storeId ? { url, storeId } : { url });
    return all.map((c) => (c.name ? `${c.name}=${c.value}` : c.value)).join('; ');
  } catch {
    return '';
  }
}
