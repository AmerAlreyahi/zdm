import { api, hasAccess, hello, loadSettings, saveSettings, t } from './api.ts';
import { status } from './protocol.ts';
import { normalizeSite } from './rules.ts';
import { $, allowButton, el, translate } from './ui.ts';

const box = (id: string) => $<HTMLInputElement>(id);

async function sites(): Promise<void> {
  const { off } = await loadSettings();
  $('sites').replaceChildren(...off.map((s) => {
    const remove = el('button', 'btn q ic', '✕');
    remove.type = 'button';
    remove.setAttribute('aria-label', t('removeSite', s));
    remove.addEventListener('click', () => void (async () => {
      await saveSettings({ off: (await loadSettings()).off.filter((x) => x !== s) });
      await sites();
    })());
    const row = el('div', 'li set');
    const name = el('span', 'x', s);
    name.dir = 'ltr';
    row.append(name, remove);
    return row;
  }));
}

async function main(): Promise<void> {
  translate();
  document.title = t('optionsTitle');
  void hello().then((r) => {
    const state = status(r);
    $('state').className = `st ${state === 'connected' ? 'good' : state === 'not-running' ? 'warn' : 'bad'}`;
    $('state').textContent = r.ok ? t('connectedTo', r.app ?? '') : t(state === 'not-running' ? 'notRunning' : 'notFound');
  });

  const s = await loadSettings();
  box('enabled').checked = s.enabled;
  box('enabled').addEventListener('change', () => void saveSettings({ enabled: box('enabled').checked }));
  box('min').value = String(s.minMB);
  box('min').addEventListener('change', () => {
    const n = box('min').valueAsNumber;
    if (n >= 0 && n <= 1e6) void saveSettings({ minMB: n });
    else box('min').value = String(s.minMB);
  });

  const access = async () => {
    $('access').hidden = await hasAccess();
    box('cookies').checked = (await loadSettings()).cookies && (await api.permissions.contains({ permissions: ['cookies'] }));
  };
  await access();
  allowButton('allow', () => void access());
  box('cookies').addEventListener('change', () => {
    const on = box('cookies').checked;
    // The request must come straight from the click.
    void (on ? api.permissions.request({ permissions: ['cookies'] }) : Promise.resolve(false))
      .then((ok) => saveSettings({ cookies: on && ok })).then(access);
  });

  const allowed = await api.extension.isAllowedIncognitoAccess();
  box('incognito').disabled = !allowed;
  box('incognito').checked = allowed && s.incognito;
  box('incognito').addEventListener('change', () => void saveSettings({ incognito: box('incognito').checked }));

  $<HTMLFormElement>('addSite').addEventListener('submit', (e) => {
    e.preventDefault();
    const site = normalizeSite(box('site').value);
    box('site').setAttribute('aria-invalid', String(!site));
    if (!site) return;
    void (async () => {
      const { off } = await loadSettings();
      if (!off.includes(site)) await saveSettings({ off: [...off, site] });
      box('site').value = '';
      await sites();
    })();
  });
  await sites();
}

void main();
