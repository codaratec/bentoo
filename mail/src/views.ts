// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The Bento authors
//
// The view switch: Mail | Calendar in the bar, one container each under it.
// Which one is open is viewer state (localStorage, keyed by docId), never in
// the file.

import { el, button } from './chrome.ts';
import { t } from './i18n.ts';
import type { AppContext, View, ViewName } from './ctx.ts';
import type { Store } from './store.ts';
import type { Chrome } from './chrome.ts';
import { mountMailView } from './mailview.ts';
import { mountCalendarView } from './calview.ts';
import { overlayOpen as mailOverlayOpen } from './mail-ui.ts';
import { overlayOpen as calendarOverlayOpen } from './cal-ui.ts';

const NAMES: ViewName[] = ['mail', 'calendar'];

const mem = {
  get(k: string): string | null { try { return localStorage.getItem(k); } catch { return null; } },
  set(k: string, v: string) { try { localStorage.setItem(k, v); } catch { /* private mode */ } },
};

export function viewerTz(): string {
  const chosen = mem.get('bento-mail-tz');
  if (chosen) { try { new Intl.DateTimeFormat('en', { timeZone: chosen }); return chosen; } catch { /* fall through */ } }
  return Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
}

export function mountViews(store: Store, chrome: Chrome, snapshot?: unknown): AppContext {
  const key = `bento-mail-view-${store.doc.docId}`;
  const boxes = {} as Record<ViewName, HTMLElement>;
  const tabs = {} as Record<ViewName, HTMLButtonElement>;
  const views = {} as Record<ViewName, View>;
  let current: ViewName = mem.get(key) === 'calendar' ? 'calendar' : 'mail';

  const toastBox = el('div', 'm-toast');
  toastBox.setAttribute('role', 'status');
  toastBox.hidden = true;
  let toastTimer = 0;

  const ctx: AppContext = {
    store, chrome, viewerTz,
    canRepaint: () => !mailOverlayOpen() && !calendarOverlayOpen() && NAMES.every(n => views[n].canRepaint?.() !== false),
    snapshot: () => Object.fromEntries(NAMES.map(n => [n, views[n].snapshot?.()])),
    dispose() {
      NAMES.forEach(n => views[n].dispose?.());
      removeEventListener('keydown', onKey);
      clearTimeout(toastTimer);
      toastBox.remove();
    },
    toast(text) {
      toastBox.textContent = text;
      toastBox.hidden = false;
      clearTimeout(toastTimer);
      toastTimer = window.setTimeout(() => { toastBox.hidden = true; }, 4000);
    },
    show(view) {
      current = view;
      mem.set(key, view);
      for (const n of NAMES) {
        boxes[n].hidden = n !== view;
        tabs[n].setAttribute('aria-pressed', String(n === view));
      }
      views[view].shown?.();
    },
  };

  const seg = el('div', 'm-seg');
  seg.setAttribute('role', 'group');
  const label = (n: ViewName) => (n === 'mail' ? t('Mail') : t('Calendar'));
  for (const n of NAMES) {
    const b = button('m-segbtn', () => ctx.show(n));
    b.textContent = label(n);
    b.dataset.view = n;
    tabs[n] = b;
    seg.append(b);
    const box = el('section', `m-view m-view-${n}`);
    boxes[n] = box;
    chrome.main.append(box);
  }
  chrome.bar.insertBefore(seg, chrome.tools);
  document.body.append(toastBox);

  views.mail = mountMailView(boxes.mail, ctx);
  views.calendar = mountCalendarView(boxes.calendar, ctx);
  if (snapshot && typeof snapshot === 'object') {
    for (const n of NAMES) views[n].restore?.((snapshot as Record<string, unknown>)[n]);
  }

  function onKey(e: KeyboardEvent) {
    const target = e.target as HTMLElement | null;
    const typing = !!target && (target.isContentEditable || /^(?:INPUT|TEXTAREA|SELECT)$/.test(target.tagName));
    if ((e.metaKey || e.ctrlKey) && !e.altKey && e.key.toLowerCase() === 'z' && !typing) {
      e.preventDefault();
      if (e.shiftKey) store.redo(); else store.undo();
      return;
    }
    if (typing || e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.key === '1') { ctx.show('mail'); e.preventDefault(); return; }
    if (e.key === '2') { ctx.show('calendar'); e.preventDefault(); return; }
    if (views[current].key?.(e)) e.preventDefault();
  }
  addEventListener('keydown', onKey);

  ctx.show(current);
  return ctx;
}
