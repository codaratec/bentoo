<p align="center">
  <a href="https://bento.page" title="bento.page — try it in your browser">
    <img src="docs/assets/bento-logo.svg" alt="bentoo" width="96" height="96">
  </a>
</p>

# [bentoo — the office suite that fits in a file](https://bento.page/)

**This PowerPoint alternative is a single HTML file.** A bentoo deck carries
its own viewer, presenter, and editor inside the document — open it in any
browser, edit it, present it, send it. The person you send it to needs
nothing: the file *is* the software.

**Try it in 10 seconds:** open [bento.page/slides](https://bento.page/slides)
— that's the entire app, running on a starter deck that doubles as the
feature tour. Or grab a designed template from the
[gallery](https://bento.page/) and make it yours.

**Download the app:** grab the single `Bento_Slides.bento.html` from the
[GitHub Releases](https://github.com/nyblnet/bento/releases) page or straight
from [bento.page](https://bento.page/releases/slides/Bento_Slides.bento.html)
(no account, no installer). Open it in any modern browser and it *is*
the editor. Save, and it rewrites itself with your deck inside.

## Why this exists

Office documents used to be things you *had*. Now they're things you rent —
locked in someone's cloud, behind someone's login, readable only while a
company keeps its servers on. bentoo takes the other path:

- **One file, forever.** Deck, fonts, images, charts, animations, and the
  full editor travel together. A copy from 2026 will open in 2036.
- **View-source honest.** Your data sits in a plain, readable JSON block at
  the top of the file. No binary formats, no lock-in, no archaeology.
- **It saves itself.** The file rewrites its own data block on save (File
  System Access API, with a download fallback). No app to install, ever.
- **Local-first, provably.** Flip on Offline mode and nothing leaves your
  machine — updates and collaboration are hard-blocked, and the app says so.

## What's inside

| Feature | Description |
|---|---|
| **Morph presenting** | Elements that share an id animate between slides — position, size, color, even gradients. Duplicate a slide, rearrange, and the motion designs itself. |
| **Live collaboration** | E2EE (AES-GCM) with keys that live in your file, never on a server. The file itself is the invitation: anyone who opens a copy joins. Offline edits merge back precisely — our own CRDT, character-level text merging included. |
| **A blind relay** | The optional sync relay ([`server/sync-worker/`](server/sync-worker/)) stores ciphertext and learns nothing. Read the source; it's about one file. |
| **Charts, built in** | Bar / line / pie / scatter drawn by our own dependency-free engine, live during presentations: tooltips, zoom, and data that morphs when a bar chart becomes a pie. |
| **Designed for AI** | The document is plain JSON in the file, so agents edit `.bento.html` files in place and chatbots round-trip the JSON (`window.bento.loadDoc`). See [docs/agents.md](docs/agents.md). |
| **Signed self-updates** | Releases are ECDSA-signed and offered in-app. Updating writes a *new* file — the old one stays as your rollback. No server ever touches your documents. |
| **Everything else** | Speaker view, comments, layouts, hidden interactive states, hover reveals, motion paths, PDF export, page sizes and a multilingual interface in one self-contained shell. |

## Use it with AI

Because the document is plain JSON living in one plaintext block near the top
of the file, any assistant that can read and write a file can edit your deck —
no plugin, no API. Two ways in:

- **File harnesses** edit the `#bento-doc` JSON in place:
  [Claude Code](https://claude.com/claude-code), Cursor, Aider, or any agent
  with filesystem access. Claude Code users get a packaged `bento-slides`
  skill (installable from this repo's plugin marketplace: `/plugin marketplace
  add nyblnet/bento`) that even downloads the latest bentoo app by itself.
- **Chat round-trip** for any chatbot: copy the document JSON out (*Save →
  Copy document JSON*), let the assistant rewrite it, paste it back.

**It works fully offline with local open-weight models** — point
[Ollama](https://ollama.com), llama.cpp, or LM Studio at the deck and nothing
leaves your machine. The agent guide is a single page you can drop into any
model's context: [bento.page/agents.md](https://bento.page/agents.md) (also in
this repo at [docs/agents.md](docs/agents.md)).

## Architecture in one paragraph

`slides/src/model.ts` defines the JSON document model; one renderer
(`render.ts`) draws it for the editor canvas, thumbnails, and present mode
(Reveal.js drives navigation; morphs are computed from the model, not the
DOM). Animation is an in-house engine (`anim.ts`), charts are in-house
(`charts.ts`), collaboration is an in-house CRDT (`sync/crdt.ts` — pure
data, fuzz-tested by `scripts/test-sync.ts` across hundreds of thousands of
convergence checks). The runtime is compressed with the document block
left as plaintext so old files and outside tools can always splice it. The
deep dive: [docs/architecture.md](docs/architecture.md).

## Security model, honestly

- Collab keys are minted client-side at document creation and live only in
  the file. Possession of the file = membership; "Rotate keys" = revocation.
- The relay sees: ciphertext, connection timing, and a hash of the room key.
  It cannot read content, names, or structure.
- Presence names are claims, not proofs — fine within a shared-key room;
  enterprise identity would need signed frames (designed, not built).
- Update checks fetch a static manifest and send nothing about you or your
  document. Signature + hash + version monotonicity are verified in-app.
- Known trade-offs: undo during live collab is snapshot-based and can revert
  a collaborator's concurrent edit to the same property; editing is
  desktop-first (phones view and present well).

## Rust runtime and languages

The product is now named **bentoo**. Each of the eight apps embeds its own
independent Rust/WASM module. Existing DOM editors and several business engines
still use TypeScript; see [the migration status](docs/RUST-RUNTIME.md).
The interface defaults to English and retains the existing language catalogs,
language picker and saved preferences.
Local single-file builds also produce `slides/dist-single/bentoo_slides.bento.html`;
the existing published upstream download URLs and legacy filenames remain valid.

## Preview all eight apps locally

After building the app shells, run
`cargo run --release --locked --manifest-path tools/bentoo-cli/Cargo.toml -- serve` from the
repository root and open `http://127.0.0.1:4174/`. The local launcher links to
documents, spreadsheets, presentations, notes, diagrams, forms, mail/calendar
and chat. It supports English and Simplified Chinese, with English by default.
See [implemented features and known gaps](docs/FEATURES.md) and the
[launcher instructions](home/local-preview/README.md).

## Build from source

Online hosting uses static HTML and each app's embedded WASM; no Node server
runs in production. The migration goal now also removes Node from build,
testing, CI and release workflows; the historical runner/release chain still
needs migration with its regression coverage preserved.
See [static deployment](deploy/static/README.md).

Use the native Rust CLI for the eight office applications. This build path
requires Rust/Cargo and the WASM target; it does not require Node.js or npm.
The CLI downloads checksum-pinned native tools and browser source packages.

```sh
rustup target add wasm32-unknown-unknown
cargo build --release --locked --manifest-path tools/bentoo-cli/Cargo.toml
tools/bentoo-cli/target/release/bentoo build --all
tools/bentoo-cli/target/release/bentoo check --all --browser
tools/bentoo-cli/target/release/bentoo serve --port 4174
```

On Windows use `bentoo.exe`; the browser check needs Chrome/Chromium. See
[native build instructions and remaining migration work](docs/NODE-FREE.md).
For a source watcher and local single-app preview, run
`tools/bentoo-cli/target/release/bentoo dev --app slides --port 5199`.
Successful rebuilds offer a full refresh; save open edits before refreshing.
The selected Rust toolchain also supplies rustfmt and Clippy. Run the finite
native Rust gates directly after building the CLI:

```sh
tools/bentoo-cli/target/release/bentoo rust-tests --suite cli --json
tools/bentoo-cli/target/release/bentoo rust-gates --suite ci-core --json
```

`rust-tests` retains 35 individual CLI-package Cargo contracts, including the
native development browser test. `rust-gates`
adds four reviewed suites (`cli-fmt`, `cli-clippy`, `runtime`, `ci-core`); the
core suite preserves the complete five-command Cargo CI sequence, including
all nine runtime libraries' unit and actual rustdoc phases. Physical tools,
configuration, source and compiler-artifact evidence are checked throughout.
Nested Cargo dispatch through `native-check` remains Windows-only; unsupported
Unix ownership stays visibly blocked. The original Node-denial guard remains
a separate CI assertion. These gates do not approve a release or establish
that the entire Node migration is complete.

The packaged save-queue check is native too:
`tools/bentoo-cli/target/release/bentoo test-save-browser --all` needs Chrome
and locally built `spaces`/`slides` shells, and keeps the original Playwright
wrappers as pinned source evidence without loading Node or Playwright. The
slides audience/reader write-gate has the same treatment through
`tools/bentoo-cli/target/release/bentoo test-slides-audience-gate-browser`.
Typed-backslash commit behavior is covered by
`tools/bentoo-cli/target/release/bentoo test-slides-backslash-browser`,
bullet indentation by `bentoo test-slides-bullet-indent-browser`, space-preserving
paste by `bentoo test-slides-paste-spaces-browser`, typed and pasted URLs by
`bentoo test-slides-autolink-browser`, the ⌘K command palette by
`bentoo test-slides-command-palette-browser`, editor hints by
`bentoo test-slides-hints-browser`, paint-layer stacks by
`bentoo test-slides-stacks-browser`, hover and copy-drag by
`bentoo test-slides-drag-copy-browser`, inspector scrub coverage by
`bentoo test-slides-scrub-coverage-browser`, press-drag handoff by
`bentoo test-slides-press-handoff-browser`, inspector segmented controls by
`bentoo test-slides-segmented-browser`, selection handles by
`bentoo test-slides-handles-browser`, shortcuts-dialog layout by
`bentoo test-slides-help-sheet-browser`, inspector copy wording by
`bentoo test-slides-copy-browser`, laser-pointer release by
`bentoo test-slides-laser-release-browser`, toolbar tools and Select-only
marquee by `bentoo test-slides-select-tool-browser`, Figma-style paint rows by
`bentoo test-slides-figma-paint-browser`, clipboard paste position by
`bentoo test-slides-paste-position-browser`, inspector information architecture
by `bentoo test-slides-inspector-tabs-browser`, inspector column fit in every
language by `bentoo test-slides-inspector-look-browser`, inspector craft and
control fit by `bentoo test-slides-ux-craft-browser`, polish pass three by
`bentoo test-slides-polish3-browser`, morph construction by
`bentoo test-slides-ux-morph-browser`, brand tokens and components by
`bentoo test-slides-ux-brand-browser`, component and token flows by
`bentoo test-slides-components-browser`, inspector behaviour by
`bentoo test-slides-ux-inspector-browser`, paint end to end by
`bentoo test-slides-paint-browser`, one-letter tools and the path bar by
`bentoo test-slides-insert-tools-browser`, canvas interaction by
`bentoo test-slides-ux-canvas-browser`, speaker notes pane by
`bentoo test-slides-notes-pane-browser`, dash chrome bar, menus, sharing,
language and phone layouts by `bentoo test-dash-chrome-browser`, dash grid
gestures, copy marks and point mode by `bentoo test-dash-gestures-browser`,
dash first-run boot, locale sweep, formula dialog and keyboard traversal by
`bentoo test-dash-firstrun-browser`, form password protection, envelope saves
and copies by `bentoo test-form-password-browser`, draw PNG export pixels,
budgets and password gating by `bentoo test-draw-png-browser`, identity-sealed type
boot, neutral title and refusal by `bentoo test-type-sealed-browser`, sealed and
unsealed dash workbook saves and IndexedDB plaintext scans by
`bentoo test-dash-sealed-browser`, slides' sealed-boot left-over plaintext purge
and store guards by `bentoo test-slides-sealed-guards-browser`, spaces'
identity-seal and password-space IndexedDB, title and recovery-off regressions by
`bentoo test-spaces-sealed-browser`, pivot and chart regressions by
`bentoo test-dash-pivotchart-browser`, type password envelopes and gates by
`bentoo test-type-password-browser`, type print-frame inertness and CSP
inheritance by `bentoo test-type-printframe-browser`, mail invitation cards by
`bentoo test-mail-invite-browser`, the outgoing token guard across every way
out by `bentoo test-mail-outgoing-browser`, the calendar view by
`bentoo test-mail-calendar-browser`, the canvas XLSX export/import path by
`bentoo test-dash-xlsx-canvas-browser`, CSS colour egress across every
schema field and surface by `bentoo test-slides-css-egress-browser`,
hostile-mail reader isolation and image consent by
`bentoo test-mail-reader-browser`, slides Chrome polish by
`bentoo test-slides-chrome-polish-browser`, and screen/model editor integrity
over randomized real keystrokes by `bentoo test-type-fuzz-browser`, and the
bento/id sign-in host popup protocol, mutants and off-box rp boundary by
`bentoo test-signin-host-browser`,
and the encrypted device grants and IndexedDB/memory mail cache by
`bentoo test-mail-cache-browser`,
People-panel identity tiers and presence key proofs by
`bentoo test-slides-people-tiers-browser`,
outside-edit disk-change
choices by `bentoo test-slides-disk-change-browser`, multi-thumbnail slide
copy by
`bentoo test-slides-copy-slides-browser`, Shift-selection and touch tap by
`bentoo test-slides-shift-select-browser`, under-specified document boot by
`bentoo test-slides-minimal-doc-browser`, line-start caret visibility by
`bentoo test-slides-caret-ring-browser`, shortcuts-dialog search and focus by
`bentoo test-slides-shortcuts-ui-browser`, topbar stability by
`bentoo test-slides-topbar-stable-browser`, table style recovery by
`bentoo test-slides-table-nostyle-browser`, sidebar click stability by
`bentoo test-slides-sidebar-click-browser`, saved preview tiers by
`bentoo test-slides-preview-tiers-browser`, font JSON import/undo lifecycle by
`bentoo test-slides-font-lifecycle-browser`, numeric-label scrubbing by
`bentoo test-slides-scrub-browser`, PowerPoint converter links by
`bentoo test-slides-import-link-browser`, slide-2 connector routing by
`bentoo test-slides-connectors-browser`, recovery-off notice by
`bentoo test-slides-recovery-off-browser`, embedded font weights by
`bentoo test-slides-font-weight-browser`, cancelled-save recovery by
`bentoo test-slides-save-recovery-browser`, colour-swatch egress gating by
`bentoo test-slides-swatch-egress-browser`, Reveal preview-overlay isolation by
`bentoo test-slides-reveal-preview-browser`, markdown code fences by
`bentoo test-slides-code-fence-browser`, Ghost Cut by
`bentoo test-slides-ghost-cut-browser`, the colour popover by
`bentoo test-slides-color-popover-browser`, vector booleans by
`bentoo test-slides-booleans-browser`, the top-bar grid, contrast and
listener/observer leak checks by `bentoo test-slides-topbar-browser`,
math-morph symbol travel by `bentoo test-slides-math-morph-browser`,
Alt-hover measuring by `bentoo test-slides-measure-browser`, Save a copy and
recovery banners by `bentoo test-slides-save-copy-browser`, and native SVG
export by `bentoo test-slides-svg-export-browser`, people-panel key proof by
`bentoo test-slides-people-keyproof-browser`, the phone-width Share popover by
`bentoo test-slides-share-pop-phone-browser`, speaker-view link safety by
`bentoo test-slides-speaker-links-browser`, encrypted-deck open and round-trip
by `bentoo test-slides-encrypted-open-browser`, and
code-run end-of-line typing by `bentoo test-slides-code-run-exit-browser`,
empty inspector sections by `bentoo test-slides-empty-fold-browser`,
formatting-bar list indentation by `bentoo test-slides-fmtbar-indent-browser`,
hover stability by `bentoo test-slides-hover-steady-browser`, rounded-table
overflow by `bentoo test-slides-table-radius-browser`, and
sidebar drop-to-end by `bentoo test-slides-sidebar-drop-end-browser`,
steady chrome by `bentoo test-slides-steady-chrome-browser`, typed lists by
`bentoo test-slides-typed-list-browser`, element locking by
`bentoo test-slides-lock-browser`, the canvas HUD and Layers indicators by
`bentoo test-slides-hud-browser`, the code typewriter by
`bentoo test-slides-typewriter-browser`, auto-layout frame drops by
`bentoo test-slides-frame-drop-browser`, saved document layout and restore
gating by `bentoo test-slides-doc-layout-browser`, sealed window titles by
`bentoo test-slides-sealed-title-browser`, auto-layout frames by
`bentoo test-slides-frames-browser`, render-review fixes by
`bentoo test-slides-render-fixes-browser`, top-bar IA and menus by
`bentoo test-slides-menus-ia-browser`, the Export section by
`bentoo test-slides-export-section-browser`, Layers grouping by
`bentoo test-slides-layer-groups-browser`, and speaker popup layout by
`bentoo test-slides-speaker-layout-browser`, chrome rulings by
`bentoo test-slides-chrome-rulings-browser`, field styling by
`bentoo test-slides-fields-browser`, inspector finish features by
`bentoo test-slides-finish-browser`, and editor-UI fixes by
`bentoo test-slides-ui-fixes-browser`, chart tooltip swatch sanitization by
`bentoo test-chart-tooltip-browser`, picture fit/radius styling by
`bentoo test-image-style-browser`, dash conditional colours by
`bentoo test-dash-colours-browser`, and dash grid attributes by
`bentoo test-dash-attrs-browser`, the dash password gate by
`bentoo test-dash-gate-browser`, dash dates and times by
`bentoo test-dash-dates-browser`, the dash Rust WASM filter by
`bentoo test-dash-rust-filter-browser`, spaces password encryption by
`bentoo test-spaces-encrypted-browser`, dash entry parsing by
`bentoo test-dash-entryparse-browser`, and the dash Rust WASM pivot by
`bentoo test-dash-rust-pivot-browser`, live-edit style sanitization by
`bentoo test-live-edit-styles-browser`, the spaces Rust calculator by
`bentoo test-spaces-rust-calc-browser`, saved-file live session reopen by
`bentoo test-type-reopen-browser`, spaces regional Rust queries by
`bentoo test-spaces-rust-query-browser`, type SVG/footnote sink sanitization by
`bentoo test-type-sinks-browser`, and dash light/dark field and focus-ring
styling by `bentoo test-dash-fields-browser`, Rust pagination fidelity by
`bentoo test-type-rust-pagination-browser`, type field styling by
`bentoo test-type-fields-browser`, context-sensitive dash properties by
`bentoo test-dash-panel-context-browser`, inspector scrub arithmetic by
`bentoo test-slides-inspector-scrub-browser`, stacked-element picking by
`bentoo test-slides-pick-layer-browser`, and Rust formula typesetting by
`bentoo test-type-rust-math-browser`, spaces field styling by
`bentoo test-spaces-fields-browser`, slides inspector colour/section/scrub
behaviour by `bentoo test-slides-inspector-fixes-browser`, slides paint
layers and morph by `bentoo test-slides-morph-render-browser`, packaged dash
Rust formulas by `bentoo test-dash-rust-formula-browser`, real slides Rust
history and locale persistence by `bentoo test-rust-runtime-browser`, and the
pinned-CSP boot refusal backstop by `bentoo test-csp-boot-browser`, SVG
sanitizer policy by `bentoo test-svgsafe-policy-browser`, and spaces
crash-recovery banners and recovery-off notices by
`bentoo test-spaces-recovery-browser`, packaged talk offline boot and saved
reopen by `bentoo test-talk-boot-browser`, all eight packaged apps' offline
startup by `bentoo test-rust-suite-browser`, and mail live language switching
by `bentoo test-mail-i18n-browser`, QR page hostile-deck isolation by
`bentoo test-qr-page-browser`, mail Rust search by
`bentoo test-mail-rust-search-browser`, hostile mail boot by
`bentoo test-mail-boot-browser`, mail reader loopback image consent by
`bentoo test-mail-reader-local-browser`, draw Rust connector routing by
`bentoo test-draw-rust-routing-browser`, the draw boot round trip and drag by
`bentoo test-draw-boot-browser`, real outside-edit file-handle guards by
`bentoo test-disk-change-browser`, and talk Rust message text by
`bentoo test-talk-rust-text-browser`, and mail real chooser/MIME/composer flow by
`bentoo test-mail-rust-mime-browser`, mail standalone HTML sanitizer by
`bentoo test-mail-sanitize-browser`, and slides agent-safe reads by
`bentoo test-slides-agent-reads-browser`, Word DOCX import by
`bentoo test-type-docx-browser`, tracked stylesheet brace balance by
`bentoo test-css-balance`, and tooltip key-chip classification by
`bentoo test-slides-hint-keys`, shell payload fingerprints by `bentoo test-apphash`,
size budgets by `bentoo test-spaces-size`, and slides translation coverage and
literal/dead-key gates by `bentoo test-i18n-coverage`, `bentoo test-i18n-dead-keys`
and `bentoo test-slides-i18n-literals`, document-index corpus conformance by
`bentoo test-doc-index`, boot-read origin trust by `bentoo test-origin-overrides`,
and lowercase presentation/legacy compatibility by `bentoo test-branding`,
inline-transform tripwire by `bentoo test-anim-inline`, returning-visitor gate
by `bentoo test-return-gate`, encrypted blob substitution guards by
`bentoo test-blobs`, encrypted-title and plaintext-preview veto by
`bentoo test-enc-title`, Temml vocabulary coverage by
`bentoo test-maths-coverage`, WebExtension i18n runtime by
`bentoo test-webext-i18n-runtime`, sealed autosave store backstop by
`bentoo test-store-backstop`, ZIP decompression-bomb caps by `bentoo test-zip-bomb`,
Theme panel code colours by `bentoo test-code-palette`, bento/type localization
coverage by `bentoo test-type-i18n`, and the fail-closed iOS release-history
gate by `bentoo test-check-ios-release-history`, bento/form localization
coverage by `bentoo test-form-i18n`, Android passkey-probe exclusion by
`bentoo test-home-android-probe-excluded`, the sealed-test key-handoff gate by
`bentoo test-seal-gate`, the eight-build local preview suite by
`bentoo test-suite-preview`, rendered media autoplay attributes by
`bentoo test-media-autoplay`, the home launch handle by `bentoo test-home-launch`,
the shell loader's published-app cascade by
`bentoo test-shell-loader-published-browser`, the unsupported-browser notice
by `bentoo test-shell-unsupported-notice-browser`, standalone-shell offline
boot/address rules by `bentoo test-shell-standalone`, the publish deletion gate
by `bentoo test-publish-gate`, identity-based home/web output placement by
`bentoo test-home-web-out`, the apex-site unclicked-redirect crawl by
`bentoo test-home-web-apex-crawl`, the Android legacy-origin inspector by
`bentoo test-home-inspector`, the shared tooltip primitive by
`bentoo test-source-files --test ui-tooltip`, the starter-deck fixed point
and token bindings by `bentoo test-source-files --test slides-starterdeck`,
release-history append/anti-rollback and signing by `bentoo test-release-history`,
and the docstore, sync-inbound-docfields, sync-keyproof, sync-session, sync-show,
sync-snapshot-collab and sync-spaces-session source-file rigs by
`bentoo test-source-files --test NAME`, and the audience-projection,
dash-xlsx-drawings, type-embed, dash-snapshot-collab and dash-sync-inbound
source-file rigs by the same command, plus the audience-embed,
dash-xlsx-style-overlay, webext-saveas, blobs, return-gate,
dash-excel-functions, anim-inline, dash-share, origin-overrides,
dash-xlsx-independent, dash-placed-refs, form-rust-runtime,
dash-session-replace, dash-xlsx-package, dash-xlsx-metadata,
dash-xlsx-roundtrip, type-rust-math, type-rust-pagination,
dash-save-revisions, spaces-save-revisions, dash-recovery, dash-surfaces,
dash-xlsx-edits, statements, dash-spill, type-share, file-handle,
directory, spaces-copytiers, spaces-invite, link, maths-coverage,
type-compare, type-canon, packs, dash-rust-pivot, rust-apps, mail-grants,
form-box, dash-rust-formula, doc-index, form-seal, clipboard, validate, spaces-undo, dash-xlsx-canvas, spaces-gantt, spaces-journal, spaces-md-strict, spaces-roundtrip, spaces-trail, sync-type, sync, dash-sync, dash-canvassync, draw-svg, docstore-port, identityport, type-docx-import-fixtures, gate1, roster, dash-about, dash-canvas, dash-cellprops, dash-chart, dash-comments, dash-filter, dash-functions, dash-panels, dash-pivot, dash-pivotfields, dash-print, dash-sql, dash-story, dash-tabs, type-live, slides-tokens, type-i18n, i18n-coverage, autosave, store-backstop, identity, apphash, publish-gate, slides-people-tiers, disk-change, type-font, offline, slides-links, css-balance, spaces-rust-runtime, talk-rust-text, draw-rust-routing, spaces-rust-calc, mail-rust-search, spaces-agent, blobcache, home-inspector, dash-dates, spaces-rust-query and webext-i18n-runtime source-file rigs.
The bento/type
inline boot and field wiring are covered by `bentoo test-type-boot-browser`,
find opening by `bentoo test-type-find-browser`, and literal-text refusal
messages by `bentoo test-type-cantopen-browser`.

Historical Node-based regression and release orchestration remains unfinished
migration work. `bentoo node-audit --strict` reports that state explicitly.
Releases are cut locally by the
maintainer — see
[docs/RELEASING.md](docs/RELEASING.md).

## Where to read more

- [CLAUDE.md](CLAUDE.md) — the deep architecture + development guide (also what
  AI agents read to work in this repo).
- [docs/architecture.md](docs/architecture.md) — how a `.bento.html` file is
  built, the on-disk format, and the runtime layout.
- [docs/format.md](docs/format.md) — the normative `bento/slides` document-model
  spec (every element type, slide/state/layout shape, and collab fields).
- [docs/collab-design.md](docs/collab-design.md) — the CRDT, E2EE relay, and
  signed-write RBAC design + threat model.
- [docs/agents.md](docs/agents.md) — the document format, for AI agents.
- [CHANGELOG.md](CHANGELOG.md) — the version history.
- **Layout:** `slides/` is the app (source in `slides/src/`);
  `server/sync-worker/` is the blind relay; `docs/` and `scripts/` are the
  guides and build tooling.

Contributions welcome — start with [CONTRIBUTING.md](CONTRIBUTING.md). Found a
security issue? See [SECURITY.md](SECURITY.md).

## Community

- **Questions and help** — [Discussions →
  Q&A](https://github.com/nyblnet/bento/discussions/categories/q-a)
- **Ideas and feature requests** — [Discussions →
  Ideas](https://github.com/nyblnet/bento/discussions/categories/ideas)
- **Built something with bentoo?** — [Show and
  tell](https://github.com/nyblnet/bento/discussions/categories/show-and-tell)
- **Bugs** — [open an issue](https://github.com/nyblnet/bento/issues).
  Security issues go through [SECURITY.md](SECURITY.md) instead, never a
  public issue.

Planning a substantial contribution? Check the pinned **What's in flight**
issue and the open PRs first, and say what you're planning before you build it
— see [CONTRIBUTING.md](CONTRIBUTING.md).

## Roadmap

**bentoo/slides** is the first app — a PowerPoint alternative, shipping now.
**bentoo/spaces** (notes), **bentoo/dash** (sheets & tables) and **bentoo/vault**
follow, each as its own self-contained `.bento.html` distributable. The
current release lives on [bento.page](https://bento.page) and reaches every
existing file through the signed update channel.

## License

bentoo is open source under the [MIT License](LICENSE) — all software here is
MIT, © 2026 The Bento authors, except the bentoo/id directory service in
[`server/directory/`](server/directory/) and its native Rust
[`directory_devvars`](tools/bentoo-cli/src/directory_devvars.rs) port, which
retain [AGPL-3.0-only](server/directory/LICENSE). The native CLI's package
metadata records both component licenses. Bundled runtime components (reveal.js,
Moveable, Selecto) are MIT; the embedded typefaces (Fraunces, Instrument Sans)
are OFL; gallery imagery is public-domain (see
`scripts/gallery-photos/SOURCES.md`). Each component keeps its own license.
