# bentoo/type

A word processor where **one HTML file is the whole document**: the text, the
pages it flows into, the reader, and the editor. Same bargain as the rest of
bentoo — no account, no server, no sidecar folder.

## Status: in development. Not released.

**This directory is a construction site, not a product.** `bento/type` has no
release, no version on [bento.page](https://bento.page), and no entry in the
release registry (`scripts/apps.mjs`). A file you build from this source is an
unsigned local build: its shell looks for updates at `bento.page/releases/type/`,
where nothing is published and nothing is planned yet. Pagination, styles,
citations and math are all still moving, and the document format may change in
ways that do not migrate.

It is developed in the open because the apps share one tree and one kernel, not
because it is ready. There is no release date, and issues about missing or rough
behaviour here are expected rather than useful. If you want the shipped product,
that is `slides/` — and `spaces/`.

## Run it

```sh
cd type
npm install
npm run dev
npm run build:single   # a local build; not a release
```

## Working here

`type/` is this app's ownership zone. Read `AGENTS.md`, `docs/PLATFORM.md` and
`docs/PARALLEL-WORK.md` first; `kernel/` is a separate, serialized zone. The
format is additive and permanent from the moment anything ships — until then it
is still being settled, which is the one freedom this stage buys.

## Password-protected files

Open the wordmark’s About dialog and choose **Protect with a password…**.
Enter it twice, then save. Password changes and removal apply to the next saved
file; cancelling a save leaves the open document unsaved. A forgotten password
cannot be recovered. Save a copy, downloads, editor invitations and view-only
copies keep the current password. Files open offline at a password gate and keep
their original document identity after unlocking.

Protected files carry no plaintext title or first-page preview. Browser recovery
and the local version timeline are off, and earlier plaintext snapshots for this
document are deleted when protection is enabled. The JSON clipboard command and
`serialize()` are unavailable while protected; `serializeAuto()` returns the
complete encrypted HTML file. Intentional print/PDF output remains available
from the unlocked editor. Password controls are unavailable in read-only and
receive-only copies. Identity-sealed envelopes still require a host that can open
them; this password gate does not implement identity-key unlock.

## Import a Word document offline

Choose **About → Import Word (.docx)…**, select a file, review the findings, then
choose **Import document**. The current document changes only after successful
parsing and review, as one undoable replacement. Its `docId`, sharing capability,
read-only mode, password and existing revision history stay with the open file.
Read-only and receive-only copies cannot import. Cancelling or rejecting an input
leaves both content and undo history untouched.

The reader carries paragraphs, headings, basic inline formatting and colors,
style-inherited fonts, lists, safe web/email links, rectangular tables, embedded
PNG/JPEG/GIF/WebP images, text footnotes and page size/margins. Pictures become
in-flow image blocks. Merged cells, nested tables, custom numbering, sections,
fields, headers/footers and review metadata have explicit fidelity findings;
this is not an exact Word layout or complete Word round trip. Encrypted Word,
legacy `.doc`, macros, malformed packages and resource-limit violations are
refused. Linked pictures, scripts and external document parts are never fetched.
A legitimate empty Word document can be imported; an unsupported-only document
cannot silently replace the current one.
