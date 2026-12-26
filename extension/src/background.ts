import { api, ask, cookiesFor, loadSettings, t } from './api.ts';
import { type Deps, finish, takeOver } from './catch.ts';
import { nameOf, plainName } from './links.ts';
import type { Reply } from './protocol.ts';
import { isWeb, type Item, PostSeen, referrerFor, shouldCatch } from './rules.ts';

// Firefox's download items also say which cookie jar they used, and have no finalUrl.
type Download = chrome.downloads.DownloadItem & { cookieStoreId?: string };

// Forms: only seen on sites the person allowed, which is why nothing is caught without that.
let posts = new PostSeen();
const postsReady = api.storage.session.get('posts').then((r) => {
  posts = new PostSeen([...((r.posts as [string, number][] | undefined) ?? []), ...posts.entries()]);
});
function onPost(d: { method: string; url: string }): undefined {
  if (d.method !== 'POST') return undefined;
  posts.add(d.url, Date.now());
  void postsReady.then(() => api.storage.session.set({ posts: posts.entries() }));
  return undefined;
}
function watchForms(): void {
  api.webRequest.onBeforeRequest.removeListener(onPost);
  api.webRequest.onBeforeRequest.addListener(onPost, { urls: ['<all_urls>'], types: ['main_frame', 'sub_frame'] });
}
watchForms();
// Registered again when access is given, so that it surely covers the new sites.
api.permissions.onAdded.addListener(watchForms);

const journal: Omit<Deps, 'ask'> = {
  remember: (id) => api.storage.session.set({ [`take:${id}`]: true }),
  forget: (id) => api.storage.session.remove(`take:${id}`),
  remembered: async () => Object.keys(await api.storage.session.get(null))
    .filter((k) => k.startsWith('take:')).map((k) => Number(k.slice(5))),
  cancel: (id) => api.downloads.cancel(id),
  state: async (id) => (await api.downloads.search({ id }))[0]?.state,
  erase: async (id) => { await api.downloads.erase({ id }); },
};
void finish(journal);

/** Can forms to this address be seen? */
async function canSee(url: string): Promise<boolean> {
  const { protocol, hostname } = new URL(url);
  return api.permissions.contains({ origins: [`${protocol}//${hostname}/*`] });
}

export interface Note {
  ok: boolean; name: string; url: string; size?: number; download?: number | string; message?: string;
  /** Where it began, so that "Use the browser" stays there. */
  private?: boolean; storeId?: string;
}
/** The small window that says what happened, with the way back to the browser. */
async function tell(note: Note): Promise<void> {
  const k = `note:${crypto.randomUUID()}`;
  await api.storage.session.set({ [k]: note });
  await api.windows.create({ url: `caught.html?k=${k}`, type: 'popup', width: 540, height: 180 });
}

function noteFor(reply: Reply, url: string, name: string, from: { private: boolean; storeId?: string }, size?: number): Note {
  return {
    ok: reply.ok, url, name, ...from,
    ...(size ? { size } : {}),
    ...(reply.ok ? (reply.download === undefined ? {} : { download: reply.download }) : { message: reply.message }),
  };
}

async function add(url: string, o: { name?: string; size?: number; referrer?: string; page?: string; storeId?: string; private: boolean }) {
  // Chrome doesn't name a private window's cookie jar, so no sign-in goes with its downloads.
  const cookies = o.private && !o.storeId ? '' : await cookiesFor(url, o.storeId);
  const referrer = referrerFor(o.referrer ?? '', url);
  return ask({
    type: 'add', url, userAgent: navigator.userAgent,
    ...(o.name ? { name: o.name } : {}),
    ...(o.size ? { size: o.size } : {}),
    ...(referrer ? { referrer } : {}),
    ...(o.page && isWeb(o.page) ? { page: o.page } : {}),
    ...(cookies ? { cookies } : {}),
  });
}

async function consider(item: Download): Promise<void> {
  await postsReady;
  const s = await loadSettings();
  const now = Date.now();
  const ctx = {
    enabled: s.enabled, minBytes: s.minMB * 1e6, off: s.off, incognito: s.incognito,
    selfId: api.runtime.id, now, posted: (u: string) => posts.has(u, now),
  };
  if (!shouldCatch(item as Item, ctx)) return;
  const url = item.finalUrl || item.url;
  if (!(await canSee(item.url)) || !(await canSee(url))) return;

  const name = plainName(item.filename) || nameOf(url);
  const from = { private: item.incognito, ...(item.cookieStoreId ? { storeId: item.cookieStoreId } : {}) };
  const size = item.totalBytes > 0 ? item.totalBytes : undefined;
  const reply = await takeOver(item.id, {
    ...journal,
    ask: () => add(url, {
      name, ...from, referrer: item.referrer,
      ...(size ? { size } : {}),
    }),
  });
  if (reply?.ok) await tell(noteFor(reply, url, name, from, size));
}

if (api.downloads.onDeterminingFilename) {
  // Chrome and Edge hold the file name, and so the end of the download, until suggest() is called.
  api.downloads.onDeterminingFilename.addListener((item, suggest) => {
    void consider(item).finally(() => {
      try { suggest(); } catch { /* cancelled meanwhile */ }
    });
    return true;
  });
} else {
  api.downloads.onCreated.addListener((item) => void consider(item));
}

function menus(): void {
  void api.contextMenus.removeAll().then(() => {
    api.contextMenus.create({ id: 'one', title: t('menuOne'), contexts: ['link', 'image', 'video', 'audio'] });
    api.contextMenus.create({ id: 'choose', title: t('menuChoose'), contexts: ['link', 'image', 'video', 'audio'] });
    api.contextMenus.create({ id: 'all', title: t('menuAll'), contexts: ['page', 'link'] });
  });
}
api.runtime.onStartup.addListener(menus);
api.runtime.onInstalled.addListener(({ reason }) => {
  menus();
  if (reason === 'install') void api.tabs.create({ url: 'welcome.html' });
});

api.contextMenus.onClicked.addListener((info, tab) => {
  if (info.menuItemId === 'all') {
    if (tab?.id !== undefined) void api.windows.create({ url: `popup.html?tab=${tab.id}`, type: 'popup', width: 400, height: 640 });
    return;
  }
  const url = info.linkUrl ?? info.srcUrl ?? '';
  if (!isWeb(url)) return;
  const storeId = (tab as { cookieStoreId?: string } | undefined)?.cookieStoreId;
  const from = { private: tab?.incognito ?? false, ...(storeId ? { storeId } : {}) };
  if (info.menuItemId === 'choose') {
    void ask({ type: 'choose', url }).then((reply) => (reply.ok ? undefined : tell(noteFor(reply, url, nameOf(url), from))));
    return;
  }
  const page = info.pageUrl ?? '';
  void add(url, { ...from, referrer: page, page })
    .then((reply) => tell(noteFor(reply, url, nameOf(url), from)));
});
