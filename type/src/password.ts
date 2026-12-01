// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// The password stays in the kernel's memory; neither model nor browser storage
// receives it. Every file writer already uses that encryption-aware save path.
import { decryptEnvelope, setEncryptionPassword, isEncryptionActive, isBodySealed, type EncEnvelope } from '../../kernel/src/save.ts';
import { createDialog } from '../../kernel/src/ui/dialog.ts';
import '../../kernel/src/ui/dialog.css';
import { purgePlaintext } from './autosave.ts';
import { t } from './i18n.ts';

function el<K extends keyof HTMLElementTagNameMap>(tag: K, text = ''): HTMLElementTagNameMap[K] {
  const n = document.createElement(tag);
  if (text) n.textContent = text;
  return n;
}
function button(text: string, primary = false): HTMLButtonElement {
  const b = el('button', text);
  b.type = 'button';
  b.className = 't-btn' + (primary ? ' t-primary' : '');
  return b;
}
function problem(): HTMLElement {
  const n = el('p');
  n.className = 't-password-error';
  n.setAttribute('role', 'alert');
  return n;
}
function field(label: string, autocomplete: HTMLInputElement['autocomplete']): { label: HTMLLabelElement; input: HTMLInputElement } {
  const l = el('label', label);
  l.className = 't-password-field';
  const input = el('input');
  input.type = 'password';
  input.autocomplete = autocomplete;
  l.append(input);
  return { label: l, input };
}

export function passwordGate(env: EncEnvelope, opened: (text: string, password: string) => void): void {
  document.title = 'bentoo/type';
  document.getElementById('bento-splash')?.remove();
  const wrap = el('div');
  wrap.className = 't-password-gate';
  const form = el('form');
  form.className = 't-dlg';
  const password = field(t('Password'), 'current-password');
  const err = problem();
  const go = button(t('Unlock'), true);
  go.type = 'submit';
  form.append(el('h1', t('This document is locked')), el('p', t('Enter the password to open it. The password stays on this device.')), password.label, err, go);
  wrap.append(form);
  document.getElementById('app')!.replaceChildren(wrap);
  password.input.focus();
  let busy = false;
  form.addEventListener('submit', e => {
    e.preventDefault();
    if (busy) return;
    const pass = password.input.value;
    if (!pass) { err.textContent = t('Enter a password.'); return; }
    busy = true;
    go.disabled = password.input.disabled = true;
    err.textContent = '';
    void decryptEnvelope(env, pass).then(text => {
      busy = false;
      go.disabled = password.input.disabled = false;
      if (text === null) {
        err.textContent = t('That password did not open this document. Try again.');
        password.input.focus(); password.input.select();
        return;
      }
      password.input.value = '';
      wrap.remove();
      opened(text, pass);
    });
  });
}

export interface PasswordHost {
  docId(): string;
  readOnly(): boolean;
  changed(message: string): void;
}
export function passwordDialog(host: PasswordHost): void {
  if (host.readOnly() || (isBodySealed() && !isEncryptionActive())) return;
  const changing = isEncryptionActive();
  const content = el('div');
  content.className = 't-password';
  content.append(el('p', t('A lost password cannot be recovered. Keep it somewhere safe. The new password applies from the next save.')));
  const a = field(t('New password'), 'new-password'), b = field(t('Repeat the password'), 'new-password');
  const err = problem();
  content.append(a.label, b.label, err);
  const cancel = button(t('Cancel')), save = button(changing ? t('Change password') : t('Set password'), true);
  const d = createDialog({ title: changing ? t('Change or remove password…') : t('Protect with a password…'), content, actions: [cancel, save], dismissOnBackdrop: false,
    onClose: () => { a.input.value = b.input.value = ''; } });
  cancel.onclick = () => d.close();
  const apply = (): void => {
    if (host.readOnly()) { d.close(); return; }
    if (!a.input.value) { err.textContent = t('Enter a password.'); a.input.focus(); return; }
    if (a.input.value !== b.input.value) { err.textContent = t('The two passwords do not match.'); b.input.focus(); return; }
    setEncryptionPassword(a.input.value);
    void purgePlaintext(host.docId());
    d.close();
    host.changed(t('Password protection changed. Save this file to apply it.'));
  };
  save.onclick = apply;
  for (const input of [a.input, b.input]) input.onkeydown = e => { if (e.key === 'Enter') { e.preventDefault(); apply(); } };
  if (changing) {
    const remove = button(t('Remove password…'));
    remove.onclick = () => {
      d.close();
      const body = el('p', t('The next save writes this document without a password. Anyone with that file can read it.'));
      const no = button(t('Cancel')), yes = button(t('Remove password'), true);
      const confirm = createDialog({ title: t('Remove password?'), content: body, actions: [no, yes], dismissOnBackdrop: false });
      no.onclick = () => confirm.close();
      yes.onclick = () => {
        if (host.readOnly()) { confirm.close(); return; }
        setEncryptionPassword(null);
        confirm.close();
        host.changed(t('Password removed. Save this file to apply it.'));
      };
      confirm.open(); no.focus();
    };
    d.card.querySelector('.bkd-actions')!.prepend(remove);
  }
  d.open(); a.input.focus();
}
