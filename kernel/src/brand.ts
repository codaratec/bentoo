// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors

/** Product copy only. Call before interpolating document titles or other user data.
 * URLs and the frozen file/protocol identifiers remain usable by old documents. */
export function brandText(template: string): string {
  const protectedText = /(https?:\/\/[^\s<>"'`]+|application\/bento\+[\w-]+|\bbento\/(?:enc|deflate-b64|deflate-b86|lzma-b91)\b)/g
  return template.split(protectedText).map((part, index) => index % 2 ? part
    : part.replace(/(?<![\p{L}\p{N}_.#-])bento(?![\p{L}\p{N}_.-])/giu, 'bentoo')).join('')
}

export const PRODUCT_NAME = 'bentoo'
export const PRODUCT_WORDMARK = 'bentoo/.'
