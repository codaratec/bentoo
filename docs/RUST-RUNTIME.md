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
| spaces | Page/block indexes, backlinks, parent resolution and descendants; query normalization/metadata, all field predicates, open/is/where view filtering, all/any composition and relative date-window decisions; notes arithmetic/units/percent/clock/date grammar, definitions, reading-order context and answer-format decisions. Browser Maps retain original page/block objects. | String/Number/Unicode/Intl/local-calendar primitives, view sorting, link lexing, scoped history and typing runs, block editor, Markdown, rendering, persistence and collaboration. |
| dash | Formula lexer/parser, function aliases, scalar/vector evaluation, all 123 existing function names, range shapes/hidden masks, dependency analysis and dataset column recalculation; canonical date arithmetic, visible-cell summaries, filter predicates, survivor-based rank, distinct menu decisions and multi-key order vectors; pivot grouping/planes, all seven aggregates, subtotals/grand totals, header structure, defaults and source-row drill-down. | Input/import inference and Intl/Unicode/local-clock primitives, exact accessor/display callback scheduling, cell/structured-reference binding and spill placement, pivot DOM/labels, SQL, grid, patch history, import/export and collaboration. |
| type | Structural units and block movement/drop planning; page/paragraph geometry and properties, line atomization, page-break selection and complete footnote pagination fixpoint; original TeX-subset lexer/parser/symbols, math geometry/HTML and exact CSS number spelling. Plans map back to original blocks and exact measured lines. | DOM Range/font/image/note measurement, math controls/fonts/print DOM, text input, tracked changes/comments, citations, scoped history, persistence and collaboration. |
| draw | Stateful uniform-grid spatial index; both format-frozen connector routing rules, anchors, rotation, elbows/curves, obstacle search, route bounds, label position and route-distance hit geometry. | Kind registry/hull projection, SVG/DOM editing, patch history, formats, persistence and password UI. |
| form | Conditional display/visible pages and questions, answer cleaning, quiz scoring, validation and builder lint. | Exact ECMAScript lexical normalization, browser URL validation, results/export UI, encryption, collector and Store history. |
| mail | Reference-based conversation union/find and stable ordering; search grammar, term/scope decisions, grouped matching, body normalization and day-start correction; complete MIME headers/addresses/transfers/parts, RFC 2047/2231 decoding, summaries/snippets, RFC dates, mbox splitting and message construction. Browser maps plans to original message/folder/thread objects. | Charset/Unicode/ISO-date/UTC-clock/entropy primitives, lazy body lookup, ICS/calendar decisions, reader/composer controls, structural history and persistence. |
| talk | Thread roots/membership/summaries, reactions, pins and unread counts; message formatting trees/link policy/previews, mention runs/ids, people names and local text/attachment-name search. Original channel/message references are retained. | Unicode lower/category primitives, message authoring/autocomplete UI, DOM creation, timestamps, Markdown export, persistence, crypto and live transport. |

The common document-state/history ABI is compiled into all app crates, but
only slides currently uses that history engine. Other apps' scoped/diff/structural
history implementations remain intact: replacing them with full-document JSON
snapshots would regress memory usage and undo semantics. No existing UI feature
has been removed to simulate a complete migration.

## Compatibility and budgets

The notes calculator now executes through `spaces.calc` in spaces' own module.
Its frozen `calc-compat.ts` retains the original behavior for unavailable engines,
oversized pages/contexts, unsafe accessors and the old evaluator's exceptional
inputs. Rust owns tokenization, parsing, unit conversions, percentages, clock
arithmetic, definitions, contiguous-figure runs, page context and format selection.
Only Date calendar construction/UTC parts, ECMAScript exponentiation/number
spelling and ICU number formatting are browser primitives. A request-local
journal supplies each primitive once; retries retain no native handles. The
document still stores expression text alone. Context Maps/figure arrays and
the existing scoped edit history retain their identities and mutation rules.
The original page-paint refresh policy also remains: entering reading view
recomputes answers after a definition edit; the editor's ghost preview and public
calculator API read the changed context immediately.

Projection is limited to 4,096 context entries, 512 page lines, 64 Ki UTF-16
units of cumulative page/context text and 1,024 primitive steps. The original
200-unit expression limit remains. Differential verification covers 6,314 exact
assertions, including signed zero, optional fields, prototype labels, units,
timezones, formats and legacy exceptions. The ordinary corpus completes 6,011
Rust operations without compatibility. Packaged browser checks cover 68 assertions
over trusted edits, Tab confirmation, reading mode, undo/redo, response loss,
offline save/reopen and unavailable-WASM recovery.

The pivot engine uses `dash.pivot.*` in dash's own module. Rust owns grouping
planes, the seven aggregate functions, hierarchical totals, headers, defaults
and drill-down selection. The host retains original value-spec objects and
source plane closures, translations and DOM controls. Normal raw/dictionary/
computed primitive vectors use Rust; accessors, sparse/custom objects and
oversized inputs recover one complete frozen operation. Limits are 20,000 source
rows, 40,000 projected cells, 16 group levels, 32 measures, one million native
work units and 100,000 accumulator/output cells, with separate text limits.
The exact corpus passes 4,814 checks; four lost-response stages pass 4,845.
The packaged editor completes creation, field/aggregate changes, scoped history,
eight-row source drill-down and save/reopen with 14 Rust calls and no compatibility.
An existing grid reconciliation bug that closed a pivot after a field edit is
fixed; actual tab changes and removals still close it.

Mail routes its complete MIME surface through `mail.mime.*`. Rust owns the
scanners, RFC headers and parameters, transfer codecs, MIME tree, attachments,
calendar parts, summaries, snippets, RFC date parsing/calendar arithmetic,
mbox and exact message serialization. Browser primitives retain WHATWG charset
decoding, Unicode casing, ISO Date parsing, UTC date parts, clock and entropy.
A request-local journal replays already-delivered time and random bytes when
a reply is lost, so a whole-operation recovery cannot silently mint new IDs
or boundaries. No native resources are retained between requests.

MIME inputs are bounded to four million UTF-16 units with cumulative projection,
continuation, work and output checks. At most 20,000 headers are retained
cumulatively across the MIME tree, before constructing the output JSON. Long
multipart boundaries, overlapping
non-line-start delimiter hits and expanded writer output refuse explicitly;
header folding uses a cursor rather than repeatedly copying the remaining text.
The original depth-50/node-20,000 degradation is preserved. Frozen compatibility
retains large/special input support and never returns a plausible partial MIME
result. Verification passes 3,596 exact differential checks, 102 actual lost-reply
checks and 3,576 unavailable-engine checks, plus the original 225 MIME checks.
Packaged chooser/import/reader/attachment/source-export/composer/draft/history/
save-reopen flows complete in one own WASM with no native refusal or network.

Type routes formula parsing, symbol tables, layout, HTML escaping and CSS number
spelling through stateless `type.math.*` operations. The existing TeX subset,
AST/errors, geometry and rendered bytes are preserved, including explicit
undefined fields and every UTF-16 code unit. Source truncation stays at 8,000
units. Native command recursion is limited to 48; AST/layout depth to 96 and
20,000 nodes; rendered HTML to one million units with 32 million cumulative
append work. Direct-AST projection has its own limits and rejects accessors,
custom arrays/prototypes and unsupported styles before evaluation.
An iterative prime/subscript chain is depth-checked before nesting an old tree,
preventing quadratic construction outside the parser's recursive path.
Compatibility recovers the complete original operation, without native handles.

The math corpus passes 11,141 exact checks over 734 formulas and 2,204 proven
WASM calls. Packaged browser checks pass 116 assertions, including normal and
unavailable-WASM editing, previews, undo/redo, read-only/selection/deletion guards,
resource refusal, independent print geometry and save/reopen. The existing
math-panel focus loss and missing display-formula print output/styles are fixed.
Font measurement, DOM creation and print-window controls remain browser work.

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

Formula values use tagged nonfinite numbers, signed zero, errors and UTF-16
units rather than losing them through JSON. Browser input inference, locale
formatting, Unicode case tables and the viewer's frozen local clock are
explicit projections; parsing, operators, function dispatch and recalculation
remain in Rust. A whole evaluation is replayed in the retained engine before
any recalculation mutation if the host is unavailable or the per-request
intermediate/text budget is exceeded. NaN-containing numeric sorts retain the
original engine's ordering: its comparator is not a total order and must never
reach Rust's sort routine. These compatibility cases are tested separately from
ordinary formulas, which must report actual Rust calls.

Pagination projects line boxes and note marks once, then Rust requests the
exact note lists the browser must measure. No additive estimate replaces a
freshly numbered footnote block. Client-owned handles are disposed in `finally`,
including lost start/advance replies; retained sessions are bounded globally
by count, entries and bytes. A failure restarts from the same geometry and
reuses only the matching prefix of exact measurements.

Draw routing projects two endpoint geometries and the existing spatial
callback's answers, not the complete document on every pointer move. Rust
replays the deterministic query tape until a complete route is available.
Candidate/query/byte limits and lost replies preserve the original route and
work-budget behavior through an atomic compatibility path.

Dash filtering retains the original accessor phases: ordinary predicates are
prepared first, ranks read only survivors, and sorting reads the remaining
columns in their existing order. Distinct menus advance with bounded chunks
and stop at the original cap/blank rules. A lost reply resumes from acknowledged
state and cached pending get/display results rather than replaying callbacks.
Sort uses a bounded native merge with an ordering proof; legacy mixed temporal
comparators that cannot be proved to form a weak order use the original sort.
Filtering/sorting remains view state and adds no document checkpoint.

Spaces projects field metadata and view-row values, never page blocks or a
whole document per row. Rust owns the full open/is/where composition and unknown
operator superset rule. Browser Unicode/Intl/local Date primitives resolve
the reader's calendar, while Rust chooses the relative windows and matches
rows. Client-owned sessions are cleaned up on every outcome, including lost
start/advance replies, and bounded by 32 sessions/32 MiB plus cumulative work
and text/option-expansion budgets.

Mail scans at most 32 threads/256 summaries per ordinary batch, returns original
thread references and requests indexed body text lazily at the original term
position. A request-local journal retains callback multiplicity, exceptions
and already-returned bodies for whole-batch recovery. Raw MIME and file pools
are excluded. Talk's text operations project only message text, author names,
mention choices and file names; files/credentials remain outside the bridge.
Its formatting result is a data tree rendered with textContent, never HTML.
Tagged UTF-16 preserves lone units and preview cuts; browser Unicode category
and lowercasing tables remain explicit primitives. Neither app persists a new
plaintext search index.
Talk's displayed dates/times also follow the selected interface language:
English on a fresh Chinese browser, the chosen language after a live switch,
and safe English formatting for pseudo/unsupported Intl tags. This changes
only the reader's display and persists no language in the document.

## Build and verification

The native eight-app source build, typecheck, shell checks, browser driver and
preview server now live in `tools/bentoo-cli`. Use the commands in
[NODE-FREE.md](NODE-FREE.md); they do not invoke Node/npm. This removes Node as
a prerequisite for the native workflow. Online deployments contain only static
browser assets, with no Node runtime. The expanded goal also removes Node from
build, test, CI and release tools; historical runner/release orchestration still
needs migration. This does not complete either the full toolchain or editor port.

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
node scripts/test-spaces-rust-query.ts
node scripts/test-spaces-rust-query-browser.mjs
node scripts/test-spaces-rust-calc.ts
node scripts/test-spaces-rust-calc-browser.mjs
node scripts/test-dash-rust-formula.ts
node scripts/test-dash-rust-formula-browser.mjs
node scripts/test-dash-rust-filter.ts
node scripts/test-dash-rust-filter-browser.mjs
node scripts/test-dash-rust-pivot.ts
node scripts/test-dash-rust-pivot-browser.mjs
node scripts/test-type-rust-pagination.ts
node scripts/test-type-rust-pagination-browser.mjs
node scripts/test-type-rust-math.ts
node scripts/test-type-rust-math-browser.mjs
node scripts/test-draw-rust-routing.ts
node scripts/test-draw-rust-routing-browser.mjs
node talk/tests/runtime-parity.mjs
node mail/tests/runtime-threads-parity.mjs
node scripts/test-mail-rust-search.ts
node scripts/test-mail-rust-search-browser.mjs
node scripts/test-mail-rust-mime.ts
node scripts/test-mail-rust-mime-browser.mjs
node scripts/test-talk-rust-text.ts
node scripts/test-talk-rust-text-browser.mjs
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

Measured local build on 2026-12-02 (KiB rounded, excluding later user assets):

| App | Own WASM | Single compressed HTML |
| --- | ---: | ---: |
| slides | 240 KiB | 799 KiB |
| spaces | 464 KiB | 699 KiB |
| dash | 835 KiB | 1072 KiB |
| type | 553 KiB | 592 KiB |
| draw | 423 KiB | 371 KiB |
| form | 299 KiB | 305 KiB |
| talk | 398 KiB | 354 KiB |
| mail | 480 KiB | 419 KiB |

The four new engines were rechecked after integration and rebuilding all eight
payloads. Their packaged browser workflows, all eight offline app loads and
32 payload-isolation negative variants passed. CI registration passed 2,828
checks. The static Nginx export was refreshed and the native HTTP/CDP runner
verified the English hub, eight own-module apps, slides edits/presentation,
Word chooser/import/history/save and Excel chooser/edit/full source-package
retention including chart/image/comment/VML/table and opaque VBA bytes.

The integrated workspace passed 106 native Rust tests and strict clippy, all
eight app typechecks (TypeScript 5.8 and native 7), builds and shell gates,
actual embedded ABI/host/differential fixtures, eight offline browser loads and
packaged-payload isolation with 32 negative variants. The formula engine passed
8,901 differential/boundary checks; its trusted browser edit/undo/save/reopen
flow is covered by the dedicated packaged-editor rig. Finite numeric
comparisons allow a relative tolerance of 1e-12; signed zero, errors and their
diagnostics are checked exactly.

Type passed 4,854 layout/pagination checks, a 157-page real-font/footnote browser
comparison, DOCX import/review/undo/save/reopen (45) and password flows (52).
Draw passed 55,294 differential assertions including 4,800 generated routes,
137 packaged routing checks and the complete editor interaction rig (174).
These include unavailable/lost-reply recovery separately from normal execution.

The subsequent view/text migration passed 2,605 dash filter/access-order
checks and four dropped native replies without callback replay. Its packaged
checkbox/search/rank/multi-sort proof reported 545 Rust calls and zero
compatibility calls, with unchanged document JSON and existing view/data undo
behavior. Spaces passed 8,962 native query checks across five time zones,
72 packaged filter/calendar/history/recovery checks, 1,676 original model
checks, 10,267 index assertions and 111 existing fields UI checks. Mail passed
17,495 search checks, real packaged search/body-index/scoped reader interaction,
and its real loopback reader/security checks. Talk passed 12,197 exact text
comparisons, 33 packaged formatting/mention/search/edit/save/recovery checks,
the existing full 191-check browser suite, 166 model checks and 43 Markdown
export checks. Ordinary cases assert actual native execution separately from
explicit budget, unavailable-engine and legacy-comparator recovery controls.

The static export was refreshed and exercised through local Nginx: all eight
HTTP app links, English default, one own module per editor, slides presentation
and persisted language, actual Word chooser/import and original Excel
chart/image/comment/VML/table/macro retention passed. The deployed directory
contains browser files and a checksum manifest; no Node service is involved.
`check.mjs --affected` selects zero local steps on Windows because its reached
fast jobs require Linux. The explicit checks above were run independently;
this is not a claim that the Linux release sweep or other browser engines ran.

The next feature update added type password protection/offline unlock (52
browser checks), draw page/selection PNG (nine actual downloads with pixel
checks), and dash sparse/canvas XLSX export (30 OOXML checks, 25 browser checks,
including whole-workbook replacement). These reuse the browser's APIs and
existing format writers; they introduce no extra WASM payload.

Mail now embeds 360 English/Simplified Chinese UI keys, switches language
without losing document/history/search/reader state, and disposes old view
subscriptions and timers. Native modal dialogs and a controlled focusable
message body fix the link action and keyboard reader issues. The existing full
reader rig reaches 68/70 on local Chrome 157: opaque-frame image request
interception records zero requests instead of two, and the 5,000-message render
measures 162 ms against a 150 ms threshold. The untouched pre-search-port file
also fails both assertions (169 ms for rendering). These checks remain unchanged.
A separate real loopback-server browser rig
verifies the two actual image requests, no tracker/CSS request, one-render
consent and keyboard scrolling without DevTools request interception. The
mail calendar browser rig passes 39/39. Full UI suites are therefore not
reported as universally green. The spaces chrome rig also has a
pre-existing button-height assertion (31 px measured against 30 px expected);
the relevant UI/CSS sources are unchanged by the index/query ports. Its actual offline
index workflow passed link/backlink edits, nested page navigation and undo/redo,
without page errors. Mobile/native host builds were not run for this change.

Word import and Excel source-package preservation subsequently passed the
actual offline editor flows, including saved-file reopening, embedded images,
original chart/image/comment/table/VML bytes and opaque XLSM macro bytes.
Dash whole-document replacement also re-adopts its collaboration state before
new edits; a stale session previously reordered imported columns and prevented
safe export. Native CDP checks now cover these key Word and Excel flows without
Playwright or a Node driver. The broader historical rigs remain unchanged.
