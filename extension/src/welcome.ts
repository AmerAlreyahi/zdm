import { api, hasAccess, hello, loadSettings, t, ZDM_PAGE } from './api.ts';
import { status } from './protocol.ts';
import { $, again, allowButton, translate } from './ui.ts';

let state = '';
async function paint(): Promise<void> {
  state = status(await hello());
  const access = await hasAccess();
  $('access').hidden = access;
  $('title').textContent = t(state === 'connected' && access ? 'welcomeReady' : 'welcomeAlmost');
  $('line').textContent = state === 'connected'
    ? t(access ? 'welcomeAnswered' : 'welcomeAllow', (await loadSettings()).minMB)
    : t(state === 'not-running' ? 'welcomeNotRunning' : 'welcomeNotFound');
  $('get').hidden = state !== 'not-installed';
}

translate();
document.title = t('extName');
allowButton('allow', () => void paint());
$('get').addEventListener('click', () => void api.tabs.create({ url: ZDM_PAGE }));
$('options').addEventListener('click', () => void api.runtime.openOptionsPage());
void paint();
// ZDM may be installed or started while this is open.
again(() => (state === 'connected' ? undefined : void paint()));
