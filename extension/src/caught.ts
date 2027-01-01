// After a right-click, when ZDM didn't take it: why, and the way back to the browser.
import { api, t } from './api.ts';
import type { Note } from './background.ts';
import { $, translate } from './ui.ts';

async function main(): Promise<void> {
  translate();
  document.title = t('extName');
  const k = new URLSearchParams(location.search).get('k') ?? '';
  const note = (await api.storage.session.get(k))[k] as Note | undefined;
  if (!note) return window.close();
  await api.storage.session.remove(k);
  $('name').textContent = note.message || note.name;

  // It must stay as private as it began. Firefox can be told so; Chrome can't, so the way back isn't offered there.
  const firefox = !api.downloads.onDeterminingFilename;
  $('useBrowser').hidden = note.private && !firefox;
  const kept = firefox ? { incognito: note.private, ...(note.storeId ? { cookieStoreId: note.storeId } : {}) } : {};
  $('useBrowser').addEventListener('click', () => void api.downloads.download({ url: note.url, ...kept }).then(() => window.close()));
}

void main();
