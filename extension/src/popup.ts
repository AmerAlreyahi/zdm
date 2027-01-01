import { api, ask, hasAccess, hello, loadSettings, mark, saveSettings, t, ZDM_PAGE } from './api.ts';
import { collect, kindOf, type Link, matches, tidy } from './links.ts';
import { status } from './protocol.ts';
import { hostOf, isOff } from './rules.ts';
import { $, allowButton, again, el, translate } from './ui.ts';

const show = (id: string, on = true) => { $(id).hidden = !on; };
const box = (id: string) => $<HTMLInputElement>(id);

async function main(): Promise<void> {
  translate();
  const asked = Number(new URLSearchParams(location.search).get('tab'));
  if (asked) return links(asked);

  const [tab] = await api.tabs.query({ active: true, currentWindow: true });
  const host = hostOf(tab?.url ?? '');
  $('options').addEventListener('click', () => void api.runtime.openOptionsPage().then(() => window.close()));
  $('start').addEventListener('click', () => void (async () => {
    $<HTMLButtonElement>('start').disabled = true;
    await ask({ type: 'open', what: 'app' });
    $<HTMLButtonElement>('start').disabled = false;
    await paint(host);
  })());
  $('get').addEventListener('click', () => void api.tabs.create({ url: ZDM_PAGE }));
  allowButton('allow', () => void paint(host));
  box('send').addEventListener('change', () => void saveSettings({ enabled: box('send').checked }).then(() => paint(host)));
  box('site').addEventListener('change', () => void (async () => {
    const { off } = await loadSettings();
    await saveSettings({ off: box('site').checked ? off.filter((s) => !isOff(host, [s])) : [...off, host] });
    await paint(host);
  })());
  await paint(host);
  // ZDM may be installed or started while this is open.
  again(() => ($('panel').dataset.state === 'connected' ? undefined : paint(host)));
}

/** One thing at a time: get ZDM, allow it, start it. Then only the two switches are left. */
async function paint(host: string): Promise<void> {
  const [reply, access, { enabled, off }] = await Promise.all([hello(), hasAccess(), loadSettings()]);
  const zdm = status(reply);
  const state = zdm === 'not-installed' ? zdm : access ? zdm : 'access';
  const here = !isOff(host, off);
  const on = state === 'connected';
  if (on) void mark('');

  const panel = $('panel');
  panel.dataset.state = state;
  panel.classList.toggle('off', !enabled || !here);
  const [title, text] = {
    connected: ['connected', enabled ? (here ? 'goes' : 'staysHere') : 'stays'],
    access: ['accessTitle', 'accessText'],
    'not-running': ['notRunning', enabled ? 'notRunningText' : 'stays'],
    'not-installed': ['installTitle', 'installText'],
  }[state]!;
  $('title').textContent = t(title!);
  $('text').textContent = t(text!);
  show('start', state === 'not-running');
  show('get', state === 'not-installed');
  show('allow', state === 'access');
  show('safe', state === 'not-running' || state === 'not-installed');
  $('safeText').textContent = t(state === 'not-running' ? 'safeClosed' : 'safeMissing');

  show('switches', on);
  box('send').checked = enabled;
  $('sendText').textContent = t(enabled ? 'sendOn' : 'sendOff');
  show('siteRow', !!host);
  $('siteName').textContent = host;
  box('site').checked = here;
  box('site').disabled = !enabled;
  $('siteText').textContent = t(here ? 'siteOn' : 'siteOff');
}

/** All links of a page, from the right-click menu, in a window of its own. */
async function links(tabId: number): Promise<void> {
  let page = '';
  let all: Link[] = [];
  try {
    const [r] = await api.scripting.executeScript({ target: { tabId }, func: collect });
    page = r!.result!.page;
    all = tidy(r!.result!.links);
  } catch { /* a page the browser doesn't let extensions read */ }
  show('panel', false);
  show('links');

  const chosen = new Set<string>();
  let kind = 'all';
  const filter = $<HTMLInputElement>('filter');
  const shown = () => all.filter((l) => (kind === 'all' || kindOf(l.name) === kind) && matches(l.name, filter.value.trim()));
  const count = () => {
    $('count').textContent = t('linkCount', all.length, chosen.size);
    $('sendAll').textContent = t('sendMany', chosen.size);
    $<HTMLButtonElement>('sendAll').disabled = !chosen.size;
    const list = shown();
    $<HTMLInputElement>('every').checked = !!list.length && list.every((l) => chosen.has(l.url));
  };
  const draw = () => {
    $('list').replaceChildren(...shown().map((l) => {
      const box = el('input', 'ckb');
      box.type = 'checkbox';
      box.checked = chosen.has(l.url);
      box.addEventListener('change', () => { box.checked ? chosen.add(l.url) : chosen.delete(l.url); count(); });
      const name = el('span', 'name', l.name);
      name.dir = 'auto';
      const row = el('label', 'li');
      row.title = l.url;
      row.append(box, name);
      return row;
    }));
    show('none', !shown().length);
    count();
  };
  filter.addEventListener('input', draw);
  $('every').addEventListener('change', () => {
    for (const l of shown()) $<HTMLInputElement>('every').checked ? chosen.add(l.url) : chosen.delete(l.url);
    draw();
  });
  for (const b of document.querySelectorAll<HTMLButtonElement>('[data-kind]')) b.addEventListener('click', () => {
    kind = b.dataset.kind!;
    document.querySelector('[data-kind].on')?.classList.remove('on');
    b.classList.add('on');
    draw();
  });
  $('sendAll').addEventListener('click', () => void (async () => {
    const r = await ask({ type: 'addMany', links: all.filter((l) => chosen.has(l.url)), page });
    if (r.ok) window.close();
    else { $('problem').textContent = r.message || t('notTaken'); show('problem'); }
  })());
  draw();
}

void main();
