// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// File IO and review live here; the OOXML parser is a detached data conversion.
import { importDocx, DocxError, DOCX_LIMITS } from '../../convert/src/import-docx.ts';
import { createDialog } from '../../kernel/src/ui/dialog.ts';
import type { FidelityReport } from '../../convert/src/report.ts';
import type { Store } from './store.ts';
import { parseDoc, type TypeDoc } from './model.ts';
import { t } from './i18n.ts';

function p(text: string): HTMLParagraphElement { const n = document.createElement('p'); n.textContent = text; return n; }
function button(text: string, primary = false): HTMLButtonElement {
  const n = document.createElement('button'); n.type = 'button'; n.className = 't-btn' + (primary ? ' t-primary' : ''); n.textContent = text; return n;
}
function errorMessage(error: unknown): string {
  if (error instanceof DocxError) {
    if (error.code === 'limit') return t('This Word file exceeds the import limits (24 MB file, 32 MB unpacked, 20,000 blocks).');
    if (error.code === 'encrypted') return t('This Word file is encrypted or uses the older .doc format. Save an unencrypted .docx and try again.');
    if (error.code === 'unsupported-only') return t('This Word file contains only unsupported content. Nothing was changed.');
  }
  return t('This Word file could not be read. It may be damaged or use an unsupported format. Nothing was changed.');
}
function category(code: string): string {
  if (/^format-/.test(code)) return t('Character formatting');
  if (/^(table-|list-)/.test(code)) return t('Tables and lists');
  if (/^image-/.test(code)) return t('Images');
  if (/^link-/.test(code)) return t('Links');
  if (/^notes-/.test(code)) return t('Footnotes');
  if (/^page-/.test(code)) return t('Page layout');
  return t('Other Word features');
}
function findings(report: FidelityReport, body: HTMLElement): void {
  const groups = new Map<string, number>();
  for (const entry of report.entries) if (entry.verdict !== 'carried') { const name = category(entry.code); groups.set(name, (groups.get(name) ?? 0) + entry.count); }
  if (!groups.size) return;
  body.append(p(t('Some Word features were simplified or skipped. Review the imported document before saving.')));
  const list = document.createElement('ul');
  for (const [kind, count] of groups) { const item = document.createElement('li'); item.textContent = t('Simplified or skipped: {kind} ({count}).', { kind, count }); list.append(item); }
  body.append(list);
}
export interface DocxImportHost { store: Store; replace(doc: TypeDoc): void; done(message: string): void }
export function chooseDocx(host: DocxImportHost): void {
  const readonly = (): boolean => host.store.locked || !!host.store.doc.readonly;
  if (readonly()) return;
  const input = document.createElement('input'); input.type = 'file'; input.accept = '.docx,application/vnd.openxmlformats-officedocument.wordprocessingml.document';
  input.addEventListener('change', () => {
    const file = input.files?.[0]; if (!file) return;
    void review(file, host, readonly);
  }, { once: true });
  input.click();
}
async function review(file: File, host: DocxImportHost, readonly: () => boolean): Promise<void> {
  const source = host.store.doc;
  let changed = false;
  const off = host.store.on(() => { changed = true; });
  const body = document.createElement('div'); body.className = 't-docx-import';
  const status = p(t('Reading Word document…')); status.setAttribute('role', 'status'); body.append(status);
  const cancel = button(t('Cancel'));
  const dialog = createDialog({ title: t('Import Word document'), content: body, actions: [cancel], onClose: off });
  cancel.onclick = () => dialog.close(); dialog.open();
  try {
    if (file.size > DOCX_LIMITS.inputBytes) throw new DocxError('limit', 'input size');
    const result = await importDocx(new Uint8Array(await file.arrayBuffer()), { name: file.name });
    if (!dialog.isOpen) return;
    // The application's own intake still owns its shape. No source document,
    // password, capability, history or identity has changed while parsing.
    const parsed = parseDoc(JSON.stringify(result.doc));
    if (!parsed.ok) throw new DocxError('not-docx', 'imported document failed the type intake');
    body.replaceChildren(p(t('Ready to import {paragraphs} paragraphs, {tables} tables, {images} images and {footnotes} footnotes.', result.stats)));
    body.append(p(t('This replaces the document in one undo step. Its identity, sharing and password stay unchanged.')));
    findings(result.report, body);
    const apply = button(t('Import document'), true);
    dialog.card.querySelector('.bkd-actions')!.append(apply);
    apply.onclick = () => {
      if (readonly() || changed || host.store.doc !== source) {
        const error = p(readonly() ? t('This document is read-only. Nothing was imported.') : t('The open document changed during import. Choose the Word file again. Nothing was imported.'));
        error.setAttribute('role', 'alert'); body.append(error); apply.disabled = true; return;
      }
      off(); host.replace(parsed.doc); dialog.close(); host.done(t('Word document imported. You can undo this change.'));
    };
  } catch (error) {
    if (!dialog.isOpen) return;
    status.textContent = errorMessage(error); status.setAttribute('role', 'alert');
    if (error instanceof DocxError && 'report' in error) findings(error.report as FidelityReport, body);
    cancel.textContent = t('Close');
  }
}
