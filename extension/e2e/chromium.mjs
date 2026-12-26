// The built extension in Chromium with the fake bridge. Needs `npm run build` and, not saved in package.json,
// `npm i --no-save playwright-core@1.66.1`. CHROMIUM=path to a Chromium or Chrome for Testing binary.
import assert from 'node:assert/strict';
import { cpSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';
import { BIG, host, site } from './fake.mjs';

const here = fileURLToPath(new URL('.', import.meta.url));
const shots = join(here, 'shots');
mkdirSync(shots, { recursive: true });
const tmp = mkdtempSync(join(tmpdir(), 'zdm-e2e-'));
const web = await site();
const bridge = host(join(tmp, 'bridge'));
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const ok = (name) => console.log(`ok  ${name}`);

async function until(f, what, ms = 15000) {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(100)) {
    const v = await f();
    if (v) return v;
  }
  throw new Error(`timed out: ${what}`);
}

// A permission prompt can't be pressed by a script, so the "allowed" build has the access as required.
function build(granted) {
  const out = join(tmp, granted ? 'granted' : 'plain');
  cpSync(join(here, '../dist/chrome'), out, { recursive: true });
  if (granted) {
    const m = JSON.parse(readFileSync(join(out, 'manifest.json'), 'utf8'));
    m.permissions.push(...m.optional_permissions);
    m.host_permissions = m.optional_host_permissions;
    delete m.optional_permissions;
    delete m.optional_host_permissions;
    writeFileSync(join(out, 'manifest.json'), JSON.stringify(m));
  }
  return out;
}

async function browser(name, ext, { lang, installed = true } = {}) {
  const profile = join(tmp, name), files = join(tmp, `${name}-files`);
  mkdirSync(join(profile, 'Default'), { recursive: true });
  mkdirSync(files);
  writeFileSync(join(profile, 'Default/Preferences'), JSON.stringify({
    download: { default_directory: files, prompt_for_download: false }, safebrowsing: { enabled: false },
  }));
  const context = await chromium.launchPersistentContext(profile, {
    ...(process.env.CHROMIUM ? { executablePath: process.env.CHROMIUM } : { channel: 'chromium' }),
    args: [`--disable-extensions-except=${ext}`, `--load-extension=${ext}`, ...(lang ? [`--lang=${lang}`] : [])],
    ...(lang ? { env: { ...process.env, LANGUAGE: lang }, locale: lang } : {}),
    viewport: { width: 1100, height: 760 },
  });
  const worker = context.serviceWorkers()[0] ?? await context.waitForEvent('serviceworker');
  const id = new URL(worker.url()).host;
  if (installed) {
    mkdirSync(join(profile, 'NativeMessagingHosts'), { recursive: true });
    writeFileSync(join(profile, 'NativeMessagingHosts/io.github.ameralreyahi.zdm.json'), JSON.stringify({
      name: 'io.github.ameralreyahi.zdm', description: 'test', path: bridge.bin, type: 'stdio',
      allowed_origins: [`chrome-extension://${id}/`],
    }));
  }
  const page = await context.newPage();
  // Playwright takes downloads over for itself; give them back to the browser, so the extension sees them.
  await (await context.newCDPSession(page)).send('Browser.setDownloadBehavior', { behavior: 'default' });
  const sw = () => context.serviceWorkers()[0];
  const own = async (path, o = {}) => {
    const p = await context.newPage();
    await p.emulateMedia({ colorScheme: o.scheme ?? 'dark' });
    await p.setViewportSize({ width: o.width ?? 380, height: o.height ?? 600 });
    // Opened as a tab, the popup would see itself as the current tab: show it the website instead.
    if (o.over) await p.addInitScript((over) => { chrome.tabs.query = async () => [over]; }, o.over);
    await p.goto(`chrome-extension://${id}/${path}`);
    await p.evaluate(() => document.fonts.ready);
    return p;
  };
  return {
    context, page, id, own, sw, files: () => readdirSync(files), clear: () => { for (const f of readdirSync(files)) rmSync(join(files, f)); },
  };
}

const arrived = async (b, name, what) => { await until(() => b.files().includes(name), what); await sleep(300); };
const adds = (log) => log.filter((m) => m.type === 'add');

async function shoot(b, path, file, o = {}) {
  for (const scheme of ['dark', 'light']) {
    const p = await b.own(path, { ...o, scheme });
    await sleep(600);
    await p.screenshot({ path: join(shots, `${file}-${scheme === 'dark' ? 'iris' : 'mist'}.png`) });
    await p.close();
  }
}

const errors = [];
// --- the built extension as it installs: no access yet
{
  const b = await browser('plain', build(false));
  await b.page.goto(web.url);
  await b.page.click('#big');
  await arrived(b, 'big.zip', 'download without access');
  assert.equal(adds(bridge.take()).length, 0);
  ok('without the permission nothing is caught and the browser finishes');
  const tab = await b.sw().evaluate(async () => (await chrome.tabs.query({})).at(-1));
  const p = await b.own('popup.html', { over: { id: tab.id, url: web.url } });
  await p.locator('#access').waitFor({ state: 'visible' });
  await p.close();
  await shoot(b, 'popup.html', 'popup-access', { over: { id: tab.id, url: web.url } });

  // The real button, then the form rule on access that was given while the extension ran.
  // A script can't press the browser's question. Noting the sites as wanted first makes this Chromium say yes by itself.
  const manage = await b.context.newPage();
  await manage.goto('chrome://extensions');
  await manage.evaluate((id) => chrome.developerPrivate.addHostPermission(id, '<all_urls>'), b.id);
  await manage.close();
  const o = await b.own('options.html', { width: 1100, height: 900 });
  await o.locator('#allow').click();
  await o.locator('#access').waitFor({ state: 'hidden' });
  await o.close();
  b.clear();
  await b.page.goto(web.url);
  await b.page.click('#form');
  await arrived(b, 'export.zip', 'form after allowing');
  assert.equal(adds(bridge.take()).length, 0);
  b.clear();
  await b.page.goto(web.url);
  await b.page.click('#big');
  assert.equal((await until(() => adds(bridge.take())[0], 'add after allowing')).cookies, 'session=abc');
  ok('Z-13.11 after the Allow button: forms are still left alone and downloads are caught');
  await b.context.close();
}

// --- allowed
const granted = build(true);
{
  const b = await browser('main', granted);
  b.context.on('page', (p) => p.on('pageerror', (e) => errors.push(e.message)));
  const welcome = await until(() => b.context.pages().find((p) => p.url().endsWith('welcome.html')), 'welcome page');
  await welcome.close();
  await b.page.goto(web.url);
  bridge.take();
  const inList = () => b.sw().evaluate(async () => (await chrome.downloads.search({})).map((d) => `${d.filename.split('/').pop()}:${d.state}`));
  const reset = async () => { await b.sw().evaluate(() => chrome.downloads.erase({})); b.clear(); bridge.take(); };

  const noteWindow = b.context.waitForEvent('page', (p) => p.url().includes('caught.html'));
  await b.page.click('#big');
  const note = await noteWindow;
  await note.locator('#name', { hasText: 'big.zip' }).waitFor();
  const [sent] = adds(bridge.take());
  assert.equal(sent.v, 1);
  assert.equal(sent.url, `${web.url}/f/big.zip`);
  assert.equal(sent.name, 'big.zip');
  assert.equal(sent.size, BIG);
  assert.equal(sent.cookies, 'session=abc');
  assert.equal(sent.referrer, `${web.url}/`);
  assert.ok(sent.userAgent);
  await sleep(500);
  assert.deepEqual(await inList(), []);
  assert.deepEqual(b.files(), []);
  ok('Z-13.1 caught: ZDM got address, name, size, referrer and sign-in; the browser download is gone');

  await note.locator('#browser').click();
  await arrived(b, 'big.zip', 'use the browser');
  assert.equal(adds(bridge.take()).length, 0);
  ok('Z-13.8 "Use the browser" downloads it again in the browser, and it is not caught again');
  await reset();

  bridge.mode('refuse');
  await b.page.click('#big');
  await arrived(b, 'big.zip', 'refused');
  assert.equal(adds(bridge.take()).length, 1);
  assert.equal(readFileSync(join(tmp, 'main-files/big.zip')).length, BIG);
  ok('Z-13.1 refused: the browser finishes the whole file itself');
  await reset();

  bridge.mode('silent');
  const began = Date.now();
  await b.page.click('#big');
  await arrived(b, 'big.zip', 'silent');
  assert.ok(Date.now() - began >= 4800, 'waited for the answer');
  assert.equal(readFileSync(join(tmp, 'main-files/big.zip')).length, BIG);
  ok(`Z-13.1 no answer: the browser finishes after ${((Date.now() - began) / 1000).toFixed(1)} s`);
  await reset();

  await b.page.click('#big');
  await sleep(1000);
  const cdp = await b.context.newCDPSession(b.page);
  await cdp.send('ServiceWorker.enable');
  const stopped = Date.now();
  await cdp.send('ServiceWorker.stopAllWorkers');
  await arrived(b, 'big.zip', 'worker stopped while asking');
  // Sooner than the 5 s wait, so it was the stop and not the timeout that let the browser go on.
  assert.ok(Date.now() - stopped < 3000, `took ${Date.now() - stopped} ms`);
  assert.equal(readFileSync(join(tmp, 'main-files/big.zip')).length, BIG);
  ok('Z-11.2 worker stopped while asking: the browser finishes the file');
  bridge.mode('ok');
  // any event wakes the worker again
  const wake = await b.own('options.html', { width: 1100, height: 900 });
  await wake.close();
  await reset();

  await b.page.goto(web.url);
  await b.page.click('#form');
  await arrived(b, 'export.zip', 'form');
  assert.equal(adds(bridge.take()).length, 0);
  assert.ok(web.posts.includes('/export'));
  ok('Z-13.2 a form download is left to the browser');
  await reset();

  await b.page.goto(web.url);
  await b.page.click('#small');
  await arrived(b, 'small.zip', 'small');
  assert.equal(adds(bridge.take()).length, 0);
  ok('Z-13.2 a file under 5 MB is left to the browser');
  await reset();

  const tab = await b.sw().evaluate(async (u) => (await chrome.tabs.query({})).find((t) => t.url?.startsWith(u)), web.url);
  const over = { id: tab.id, url: tab.url };
  await shoot(b, 'popup.html', 'popup-connected', { over });
  let pop = await b.own('popup.html', { over });
  await pop.locator('#catch').click();
  await pop.locator('#nothing').waitFor({ state: 'visible' });
  await pop.close();
  await shoot(b, 'popup.html', 'popup-site-off', { over, height: 340 });
  await b.page.click('#big');
  await arrived(b, 'big.zip', 'site off');
  assert.equal(adds(bridge.take()).length, 0);
  ok('Z-13.6 switched off for the site: the browser keeps it');
  pop = await b.own('popup.html', { over });
  await pop.locator('#catch').click();
  await pop.close();
  await reset();

  await b.sw().evaluate(async ([u, t]) => {
    chrome.contextMenus.onClicked.dispatch({ menuItemId: 'one', linkUrl: `${u}/f/clip.mp4`, pageUrl: `${u}/` }, t);
  }, [web.url, tab]);
  const menuAdd = await until(() => adds(bridge.take())[0], 'menu add');
  assert.equal(menuAdd.url, `${web.url}/f/clip.mp4`);
  assert.equal(menuAdd.page, `${web.url}/`);
  assert.equal(menuAdd.cookies, 'session=abc');
  ok('Z-13.8 "Download with ZDM" sends the link with its sign-in (handler called from the test, not the real menu)');

  await b.sw().evaluate(async ([u, t]) => {
    chrome.contextMenus.onClicked.dispatch({ menuItemId: 'choose', linkUrl: `${u}/f/clip.mp4`, pageUrl: `${u}/` }, t);
  }, [web.url, tab]);
  const chosen = await until(() => bridge.take().find((m) => m.type === 'choose'), 'menu choose');
  assert.deepEqual([chosen.url, 'cookies' in chosen], [`${web.url}/f/clip.mp4`, false]);
  ok('Z-36 "Download with ZDM to…" sends only the link (handler called from the test, not the real menu)');

  const list = await b.own(`popup.html?tab=${tab.id}`);
  await list.locator('#list .li').first().waitFor();
  await list.locator('#filter').fill('frame-*.tif');
  await list.locator('#every').check();
  assert.equal(await list.locator('#list .li').count(), 2);
  assert.match(await list.locator('#count').textContent(), /links, 2 chosen/);
  await list.screenshot({ path: join(shots, 'popup-links-iris.png') });
  await list.emulateMedia({ colorScheme: 'light' });
  await list.screenshot({ path: join(shots, 'popup-links-mist.png') });
  const closed = list.waitForEvent('close');
  await list.locator('#send').click();
  await closed;
  const many = bridge.take().find((m) => m.type === 'addMany');
  assert.deepEqual(many.links.map((l) => l.name), ['frame-01.tif', 'frame-02.tif']);
  assert.equal(many.links[0].cookies, undefined);
  ok('Z-13.7 the link list reads the page, filters and sends the chosen ones');

  bridge.mode('notrunning');
  await shoot(b, 'popup.html', 'popup-not-running', { over, height: 400 });
  await reset();
  await b.page.click('#big');
  await arrived(b, 'big.zip', 'not running');
  ok('Z-13.5 ZDM not running: popup says so and the browser keeps downloading');
  bridge.mode('ok');

  await shoot(b, 'options.html', 'options', { width: 1100, height: 900 });
  await shoot(b, 'welcome.html', 'welcome', { width: 1100, height: 680 });
  const opts = await b.own('options.html', { width: 1100, height: 900 });
  await opts.locator('#site').fill('https://Mail.example.com/x');
  await opts.locator('#addSite .btn').click();
  await opts.locator('#sites', { hasText: 'mail.example.com' }).waitFor();
  await opts.screenshot({ path: join(shots, 'options-site-added.png') });
  await opts.close();

  bridge.mode('ok');
  for (const scheme of ['dark', 'light']) {
    await b.sw().evaluate(() => chrome.storage.session.set({ 'note:x': { ok: true, name: 'earth-frames.zip', size: 640e6, url: 'https://example.com/f', download: 1 } }));
    const n = await b.own('caught.html?k=note:x', { width: 520, height: 150, scheme });
    await n.locator('#name', { hasText: 'earth' }).waitFor();
    await n.screenshot({ path: join(shots, `caught-${scheme === 'dark' ? 'iris' : 'mist'}.png`) });
    await n.close();
  }
  await b.context.close();
}

// --- ZDM not installed
{
  const b = await browser('bare', granted, { installed: false });
  await b.page.goto(web.url);
  await b.page.click('#big');
  await arrived(b, 'big.zip', 'not installed');
  await shoot(b, 'popup.html', 'popup-not-installed', { height: 400 });
  const p = await b.own('popup.html');
  await p.locator('#not-installed').waitFor({ state: 'visible' });
  ok('Z-13.5 not installed: popup offers the link and the browser keeps downloading');
  await b.context.close();
}

// --- Arabic
{
  const b = await browser('arabic', granted, { lang: 'ar' });
  await b.page.goto(web.url);
  const tab = await b.sw().evaluate(async (u) => (await chrome.tabs.query({})).find((t) => t.url?.startsWith(u)), web.url);
  const p = await b.own('popup.html', { over: { id: tab.id, url: tab.url } });
  await sleep(600);
  assert.equal(await p.evaluate(() => document.documentElement.dir), 'rtl');
  await p.screenshot({ path: join(shots, 'popup-connected-arabic.png') });
  const l = await b.own(`popup.html?tab=${tab.id}`);
  await l.locator('#list .li').first().waitFor();
  await l.screenshot({ path: join(shots, 'popup-links-arabic.png') });
  const o = await b.own('options.html', { width: 1100, height: 900 });
  await sleep(600);
  await o.screenshot({ path: join(shots, 'options-arabic.png') });
  ok('Z-13.9 Arabic is right to left');
  await b.context.close();
}

web.server.close();
rmSync(tmp, { recursive: true, force: true });
assert.deepEqual(errors, []);
console.log(`pictures in ${shots}`);
