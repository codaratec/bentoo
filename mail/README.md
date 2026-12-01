# bentoo/mail

A mail and calendar client where **one HTML file is the whole mailbox**: the
messages, the folders and labels that organise them, the calendars beside them,
the reader, and the editor. Same bargain as the rest of bentoo: local first, no
account with us, no server of ours, no sidecar folder.

## Status: in development. Not released.

**This directory is a construction site, not a product.** What is here is the
document format, local mail reader/composer/import/export, conversation views,
calendar and invitation workflows, the store and self-save. There is no release, no
version on [bento.page](https://bento.page), and no entry in the release
registry (`scripts/apps.mjs`). A file built from this source is an unsigned
local build: its shell looks for updates at `bento.page/releases/mail/`, where
nothing is published. The document format may still change in ways that do not
migrate.

## Run it

```sh
cd mail
npm install
npm run dev
npm run build:single   # dist-single/Bento_Mail.bento.html; a local build, not a release
```

Checks, from the repository root:

```sh
node scripts/shell-gate.mjs mail/dist-single/Bento_Mail.bento.html   # the splice contract
node scripts/test-mail-model.ts                                      # the load contract, repair, the store
node scripts/check.mjs --affected                                    # what a change is checked with
```

## The model (`src/model.ts`)

The document is `bento/mail`, format version 1, in the plaintext `#bento-doc`
block like every bentoo document.

| field | what it holds |
|---|---|
| `format`, `version`, `docId`, `title`, `created`, `modified` | the envelope every bentoo document carries; `docId` is minted once and never regenerated |
| `accounts[]` | where mail comes from: `{ id, kind, name, address?, session?, color? }`, `kind` one of `local`, `jmap`, `graph`, `gmail`, `imap`. **Descriptors only** |
| `folders[]` | `{ id, name, role?, messages[] }`; `role` is one of `inbox`, `archive`, `sent`, `drafts`, `trash`, `spam`, at most one folder each |
| `folders[].messages[]` | `{ id, raw, sum, flags, labels, added }`. `raw` is the message's RFC 5322 source, untouched, as a binary string (char codes 0 to 255). `sum` is the summary a list needs without parsing `raw` again (from, to, subject, date, snippet, Message-ID, references, attachment count, whether it carries a calendar part) |
| `labels[]` | `{ id, name, color? }` |
| `calendars[]` | `{ id, name, color, tz, events[] }`; an event is an object with a string `id` for now |
| `rules[]`, `templates[]`, `signatures[]` | reserved lists |

Three rules the format is built on:

- **No credential rides in a file.** A mailbox file is copied, attached and
  backed up like any other document. An account is an allowlist of descriptor
  keys; on load every other key on an account is dropped and reported, whatever
  it is called.
- **An unreadable file is never replaced by an empty mailbox.** `parseDoc`
  returns a tagged result. Only an absent or empty block starts a new document;
  malformed JSON, another app's document and a mailbox written by a newer
  bentoo/mail are refused, on screen, with nothing changed.
- **Formats are additive.** Unknown fields are preserved, at the top level and
  on folders, messages, labels, calendars and events. What can be repaired from
  the bytes alone is repaired deterministically (the same file gives the same
  ids to every reader), and every repair is reported.

## The pieces

### Rust conversation core

The independent `bentoo_mail_runtime.wasm` now groups conversations through
Message-ID and reference chains. `src/thread.ts` sends only folder identities,
roles and message reference/timestamp metadata; Rust returns index groups and
their display order. The reader keeps the original message and folder objects.
Raw MIME, bodies, attachments and account credentials never enter this request.
Trash and Spam retain their separate folder namespaces, missing references
still join replies, and equal timestamps preserve the previous stable order.

If WASM is unavailable or a projection cannot safely cross JSON, the original
TypeScript algorithm remains active. This migration does not move mailbox
writes/history, MIME parsing, search, transport, credentials, calendar logic or
the reader DOM into Rust. Build with `node scripts/build-runtime.mjs --app mail`,
then run `node mail/tests/runtime-threads-parity.mjs` for actual-WASM differential
coverage and the integrated unavailable-engine path.

- `src/model.ts`: the format, `emptyDoc()`, `parseDoc()`. Pure, no DOM.
- `src/store.ts`: `Store`, one undo step per `commit`, the unsaved flag. Undo
  snapshots share the message sources rather than copying them, and never move
  the file's identity.
- `src/chrome.ts`: the bar (mark, title, theme, Save) and the empty
  `<main id="m-main">` the views mount into. DOM APIs and `textContent` only.
- `src/i18n.ts`: embedded English and Simplified Chinese mail/calendar UI.
  The language picker switches without reloading or changing document data;
  current search, reader and calendar positions survive. An unfinished modal,
  drag or import must finish first. Fresh viewers default to English; explicit
  choices persist. `scripts/build-mail-i18n.mjs --check` verifies source keys,
  invitation/link messages and placeholders against the generated packed table.
- `src/main.ts`: boot order (configure, capture the pristine shell, theme, read,
  parse), save wiring, and the `window.bento` scripting surface
  (`doc`, `store`, `save()`, `serialize()`, `loadDoc(json)`, `i18n`).

## Not yet on the platform checklist

Stated rather than implied (`docs/PLATFORM.md` section 10): no autosave, no
`bento/enc` password envelope (an encrypted file is refused, not opened), no
collaboration or signed-update check wired into the chrome. Mailbox accounts
and network sending/receiving remain unconnected. Starter mail and calendar
content, offline import/export and English/Chinese interfaces are available.

Reader action dialogs use the browser's modal top layer above opaque message
frames. The controlled frame body is keyboard-focusable, so Tab/Page Down can
read a long message while the empty sandbox, CSP and per-render image consent
remain enforced. `test-mail-reader-local-browser.mjs` verifies actual image
requests against a loopback fixture server without contacting the internet.

## What is stored on the device

- **Sign-ins** are kept on the device, and the app never puts one in the
  file. The check on what is written (below) has limits, so this is not a
  promise that a saved file cannot contain a token. On `file://` they are in memory only. On
  https they are encrypted in IndexedDB, under a key that cannot be exported.
  Script running on that origin can still ask for them to be decrypted.
- **The mail cache** is in memory only on `file://` and opaque origins. **On
  https, the cache of a document without a password is plain text in
  IndexedDB.** The device's own disk encryption is its only protection. A
  password-protected document's cache is in memory only. `sealDocument()`
  clears what was stored and must finish before anything says the document is
  protected. After that, only the document's id is kept, as a marker.
- **There is no outbox.** A queue of unsent mail needs its own design first.
- **Everything the app writes goes through `outgoing()`** (`src/outgoing.ts`).
  It removes credential fields from accounts, and stops if a token this page
  holds is anywhere in the text. It cannot see a token that is encoded (base64
  in a MIME part; message and draft exports check decoded parts, a document
  save does not) or split across two values. Scripts that read `bento.doc`
  directly are not covered.
