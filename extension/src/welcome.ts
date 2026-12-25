import { api, hasAccess, hello, loadSettings, t } from './api.ts';
import { status } from './protocol.ts';
import { $, allowButton, translate } from './ui.ts';

async function paint(): Promise<void> {
  const state = status(await hello());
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
$('options').addEventListener('click', () => void api.runtime.openOptionsPage());
void paint();
