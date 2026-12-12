# bentoo Rust / WebAssembly migration

Each of the eight applications now compiles and embeds its own independent
WebAssembly module. This is an ongoing migration of the existing editors;
the DOM editor, rendering and several business engines still use TypeScript.
Keeping the current features is a requirement, not a claim that their entire
implementations have already moved to Rust.

## Independent applications

`runtime/` is a virtual Cargo workspace. `runtime/core/` is an `rlib`: shared
source linked into each app, with no shared suite `.wasm` product. Every
`runtime/apps/<app>/` is its own `cdylib`, producing
`bentoo_<app>_runtime.wasm`. App-specific code stays in that app's crate.
The slides view/navigation implementation is absent from the other seven
binaries, which reject those commands.

Each `<app>/src/runtime.ts` imports only its own
`runtime-bytes.generated.ts`. The shared `kernel/src/runtime.ts` imports no
payload and uses `createRuntime(payload)` to own one independent WASM instance,
capabilities, document handles and compatibility state. There is no registry
importing all eight binaries. The build checks the module's app/name/protocol
and the hashes of the app sources, shared Rust sources and binary. A binary
renamed as another app is refused.

The bytes travel inside the existing signed/compressed JavaScript payload.
Opening the document never fetches a `.wasm` file, uses WASI, creates a Worker
or downloads a model. The product remains one self-contained HTML file per
document. Build outputs also retain the old release filename for existing tools.

## Actual Rust integration

The following table describes actual application call sites, not unused Rust
helpers. It is intentionally narrower than the applications' full feature list
in [FEATURES.md](FEATURES.md).

| App | Executing in its own Rust module | Still in the existing TypeScript implementation |
| --- | --- | --- |
| slides | Full-document snapshot history, undo/redo, view reconciliation and slide navigation. | Editing commands and controls, rich text/IME, render/animation/presentation, validation, persistence and collaboration. |
| spaces | Page/block indexes, backlinks, parent resolution and descendants with cached identity/link projections. Browser Maps retain original page/block objects. | Link lexing, scoped history and typing runs, block editor, Markdown, rendering, persistence and collaboration. |
| dash | Visible-cell status summaries: count, blanks, numeric count, sum, average, min/max with original accumulation order and IEEE overflow. | Numeric input lexing, formulas/recalculation, filters/sort, pivots, SQL, grid, patch history, import/export and collaboration. |
| type | Structural units and block movement/drop planning, keeping tables, mixed lists and captions together. Plans map back to original blocks. | Pagination, text input, tracked changes/comments, citations/math, scoped history, persistence and collaboration. |
| draw | Stateful uniform-grid spatial index used by canvas culling/hit testing and scene obstacle lookup; insert/move/delete/get/query/clear with original UTF-16 order. | SVG/DOM editing, routing, geometry outside this index, patch history, formats, persistence and password UI. |
| form | Conditional display/visible pages and questions, answer cleaning, quiz scoring, validation and builder lint. | Exact ECMAScript lexical normalization, browser URL validation, results/export UI, encryption, collector and Store history. |
| mail | Reference-based conversation union/find and stable ordering, including missing references and separate trash/spam namespaces. Browser maps plans to original message/folder objects. | MIME/mbox/ICS handling, reader/compose/calendar, search, structural history and persistence. |
| talk | Thread roots/membership/summaries, reaction groups, pins and unread/mention counts. File pools and message bodies do not cross the bridge. | Message authoring/formatting/search, DOM UI, timestamps, persistence, crypto and live transport. |

The common document-state/history ABI is compiled into all app crates, but
only slides currently uses that history engine. Other apps' scoped/diff/structural
history implementations remain intact: replacing them with full-document JSON
snapshots would regress memory usage and undo semantics. No existing UI feature
has been removed to simulate a complete migration.

## Compatibility and budgets

Existing `bento/*` formats, plaintext `#bento-doc`, MIME identifiers, `docId`,
signed shell grammar and self-save splice contract remain unchanged.
`window.bentoo` is the preferred live alias of `window.bento`.
`window.bentoo.runtime` reports the specific app, active host backend, hashes
and compiled capabilities. It does not imply every feature runs in Rust.

Old hosts that prohibit WASM retain their existing JavaScript behavior. The
owned-buffer ABI validates allocation ownership, UTF-8 and JSON, preserving
unknown document fields and exact finite floating-point values. Host preflight
routes oversized/deep/structurally large JSON and lone UTF-16 surrogates through
compatibility. Slides exports both history stacks, in order, before migrating a
live document away from Rust when its 32 MiB history budget is reached.

Draw keeps a copied box projection for complete index recovery. A failed
operation, including a mutation whose response was lost, permanently rebuilds
the original JS index from that projection. Rust enforces cumulative entry and
membership budgets before mutation. Large dash selections keep their original
streaming aggregate implementation; smaller selections cross the ABI once.
JSON-incompatible business inputs retain their original behavior.

## Build and verification

The native eight-app source build, typecheck, shell checks, browser driver and
preview server now live in `tools/bentoo-cli`. Use the commands in
[NODE-FREE.md](NODE-FREE.md); they do not invoke Node/npm. This removes Node as
a prerequisite for that optional workflow. Online deployments contain only
static browser assets, with no Node runtime. Node remains permitted for build,
test and release tooling. This does not complete the Rust editor port.

The following commands describe the retained legacy reference checks:

```sh
rustup target add wasm32-unknown-unknown
cargo test --manifest-path runtime/Cargo.toml --workspace --locked
node scripts/build-runtime.mjs --all
node scripts/build-runtime.mjs --app draw
node scripts/build-runtime.mjs --check
node runtime/tests/abi.mjs
node runtime/tests/apps.mjs
node runtime/tests/draw-spatial.mjs
node scripts/test-rust-runtime.ts
node scripts/test-rust-apps.ts
node scripts/test-form-rust-runtime.ts
node scripts/test-spaces-rust-runtime.ts
node talk/tests/runtime-parity.mjs
node mail/tests/runtime-threads-parity.mjs
cd slides
npm ci
npm run build:single
```

Ordinary app builds use checked-in generated bytes and need no Rust toolchain;
they verify only that application's payload. Rust changes require regeneration.
Source hashes normalize line endings. Browser rigs use `PLAYWRIGHT_MODULE` and
`CHROME_PATH` when Playwright/Chrome are installed outside the repository.

`test-rust-suite-browser.mjs` opens all eight packaged files offline, verifies
the expected app-specific hash, exactly one WASM compilation per editor,
English default, compatible API and no uncaught page error. The slides runtime
browser rig also covers editing, undo/redo, JSON import, offline save/reopen,
identity preservation and a persisted Chinese selection. Existing app rigs
remain in place; native/mobile hosts are not implied by desktop browser results.

WASM is not automatically faster or smaller. These modules are separate to
avoid shipping another editor's business code in each file. Their sizes and the
compressed HTML sizes still include Rust/JSON and browser bridge costs. Measure
serialization and hot input paths before moving more work across the ABI.

Measured local build on 2026-12-01 (KiB rounded, excluding later user assets):

| App | Own WASM | Single compressed HTML |
| --- | ---: | ---: |
| slides | 242 KiB | 801 KiB |
| spaces | 250 KiB | 567 KiB |
| dash | 225 KiB | 715 KiB |
| type | 243 KiB | 428 KiB |
| draw | 298 KiB | 297 KiB |
| form | 299 KiB | 304 KiB |
| talk | 298 KiB | 299 KiB |
| mail | 254 KiB | 288 KiB |

The integrated workspace passed 46 native Rust tests and strict clippy, all
eight app typechecks/builds/shell gates, actual embedded ABI/host/differential
fixtures, the eight offline browser loads and packaged-payload isolation with
32 negative variants. Existing interaction checks include slides save/reopen,
draw drag/connector/undo (22), form password flow (35), and the full talk browser
suite (191). Existing spaces scoped undo and restore rigs also remain green.

The next feature update added type password protection/offline unlock (52
browser checks), draw page/selection PNG (nine actual downloads with pixel
checks), and dash sparse/canvas XLSX export (30 OOXML checks, 25 browser checks,
including whole-workbook replacement). These reuse the browser's APIs and
existing format writers; they introduce no extra WASM payload.

Mail now embeds 360 English/Simplified Chinese UI keys, switches language
without losing document/history/search/reader state, and disposes old view
subscriptions and timers. Native modal dialogs and a controlled focusable
message body fix the link action and keyboard reader issues. The existing full
reader rig reaches 69/70 on local Chrome 157: opaque-frame image request
interception remains stalled. A separate real loopback-server browser rig
verifies the two actual image requests, no tracker/CSS request, one-render
consent and keyboard scrolling without DevTools request interception. The
mail calendar browser rig passes 39/39. Full UI suites are therefore not
reported as universally green. The spaces chrome rig also has a
pre-existing button-height assertion (31 px measured against 30 px expected);
the relevant UI/CSS sources are unchanged by the index port. Its actual offline
index workflow passed link/backlink edits, nested page navigation and undo/redo,
without page errors. Mobile/native host builds were not run for this change.

Word import and Excel source-package preservation subsequently passed the
actual offline editor flows, including saved-file reopening, embedded images,
original chart/image/comment/table/VML bytes and opaque XLSM macro bytes.
Dash whole-document replacement also re-adopts its collaboration state before
new edits; a stale session previously reordered imported columns and prevented
safe export. Native CDP checks now cover these key Word and Excel flows without
Playwright or a Node driver. The broader historical rigs remain unchanged.
