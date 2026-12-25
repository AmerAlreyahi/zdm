import { api, ask, hasAccess, hello, loadSettings, saveSettings, t, ZDM_PAGE } from './api.ts';
import { collect, kindOf, type Link, matches, tidy } from './links.ts';
import { status } from './protocol.ts';
import { hostOf, isOff } from './rules.ts';
import { $, allowButton, el, translate } from './ui.ts';

const show = (id: string, on = true) => { $(id).hidden = !on; };
const PILL = { connected: 'good', 'not-running': 'warn', 'not-installed': 'bad' } as const;
const WORD = { connected: 'connected', 'not-running': 'notRunning', 'not-installed': 'notFound' } as const;

async function main(): Promise<void> {
  translate();
  $('options').addEventListener('click', () => void api.runtime.openOptionsPage());
  const asked = Number(new URLSearchParams(location.search).get('tab'));
  if (asked) return links(asked, false);

  const state = status(await hello());
  const pill = $('state');
  pill.className = `st ${PILL[state]}`;
  $('stateText').textContent = t(WORD[state]);
  pill.hidden = false;
  if (state !== 'connected') {
    show(state);
    $('start').addEventListener('click', () => void ask({ type: 'open', what: 'app' }).then((r) => { if (r.ok) location.reload(); }));
    $('get').addEventListener('click', () => void api.tabs.create({ url: ZDM_PAGE }));
    return;
  }
  show('connected');
  $('open').addEventListener('click', () => void ask({ type: 'open', what: 'app' }).then(() => window.close()));
  show('access', !(await hasAccess()));
  allowButton('allow', () => show('access', false));

  const [tab] = await api.tabs.query({ active: true, currentWindow: true });
  $('all').addEventListener('click', () => void links(tab!.id!, true));
  const host = hostOf(tab?.url ?? '');
  show('all', !!host);
  if (!host) return;
  const toggle = $<HTMLInputElement>('catch');
  const paint = () => {
    $('siteTitle').textContent = t(toggle.checked ? 'catchHere' : 'leftToBrowser');
    show('nothing', !toggle.checked);
  };
  $('siteName').textContent = host;
  toggle.checked = !isOff(host, (await loadSettings()).off);
  paint();
  show('site');
  toggle.addEventListener('change', () => void (async () => {
    const { off } = await loadSettings();
    await saveSettings({ off: toggle.checked ? off.filter((s) => !isOff(host, [s])) : [...off, host] });
    paint();
  })());
}

async function links(tabId: number, back: boolean): Promise<void> {
  let page = '';
  let all: Link[] = [];
  try {
    const [r] = await api.scripting.executeScript({ target: { tabId }, func: collect });
    page = r!.result!.page;
    all = tidy(r!.result!.links);
  } catch { /* a page the browser doesn't let extensions read */ }
  for (const id of ['connected', 'state', 'head']) show(id, false);
  show('links');
  show('back', back);
  $('back').addEventListener('click', () => location.reload());

  const chosen = new Set<string>();
  let kind = 'all';
  const filter = $<HTMLInputElement>('filter');
  const shown = () => all.filter((l) => (kind === 'all' || kindOf(l.name) === kind) && matches(l.name, filter.value.trim()));
  const count = () => {
    $('count').textContent = t('linkCount', all.length, chosen.size);
    $('send').textContent = t('sendMany', chosen.size);
    $<HTMLButtonElement>('send').disabled = !chosen.size;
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
  $('send').addEventListener('click', () => void (async () => {
    const r = await ask({ type: 'addMany', links: all.filter((l) => chosen.has(l.url)), page });
    if (r.ok) window.close();
    else { $('problem').textContent = r.message || t('notTaken'); show('problem'); }
  })());
  draw();
}

void main();
