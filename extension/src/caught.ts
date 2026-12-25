import { api, ask, t } from './api.ts';
import type { Note } from './background.ts';
import { $, sizeText, translate } from './ui.ts';

async function main(): Promise<void> {
  translate();
  document.title = t('extName');
  const k = new URLSearchParams(location.search).get('k') ?? '';
  const note = (await api.storage.session.get(k))[k] as Note | undefined;
  if (!note) return window.close();
  await api.storage.session.remove(k);

  $('title').textContent = t(note.ok ? 'zdmHasIt' : 'notTaken');
  const size = note.size ? sizeText(note.size) : '';
  $('name').textContent = note.ok ? [note.name, size].filter(Boolean).join(', ') : note.message || note.name;
  $('open').hidden = !note.ok;
  // ZDM keeps its copy: the protocol has no way to take it back. Our own downloads are never caught.
  // It must stay as private as it began. Firefox can be told so; Chrome can't, so the way back isn't offered there.
  const firefox = !api.downloads.onDeterminingFilename;
  $('browser').hidden = !!note.private && !firefox;
  const kept = firefox ? { incognito: !!note.private, ...(note.storeId ? { cookieStoreId: note.storeId } : {}) } : {};
  $('browser').addEventListener('click', () => void api.downloads.download({ url: note.url, ...kept }).then(() => window.close()));
  $('open').addEventListener('click', () => void ask({
    type: 'open', what: 'download', ...(note.download === undefined ? {} : { download: note.download }),
  }).then(() => window.close()));

  // Goes away by itself, unless the person is on it.
  let timer = setTimeout(() => window.close(), 8000);
  document.addEventListener('pointerenter', () => clearTimeout(timer), true);
  document.addEventListener('keydown', () => clearTimeout(timer));
  document.addEventListener('mouseleave', () => { timer = setTimeout(() => window.close(), 8000); });
}

void main();
