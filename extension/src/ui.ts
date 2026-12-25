// Page helpers. Text from pages and from ZDM is only ever set as text.
import { ACCESS, api, t } from './api.ts';

export const $ = <T extends HTMLElement = HTMLElement>(id: string): T => document.getElementById(id) as T;

export function translate(): void {
  const root = document.documentElement;
  root.dir = api.i18n.getMessage('@@bidi_dir') || 'ltr';
  root.lang = api.i18n.getUILanguage();
  for (const e of document.querySelectorAll<HTMLElement>('[data-i18n]')) e.textContent = t(e.dataset.i18n!);
  for (const e of document.querySelectorAll<HTMLElement>('[data-i18n-label]')) e.setAttribute('aria-label', t(e.dataset.i18nLabel!));
  for (const e of document.querySelectorAll<HTMLInputElement>('[data-i18n-ph]')) e.placeholder = t(e.dataset.i18nPh!);
}

export function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls = '', text = ''): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  e.className = cls;
  e.textContent = text;
  return e;
}

export function sizeText(bytes: number): string {
  const [n, unit] = bytes >= 1e9 ? [bytes / 1e9, t('unitGB')] : bytes >= 1e6 ? [bytes / 1e6, t('unitMB')] : [bytes / 1e3, t('unitKB')];
  return `${n >= 10 ? Math.round(n) : Math.round(n * 10) / 10} ${unit}`;
}

/** A button that asks the browser for the access catching needs. Must be asked straight from the click. */
export function allowButton(id: string, done: () => void): void {
  $(id).addEventListener('click', () => void api.permissions.request(ACCESS).then((ok) => { if (ok) done(); }));
}
