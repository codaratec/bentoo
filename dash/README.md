# bentoo/dash

A spreadsheet where **one HTML file is the whole workbook**: the grid, the
formulas, the charts built from them, the viewer, and the editor.

Excel export includes dataset and free-cell spreadsheet sheets in workbook order.
Spreadsheet cells keep their coordinates, scalar types, date/number formats,
appearance, row heights, column widths and frozen panes. A conservative subset
of formulas stays live; unsupported expressions and array spills export their
calculated values with a notice. Ordinary text beginning with `=` stays text.
Export is sparse, with Excel's address limits and a 200,000 stored-cell budget
per spreadsheet; skipped cells and calculation limits are reported.

This is not a complete Excel round trip: imported worksheets still become
datasets, placed tables export on separate dataset worksheets, and charts,
images, pivots, conditional formatting, comments and VBA are not exported.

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
