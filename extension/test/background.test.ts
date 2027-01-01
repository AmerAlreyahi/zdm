// The worker itself, with a stand-in for the browser.
import assert from 'node:assert/strict';
import { beforeEach, test } from 'node:test';

type Any = any;
const event = () => {
  const all: ((...a: Any[]) => unknown)[] = [];
  return { addListener: (f: Any) => void all.push(f), removeListener: () => {}, fire: (...a: Any[]) => all.forEach((f) => f(...a)) };
};
const kept: Record<string, Any> = {};
const windows: string[] = [], cancelled: number[] = [];
let badge = '';
let answer: (m: Any) => Any;
const on = { name: event(), menu: event() };
const store = (o: Record<string, Any>) => ({
  get: async (k: Any) => (typeof k === 'string' ? { [k]: o[k] } : { ...k, ...o }),
  set: async (x: Any) => void Object.assign(o, x),
  remove: async (k: string) => void delete o[k],
});
(globalThis as Any).chrome = {
  action: { setBadgeText: async (b: Any) => { badge = b.text; }, setBadgeBackgroundColor: async () => {} },
  contextMenus: { onClicked: on.menu, create: () => {}, removeAll: async () => {} },
  cookies: { getAll: async () => [] },
  downloads: {
    onDeterminingFilename: on.name, cancel: async (id: number) => void cancelled.push(id),
    search: async () => [{ state: 'interrupted' }], erase: async () => [],
  },
  i18n: { getMessage: (k: string) => k },
  permissions: { onAdded: event(), contains: async () => true },
  runtime: { id: 'zdm', onInstalled: event(), onStartup: event(), getManifest: () => ({ version: '1' }), sendNativeMessage: async (_: string, m: Any) => answer(m) },
  storage: { local: store({}), session: store(kept) },
  webRequest: { onBeforeRequest: event() },
  windows: { create: async (w: Any) => void windows.push(w.url) },
};
(globalThis as Any).location = new URL('chrome-extension://zdm/');
await import('../src/background.ts');

const yes = (m: Any) => ({ v: 1, id: m.id, ok: true, download: 7 });
const no = (reason: string) => (m: Any) => ({ v: 1, id: m.id, ok: false, reason, message: 'No room on the disk.' });
const missing = () => { throw new Error('Specified native messaging host not found.'); };
const file = 'https://files.example/big.zip';
const download = () => new Promise<void>((done) => on.name.fire({
  id: 3, url: file, finalUrl: file, filename: 'big.zip', totalBytes: 8e6, fileSize: 8e6, state: 'in_progress',
  incognito: false, referrer: '', startTime: new Date().toISOString(),
}, done));
const rightClick = async (menuItemId: string) => {
  on.menu.fire({ menuItemId, linkUrl: file, pageUrl: 'https://files.example/' }, { id: 1, incognito: false });
  await new Promise((done) => setTimeout(done, 20));
};
beforeEach(() => { windows.length = cancelled.length = 0; badge = ''; });

test('Z-13.8 a caught download goes to ZDM with no window', async () => {
  answer = yes;
  await download();
  assert.deepEqual([cancelled, windows, badge], [[3], [], '']);
});

test('Z-13.8 a download ZDM did not take stays in the browser with no window', async () => {
  for (const [reason, mark] of [['refuse', ''], ['not-running', '!']] as const) {
    answer = no(reason);
    await download();
    assert.deepEqual([cancelled, windows, badge], [[], [], mark], reason);
  }
});

test('Z-13.5 the icon is marked until ZDM is reached', async () => {
  answer = missing;
  await download();
  assert.equal(badge, '!');
  answer = yes;
  await download();
  assert.equal(badge, '');
});

test('Z-13.8 a right-click opens a window only when ZDM did not take it', async () => {
  for (const item of ['one', 'choose']) {
    windows.length = 0;
    answer = yes;
    await rightClick(item);
    assert.equal(windows.length, 0, item);
    for (const [say, message] of [[no('refuse'), 'No room on the disk.'], [no('not-running'), 'notRunning'], [missing, 'welcomeNotFound']] as const) {
      windows.length = 0;
      answer = say;
      await rightClick(item);
      assert.equal(windows.length, 1, item);
      const note: Any = kept[new URLSearchParams(windows[0]!.split('?')[1]).get('k')!];
      assert.deepEqual([note.name, note.url, note.message], ['big.zip', file, message]);
    }
  }
});
