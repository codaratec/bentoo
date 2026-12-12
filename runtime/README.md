# bentoo app runtimes

A Rust workspace with eight independently compiled app modules. Shared source
in `core/` is an `rlib`, not a ninth combined WebAssembly payload. Each app
under `apps/` owns a `cdylib`, its capabilities and its app-specific operations.
There is one workspace lockfile. Sharing source does not cause one app to load
another app's module.

The common document state and history engine stores complete JSON
objects without an app schema, preserving unknown fields and nested values.
It does not generate a `docId`, render documents, access the network, or save
files. Only the slides crate includes slide view reconciliation and navigation;
those operations and their implementation are absent from the other seven
modules. The existing JavaScript app still owns editing controls,
validation, UI events, timestamps, persistence and synchronization.

## Build and test

Requires Rust 1.90 or newer. No wasm-bindgen CLI is required.

```sh
rustup target add wasm32-unknown-unknown
cargo fmt --manifest-path runtime/Cargo.toml --check
cargo test --manifest-path runtime/Cargo.toml --workspace --locked
node scripts/build-runtime.mjs --all
node scripts/build-runtime.mjs --check
node runtime/tests/apps.mjs
node runtime/tests/abi.mjs
```

Artifacts are `runtime/target/wasm32-unknown-unknown/release/bentoo_<app>_runtime.wasm`,
where `<app>` is `slides`, `spaces`, `dash`, `type`, `draw`, `form`, `talk` or
`mail`. Build just one with `--package bentoo-<app>-runtime` instead of
`--workspace`. No `bentoo_runtime.wasm` is produced. App builds read their own
`<app>/src/runtime-bytes.generated.ts`, never another application's payload.
`apps.mjs` verifies all eight embedded binaries, independent identity and history, absence of imports,
and rejection of slides operations by other apps. `abi.mjs` exercises the
slides module's unchanged raw ABI and document protocol, including the
existing float round-trip and view/navigation differential fixtures. It uses
the embedded slides bytes by default; pass a raw `.wasm` path to test a direct
Cargo build instead. The source-hash check rejects stale embedded binaries.

Native users call `bentoo_<app>_runtime::runtime()` for an app-configured
`bentoo_runtime_core::Runtime`, then `dispatch_json(&bytes)` or
`dispatch(serde_json::Value)`. `cargo test` at the virtual workspace root runs
all members: the original 14 history tests moved to core, and the original
eight view tests moved to the slides crate.

An app extends operations with `AppConfig.dispatch`, an optional
`fn(&serde_json::Value) -> Option<serde_json::Value>`. Return `None` for an
unknown operation; recognized operations return the complete JSON success or
error reply. Keep new operations in the app's namespace, such as `form.*`,
and list only implemented capabilities in `AppConfig.features`. Core handles
capabilities itself and rejects `view`/`navigate` for every non-slides config
before calling an app dispatcher. Each app invokes
`bentoo_runtime_core::export_runtime!(crate::runtime())` once; this shares
the checked allocation implementation while exporting functions from that
app's own cdylib. App modules must not be added to core.

## JSON protocol 1

Each request is one JSON object. Successful state operations return
`{ok:true,handle,doc,undoDepth,redoDepth,historyBytes}`. An unavailable undo/redo returns
`doc:null` and leaves the current document unchanged. Failures return
`{ok:false,error:{code,message}}`; validation finishes before state changes.

| Request | Effect |
| --- | --- |
| `{op:"capabilities"}` | Returns `protocol:1`, `app:"<app>"`, `name:"bentoo/<app>/runtime"`, implemented `features`, `language:"rust"`, crate version and limits. |
| `{op:"create",doc}` | Opens a document, returning a new nonzero handle and its full JSON. |
| `{op:"get",handle}` | Returns the current complete document and history depths. |
| `{op:"history",handle,stack:"undo"\|"redo",index}` | Reads one stored snapshot without changing state or history. Index 0 is the oldest snapshot. |
| `{op:"replace",handle,doc,checkpoint?:true}` | Imports content, keeping the current live identity. Takes a checkpoint by default. |
| `{op:"commit",handle,doc,checkpoint?:false}` | Installs a complete locally edited document, including legitimate live identity changes. Does not checkpoint by default. A changed value invalidates redo. |
| `{op:"checkpoint",handle,doc?}` | Optionally synchronizes the current live document, then snapshots it before an edit and clears redo. |
| `{op:"reconcile",handle,doc}` | Synchronizes live state, including identity, without modifying either history stack. Use before undo/redo when browser code mutated its document in place. |
| `{op:"undo",handle}` / `{op:"redo",handle}` | Restores content while keeping current live identity. |
| `{op:"dispose",handle}` | Removes the document and history; returns `{ok:true,handle}`. Handles are never reused within an instance. |

Identity means `docId`, `collab`, `readonly` and `template`, mirroring
`kernel/src/docfields.ts`'s `FROM_LIVE`. When a live field is absent, a restore
removes the snapshot's field too; explicit JSON null stays null. `commit` and
`reconcile` accept authorized changes such as a duplicate's new identity,
sharing changes or a new file mode. `replace`, `undo` and `redo` cannot bring
back old identity or credentials. This engine validates only the document's
object shape; the app must apply its existing untrusted input gate first.

A typing group is `checkpoint` followed by multiple `commit` calls with the
default `checkpoint:false`. One undo then restores the state before the group.
Use `commit` with `checkpoint:true` for an atomic single edit. Both history
stacks are limited to 100 snapshots per handle. History retains compact JSON
strings, like the original browser store, rather than a full `serde_json::Value`
allocation tree for every entry; the current document remains a `Value`.
Assets are included in each full snapshot. Checkpoint serializes the current
document; undo/redo and `history` parse the selected trusted string before
changing any state. This describes the storage migration, not a performance
guarantee. `serde_json`'s `float_roundtrip` feature preserves finite f64 bit
patterns through decimal JSON and history parsing. `reconcile` is a trusted synchronization operation,
not a replacement for a user's new edit, which should invalidate redo.

The read-only `history` operation returns the snapshot's original full `doc`,
`handle`, `undoDepth`, `redoDepth` and `historyBytes`. It does not replace snapshot identity
with the current document identity. Invalid stack names, negative/noninteger
indices and indices outside the chosen stack return errors and leave both
history stacks untouched. Reading indices from 0 up to depth minus one exports
each stack in its `VecDeque` order, from oldest to newest. `historyBytes` is the
sum of UTF-8 byte lengths of the JSON strings in both history stacks, excluding
the live document and allocator/container overhead. State replies and history
getter replies share this metadata so the host can enforce a cumulative history
budget before taking another checkpoint.

The JavaScript host can preflight document JSON before opening it in wasm.
Its compatibility policy may select JavaScript for a document above 16 MiB,
nesting depth 96, a cumulative history budget of 32 MiB, or isolated UTF-16
surrogates; these are host limits, not extra schema restrictions in this
crate. If a document grows past those limits while editing, the host can read
the live document and export each history snapshot individually with `history`
before switching its backend, preserving every undo/redo entry. Exporting
one item per request avoids serializing all 100 snapshots into a single reply.
Only dispose the old handle after migration succeeds. The raw ABI's buffer
allocation cap remains 64 MiB; serde_json's parser also has its own recursion
limit, so a host must perform its compatibility preflight before dispatch.

## Slides-only view operations

These stateless operations need no handle and do not create or mutate stored
documents. The caller should send a projection containing slide ids, element
ids, `stateOf` and `hidden`, so images and other assets are not copied just to
compute navigation. A full document is also accepted.

```js
{op: 'view', doc: {slides: [{id: 'a', elements: [{id: 'title'}]}]},
 before: {slideIds: ['a'], currentIndex: 0, currentId: 'a'},
 preferred: {slideIds: ['a'], currentIndex: 0, currentId: 'a'}, // optional: defaults to before
 selection: ['title'], hoverPreview: null} // hoverPreview is optional
// -> {ok: true, view: {currentIndex: 0, selection: ['title'],
//      currentChanged: false, selectionChanged: false, clearHover: false}}

{op: 'navigate', doc: {slides: [{id: 'a'}, {id: 'b', hidden: true}, {id: 'c'}]},
 index: 0, dir: 1}
// -> {ok: true, index: 2}
```

`view` matches `slides/src/store.ts`'s `reconcileView`: preserve the preferred
slide id if it survives, then try the next surviving neighbour, then the
previous, then clamp the preferred index. Duplicate slide ids use the last
matching position, like JavaScript `Map`; selected element ids are filtered
in order without deduplicating them. Changing current slide clears selection
and asks the caller to clear hover. With no slides, the index is 0; an absent
current id remains distinguishable from explicit null when computing change.

`navigate` without `dir` clamps `index` exactly like `goTo`, without rounding.
With `dir:1` or `dir:-1`, `index` is the current integer index and it finds the
next linear slide. Like `model.ts`'s `inLinearFlow`, both `stateOf` and `hidden`
must be falsey; `unnumbered` and presentation numbering settings have no
effect. No candidate leaves the index unchanged. The caller remains
responsible for clearing selection/hover and emitting UI events if it moves.

## Draw spatial index

Only the draw module exposes `spatial-grid`. Its `draw.grid.create` operation
takes optional `cell` and returns a `grid` handle; `set` takes `grid,id,box`,
`delete`/`get` take `grid,id`, `query` takes `grid,box`, and `clear`/`dispose`
take `grid`. Query returns sorted `ids`; get returns a normalized `box` or
null. Handles are monotonically allocated inside each WASM instance. This
app-local registry is separate from document/history handles.

The implementation retains the original uniform-grid index, 4096-cell
oversize path, inclusive edges, negative sizes and UTF-16 id ordering.
`draw/src/spatial.ts` uses these operations for the existing canvas and
scene callers. It keeps copied coordinates as a recovery projection. Any
unsupported input, unavailable host or failed operation rebuilds the complete
original JS index once, including an edit whose response was lost, then uses
that backend for the remaining lifetime of the grid. Nonfinite values,
negative zero and isolated UTF-16 surrogates retain the JS behavior.

Resources are released by `FinalizationRegistry`; hosts without it use JS.
Before inserting, the Rust registry checks cumulative limits of 100,000
entries and 32 MiB of conservatively estimated index allocations, counting
cell memberships and copied ids as well as entries. It caps live grids at
4096. Reaching a limit changes no Rust state and triggers the complete JS
recovery path. These are compatibility thresholds, not document limits.
`node runtime/tests/draw-spatial.mjs` exercises the actual module and wrapper
against the original JS grid, including response-loss recovery and budgets.

## Raw WebAssembly ABI

The wasm exports its linear `memory` and four functions:

- `bentoo_alloc(len:u32) -> u32`: allocate a zeroed byte buffer; returns 0 for
  zero length, requests over 64 MiB or allocation failure.
- `bentoo_dispatch(ptr:u32,len:u32) -> u32`: read a request from a live buffer
  returned by `bentoo_alloc`, without freeing it; return a newly allocated JSON
  reply buffer, or 0 if the reply cannot be allocated. Reads are valid only
  for the allocation's exact pointer and length.
- `bentoo_result_len() -> u32`: byte length of the most recent dispatch reply;
  0 on reply allocation failure. Earlier reply buffers remain allocated.
- `bentoo_free(ptr:u32,len:u32)`: free an allocation with its original length.
  Invalid pointers, wrong lengths and repeated frees are ignored.

The caller owns both input and output buffers and must free them separately.
Encode/decode UTF-8 with `TextEncoder` / `TextDecoder`. Recreate typed-array
views after any wasm call that can grow memory; existing views can detach.
Use one synchronous dispatch at a time per module instance, and copy the
reply bytes before freeing them. A malformed JSON request or unknown buffer
returns an ordinary JSON error. This ABI executes no code supplied in JSON.

This crate is a state/history core, not a claim that every app or editor UI
has been migrated to Rust. The app's runtime facade and browser integration
must be verified separately.
