# bentoo/dash

A spreadsheet where **one HTML file is the whole workbook**: the grid, the
formulas, the charts built from them, the viewer, and the editor.

Excel export includes dataset and free-cell spreadsheet sheets in workbook order.
Cells keep their coordinates, scalar types, number/date formats and appearance.
Hidden dataset columns stay in the file. Formula sources and array extents are
retained with calculated caches where available; unsupported formulas remain
available for Excel to recalculate. Ordinary text beginning with `=` stays text.

Excel imports retain the original package and a compressed import baseline as
document assets. Export patches proven edits into that package: unchanged
charts, pictures, comments, VBA, custom parts and unsupported XML survive.
An unchanged imported workbook exports as the exact original archive. Macro
projects remain opaque and are never run; their output is `.xlsm`, with the
macro-enabled MIME type. Saving and reopening the HTML keeps these assets.

Authored chart bindings and dashboard chart tiles export as native editable
Excel charts backed by a hidden data worksheet. Canvas `images` supplied through
document JSON export as embedded PNG, JPEG or GIF pictures. Imported worksheets
still display through the dataset projection; retaining an original object does
not imply that its editor exists in dash.

Full preservation uses one original source package per workbook. Missing source
assets, incompatible source-package unions, and unsafe imported row/column or
sheet-kind changes stop export with an explanation. The preservation budget is
16 MiB compressed and 64 MiB expanded; a spreadsheet export is sparse with a
200,000 stored-cell limit. Calculation limits are reported without discarding
formula sources. This is not an Excel calculation or VBA execution engine.

## Status: in development. Not released.

**This directory is a construction site, not a product.** `bento/dash` has no
release and nothing published on [bento.page](https://bento.page). A file you
build from this source is an unsigned local build, and the document format is
still settling — formula coverage, pivots and conditional formatting are all
incomplete by design at this stage.

The shell does check `bento.page/releases/dash/` for updates, and there is
nothing there today. That is worth knowing in both directions: no local build
updates itself now, and when dash does ship, a file built today would offer the
real release to itself — the signature and version checks are the same ones
every shipped bentoo file uses.

Its entry in the release registry (`scripts/apps.mjs`) exists so the channel is
ready when it ships; it does not mean it has shipped. No release date. If you
want the shipped products, they are `slides/` and `spaces/`.

## Run it

```sh
cd dash
npm install
npm run dev
npm run build:single   # a local build; not a release
```

## Working here

`dash/` is this app's ownership zone. Read `AGENTS.md`, `docs/PLATFORM.md` and
`docs/PARALLEL-WORK.md` first; `kernel/` is a separate, serialized zone, and
`docs/dash-collab.md` carries this app's sync design. Correctness here is
arithmetic, not rendering: a formula or pivot change needs cases, not a
screenshot.
