// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
//
// The chrome: one bar (mark, document title, theme, Save) over an empty
// <main id="m-main"> the views mount into.
//
// Built with DOM APIs and textContent throughout. The title comes from the
// file, and a mailbox is full of text other people wrote, so nothing
// document-derived is ever parsed as markup here.

import { currentFileName, canWriteInPlace } from '../../kernel/src/save.ts';
import { setTheme, themeChoice, THEME_CHOICES, type ThemeChoice } from '../../kernel/src/theme.ts';
import { t, locale, localeChoices, setLocale } from './i18n.ts';
import type { Store } from './store.ts';

export const APP_NAME = 'bentoo/mail';

export interface Chrome {
  /** the bar itself */
  bar: HTMLElement;
  /** the bar's right-hand group; views add their buttons before Save with `tools.prepend(...)` */
  tools: HTMLElement;
  /** the empty view area, `<main id="m-main">` */
  main: HTMLElement;
  /** a message that stays until dismissed; '' clears it */
  alert(text: string): void;
  /** repaint the document title (bar and window title) from the store */
  setTitle(): void;
  /** repaint the Save button (label, emphasis, tooltip) from the store's dirty flag */
  paintSave(): void;
  /** repaint the theme button */
  paintTheme(): void;
  dispose?(): void;
}

/** `<tag class=cls>` with text, never markup. */
export function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls = '', text = ''): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text) node.textContent = text;
  return node;
}

/** A bar button. */
export function button(cls: string, onClick: () => void): HTMLButtonElement {
  const b = el('button', `m-btn ${cls}`.trim());
  b.type = 'button';
  b.addEventListener('click', onClick);
  return b;
}

// A function, not a const object: built at import time the labels would freeze
// in whatever locale was current before the viewer's own was resolved.
const themeText = (c: ThemeChoice): string => ({ auto: t('Auto'), light: t('Light'), dark: t('Dark') })[c];

/**
 * Build the chrome into #app and keep it painted from the store. `save` is
 * the app's save action (main.ts owns it; the keyboard shortcut calls the same
 * one).
 */
export function mountChrome(store: Store, save: (forcePicker?: boolean) => void | Promise<void>): Chrome {
  const app = document.getElementById('app')!;

  const bar = el('header', 'm-bar');
  const mark = el('span', 'm-mark');
  mark.append('bentoo', el('span', '', '/'), 'mail');
  const title = el('span', 'm-title');
  const tools = el('div', 'm-tools');
  const themeBtn = button('m-theme', () => {
    const next = THEME_CHOICES[(THEME_CHOICES.indexOf(themeChoice()) + 1) % THEME_CHOICES.length];
    setTheme(next);
    paintTheme();
  });
  const saveBtn = button('m-save', () => void save());
  const language = el('select', 'm-btn m-language');
  language.setAttribute('aria-label', t('Language'));
  language.title = t('Language');
  for (const choice of localeChoices()) {
    const option = el('option', '', choice.label);
    option.value = choice.code;
    language.append(option);
  }
  language.value = locale();
  language.addEventListener('change', () => { setLocale(language.value); language.value = locale(); });
  tools.append(language, themeBtn, saveBtn);
  bar.append(mark, title, tools);

  const main = el('main', 'm-main');
  main.id = 'm-main';

  app.replaceChildren(bar, main);

  // Something the person must read: it stays until dismissed or put right.
  const alertBox = el('div', 'm-alert');
  alertBox.setAttribute('role', 'alert');
  alertBox.hidden = true;
  const alertText = el('span', 'm-alert-text');
  const dismiss = button('m-alert-x', () => { alertBox.hidden = true; placeAlert(); });
  dismiss.textContent = t('Dismiss');
  alertBox.append(alertText, dismiss);
  document.body.append(alertBox);
  /** Show a message, or clear it with ''. */
  function placeAlert() {
    // A fixed z-index cannot rise above a native modal. Keep write failures
    // inside its top-layer card so they remain visible and keyboard-reachable.
    const modal = !alertBox.hidden ? [...document.querySelectorAll('dialog.mv-overlay[open]')].at(-1)?.querySelector('.mv-dialog') : null;
    (modal ?? document.body).append(alertBox);
  }
  function alert(text: string) { alertText.textContent = text; alertBox.hidden = text === ''; placeAlert(); }
  addEventListener('bentoo-mail-overlays', placeAlert);

  function setTitle() {
    const name = store.doc.title || t('Untitled');
    title.textContent = name;
    document.title = `${store.dirty ? '• ' : ''}${name} — ${APP_NAME}`;
  }

  function paintSave() {
    const file = currentFileName();
    saveBtn.textContent = store.dirty ? t('Save') : t('Saved');
    saveBtn.classList.toggle('m-primary', store.dirty);
    saveBtn.title = file
      ? (store.dirty ? t('Save to {file}', { file }) : t('Saved to {file}', { file })) +
        (canWriteInPlace() ? '' : t(' (downloads a copy)'))
      : t('Save (⌘S)');
  }

  function paintTheme() {
    const mode = themeText(themeChoice());
    themeBtn.textContent = mode;
    themeBtn.title = t('Theme: {mode} — click to cycle auto/light/dark', { mode });
  }

  const unsubscribe = store.on(() => { setTitle(); paintSave(); });
  setTitle(); paintSave(); paintTheme();

  return { bar, tools, main, alert, setTitle, paintSave, paintTheme,
    dispose() { unsubscribe(); removeEventListener('bentoo-mail-overlays', placeAlert); alertBox.remove(); } };
}
