# bentoo feature inventory

Checked against source and wired interfaces on 2026-12-01. Implemented means
the behavior has an application entry point; it does not mean every edge case
or an application's whole development roadmap is complete. slides and spaces
have released versions; the other six apps are development builds.

Each app now embeds its own independent Rust/WASM binary. The actual migrated
business logic and remaining TypeScript boundaries are tracked in
[RUST-RUNTIME.md](RUST-RUNTIME.md); a WASM payload does not mean the complete
editor has already been ported. Existing feature paths remain available.

| App | Implemented and connected | Missing, not connected or limited |
| --- | --- | --- |
| **bentoo/slides** | Rich text, shapes/paths, images/media, tables/charts, layouts/components/tokens; morph, interactive states, presenter/broadcast modes; comments and E2EE collaboration; single-file save, password, recovery/history; PDF printing, images and JSON exchange. Rust handles history, navigation and view reconciliation. | No complete in-editor AI chat frontend. PPTX conversion opens the separate online converter, rather than an embedded offline converter. Collaboration snapshot undo can overwrite concurrent changes to the same property. Rich text, rendering and most other behavior remain TypeScript. |
| **bentoo/spaces** | Page tree and blocks; lists/tasks/code/tables/media; wiki links/backlinks, embeds, graph, daily notes and templates; boards/lists/canvas; Markdown import/export, PDF printing and slides JSON output; scoped invitations, collaboration, comments, password and history. | Tables are content tables, not a spreadsheet engine. Concurrent changes to different table cells can overwrite one another because rows share one LWW field. Comments anchor to pages/blocks rather than text ranges. Page-to-slides produces JSON, not a finished PPTX/HTML deck. No direct Office-file import/export. |
| **bentoo/type** | Editable paginated text, character/paragraph formatting, images/tables/footnotes; bibliography/citations, math, contents/cross-references; comments, tracked changes with accept/reject and display modes; history/file comparison, mail merge, recovery, live collaboration and PDF printing. Password set/change/remove, offline unlock and encrypted recovery/version privacy. Offline DOCX import with a review report, paragraphs/headings/inline formatting/lists/tables/raster images/plain footnotes/page geometry, and one-step undo. | Complex Word layout, merged/nested tables, headers/footers and review metadata are simplified or reported as omitted. DOCX export library remains separate from the editor UI. Identity-key sealed files still cannot be unlocked. Cross-file comparison is read-only, without direct merge or accept/reject. Large changes around 1 MB may remain local instead of reaching collaborators. |
| **bentoo/dash** | Workbooks, free-cell and typed-table sheets; formulas, cross-sheet cell recalculation, filtering, charts, pivots, dashboards, SQL, validation/conditional formatting, comments and collaboration. CSV and XLSX/XLSM exchange. Imported Excel packages retain original pictures/charts/comments/styles/unknown parts and macro bytes; edited cells overlay their original coordinates. Authored charts export as native editable charts. Canvas/table sheets, embedded picture data, typed/style information and formula source are exported. Modern lookup/dynamic-array functions and Excel compatibility prefixes recalculate. | XLSX import displays a dataset projection; original unsupported objects are retained for export rather than fully editable in the UI. The browser does not implement every Excel function or execute VBA: unhandled source formulas/caches survive and changed exports request full Excel recalculation. Multiple original workbooks and unsafe imported row/column structure changes are refused instead of dropping content. Whole-column expressions export results. Placed datasets export as separate sheets. |
| **bentoo/draw** | Multipage infinite canvas, shapes/notes/text/frames; attached/routed connectors; undo/redo, save/recovery, password; draw.io import, SVG and offline PNG export for the active page or selection. PNG preserves backgrounds/transparency, rotation and negative coordinates. | No wired live collaboration session or draw.io export. PNG has 8192-pixel side/16-megapixel limits. draw.io import does not preserve all images/styles. |
| **bentoo/form** | Form builder, preview and results; question types, conditional display, quiz grading; encrypted response files/codes, author import/statistics, CSV/dash output and a shared-device collector. | Online response collection is not wired: the box/outbox clients are not imported by the app and the relay has no matching routes. No live collaboration or update checking. Cross-device/concurrent collector writes have platform limits. |
| **bentoo/mail** | Message/thread reading, folders/labels/search; .eml/.mbox import, compose/reply/forward/drafts and .eml export; month/week/agenda calendar, event editing and .ics import/export. Embedded English/Simplified Chinese with live, state-preserving switching. Native modal link actions and keyboard scrolling of opaque message frames. | No connected mailbox account or direct send/receive. JMAP protocol code is not connected to the UI; account descriptions do not provide working Gmail/Graph/IMAP connections. No outbound queue; password envelopes, collaboration and recovery are not wired to the app. |
| **bentoo/talk** | Human messaging: channels, threads, mentions, attachments, reactions, pinning/search; optional real-time E2EE, local-tab sync, invitations/read-only copies, password/recovery and Markdown export. | No private channels, voice/video calls or notifications after closing the app. Message author identity is a claim, not strong authentication. Large histories have not been sufficiently measured. This is a messenger, not an AI chat client. |

## Evidence for important boundaries

- slides converter and export menu: `slides/src/editor/editor.ts`; collaboration
  undo limitations: `slides/CLAUDE.md`.
- spaces table merge granularity and comment anchors: `spaces/src/model.ts`;
  current blocks and exports: `spaces/src/blocks.ts`, `spaces/src/editor.ts`.
- type DOCX boundaries: `type/src/import-docx.ts`, `convert/src/import-docx.ts`,
  `convert/src/pairs.ts`, `convert/src/export-docx.ts`;
  password rejection and collaboration limits: `type/src/main.ts`,
  `type/src/collab.ts`; file comparison: `type/src/compare.ts`.
- dash XLSX inclusion/omissions: `dash/src/main.ts`, `dash/src/xlsx.ts`;
  formula support and column scope: `dash/src/formula.ts`.
- draw collaboration/export boundaries: `draw/README.md`, `draw/src/main.ts`.
- form online collection boundary: `form/README.md` and current imports in
  `form/src/main.ts`.
- mail's current views and unsent drafts: `mail/src/views.ts`,
  `mail/src/mail-compose.ts`; JMAP module: `mail/src/jmap.ts`.
- talk's live session and known limits: `talk/src/main.ts`, `talk/README.md`.

The new [local launcher](../home/local-preview/README.md) only gathers links.
It does not add a cross-app document library, complete Office-format
interoperability or an integrated AI assistant. The Rust migration remains
partial; see [the runtime status](RUST-RUNTIME.md).
