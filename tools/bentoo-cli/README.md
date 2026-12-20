# bentoo native tools

The native CLI builds, typechecks, packs, verifies and serves all eight apps.
It also builds the offline converter and checks the iOS public release-history
floor. These commands do not launch or require Node.js, npm or Python. See
[the workflow and remaining migration boundaries](../../docs/NODE-FREE.md).

From the repository root:

```sh
cargo run --release --locked --manifest-path tools/bentoo-cli/Cargo.toml -- build --all
cargo run --release --locked --manifest-path tools/bentoo-cli/Cargo.toml -- check --all --browser
cargo run --release --locked --manifest-path tools/bentoo-cli/Cargo.toml -- test-runtime --all
cargo run --release --locked --manifest-path tools/bentoo-cli/Cargo.toml -- serve --port 4174
```

Open `http://127.0.0.1:4174/` for the existing English-default launcher and its
language picker. Each card opens its independently built office application.
The server serves the current files; rebuilding an app takes effect on refresh.

`check` requires the current version-2 native build receipt, including actual
staged source/output hashes and the compiled builder recipe. Rebuild the CLI
after changing its sources, then rebuild affected apps. An old HTML or an old
executable cannot pass by typechecking a changed source tree.

`test-runtime` runs 9,727 native Wasmi assertions over the actual eight modules
and packed shells, including every payload-isolation negative control. This
ports three foundational rigs; the historical full collection remains separate.
`node-audit --json` lists that remaining migration work; `--strict` fails while
full regression/release orchestration remains unfinished.

`test-scripts --all` runs 116 original TypeScript regression rigs (88,356
checks) in isolated Chrome module workers, bundled by native esbuild and
driven by Rust CDP. `--list` names the supported rigs; `--test type-math` selects
one. Assertions and fixtures come from the existing scripts unchanged. Worker
exceptions, unapproved process exit, empty/repeated completion, reported skips, missing
logs, log overflow and forbidden network capabilities fail the run. The narrow
CSS import hook is resolved at bundle time; unsupported Node imports fail.
Reports go to the ignored native cache.
Direct calls reject inherited nondefault flags read by the selected original
rigs, including STRICT, seed/step/actor overrides and trace branches. They
cannot silently run the default variant under a caller's custom environment.
The four timezone suites still use explicit --timezone and actual Chrome zones.
Thirty-six reviewed terminal-exit rigs retain their complete original source and
final success exit. Whole-source pins, a private registration capability and a
separate unwind acknowledgement prevent early or caught exits from passing.
One reviewed rig (`savequeue`) runs with the Node event-loop profile: real
timers, the Node 24 global shape, and a manual completion that waits for the
timer queue to become idle. Network and other workers stay refused.
The form seal rig now runs all 132 original checks, including its fixed v1
envelope, frame construction and malformed/canonical encoding controls.
Its read-only byte capability admits UTF-8 and ASCII base64url, bounded to
8 MiB; byteLength remains UTF-8 only. Mutation, reflection, other encodings
and unreviewed byte APIs fail independently even if the script catches them.

`test-source-files --all` runs 283 unchanged source-file rigs (36,050 worker minimum checks).
The pinned `sync-spaces` source is unchanged; only its external
`export { SPACES_SHAPE }` is stripped from the reviewed execution copy, and the
adjustment is reported with the evidence.
Rust snapshots only reviewed Git-visible files; native esbuild supplies each
module's original file URL before bundling. The worker exposes finite UTF-8
reads and declared missing paths, with separately authenticated read/hash/order
evidence. Reviewed directory scopes retain complete actual membership snapshots;
unknown reads, directory options, writes and subprocesses stay blocked.
Neither assertions nor source-file contents are rewritten to make tests pass.
The preview rig retains its encryption veto, hostile markup and historical
PBKDF2 envelope assertions. This covers selected original rigs, not the complete
historical collection.

`model-keys --check` derives the slides format property sets directly from
the TypeScript interfaces using Rust SWC. It checks the complete original
generator's pinned recipe and preserves its exact output bytes. Both native
build modes refuse a stale table. `model-keys --workspace NAME` writes a fresh
review copy; `model-keys --out slides/src/modelkeys.generated.ts` updates the
source table through the retained artifact writer. No JavaScript engine runs
in this generator.

`display-table --check` derives the identity display-name refusal ranges directly
from the complete pinned official Unicode 17.0 data in Rust. It checks the
frozen identity fixture and both generated kernel/desktop tables without
changing them. `--workspace NAME` creates a fresh owned review directory;
`--target kernel|desktop --out FILE` writes one explicitly selected output through
the retained single-link artifact writer. The ordinary generator requires no
Node, browser, platform Unicode library or network. Its independent browser
oracle first checks all native Unicode category classifications against the
official data before running both complete original generators; incompatible
browser Unicode versions receive no equivalence credit.

`home-web-release-plan --site DIRECTORY --home-web --frame-origin URL --json`
evaluates the original release helper's options, output containment, histories,
public directory keys and held served-list gates. Optional keys must be supplied
explicitly. It reports native checked-build/signer arguments with the captured
root and outstanding key/output requirements. Legacy argv remains only for
the original helper contract. Planning reports preparation actions without
creating or deleting site/output directories, signing or publishing a release.

`site-prepare --staged DIRECTORY --published DIRECTORY --json` creates an owned
local candidate, predicted mirror and Git difference. It checks the original
release marker, runtime fingerprints, signed pack index, all three release
channels, deletion policy and host files. Optional `--gallery` uses the native
gallery builder. Both supplied trees and their Git data stay read-only. The
rsync replay preserves its default size/mtime quick check, including reporting
different hashes hidden by that check; this command does not publish a site.

The additional suites cover mail MIME, iCalendar, the mail model/thread/calendar
layout, the original form Rust differential rig and XLSX metadata. Assertion
imports and UTF-8 byte helpers have an explicit capability subset. Unsupported
operations fail independently even when the original test catches exceptions;
these helpers do not provide a general Node runtime.

The source suites also exercise the type document model, styles, captions and
cross-references, signed redline operations, the drawing model, and talk message
and Markdown behavior. Their original scripts and assertions are unchanged;
each admitted suite retains its own nonvacuous assertion baseline.

The four dash actions/type/format suites retain their complete original CSS-only
loader declarations. Only these reviewed source contracts admit `node:module`:
the native compiler captures the original CSS bytes and supplies empty modules,
and the worker validates the actual declared hook against the complete staged
graph. Other loaders and caught capability violations still fail independently.
The CI source-file phase runs before `build --all`: these fixed approvals cover
the reviewed committed generated payloads. Fresh Rust builds remain covered by
the later ABI, Rust differential and browser phases. Do not auto-refresh these
module pins when a different compiler/host changes valid WASM bytes; execution
against an unreviewed generated graph remains a visible refusal.

`deck-check deck.bento.html --json` checks an actual slides shell. A document JSON
uses the current slides shell, or `--shell PATH`. `--png DIRECTORY` writes one PNG
per shown slide and `contact.png` through the existing `rasterizeSlide` renderer;
hidden/state slides follow its original export policy. The complete original
probe retains compact expansion, dropped keys, layout measurements and overflow
findings. Rust stages verified source/configuration snapshots, admits relative
imports before native compilation, drives Chrome, and writes retained image
outputs. Exit codes are 0 for acceptable findings, 1 at `--fail-on error|warning`,
and 2 for input/build/boot errors. This is a functional authoring check, not an
authentication of a hostile shell. Its original Node process supervisor remains
separate migration work.

`signin-serve [PORT] --json` serves the actual sign-in worker's mapped assets at
`127.0.0.1` (default 8789; explicit 0 chooses a free port). Rust/SWC reads the
reviewed data exports at startup, rejects handler algorithm drift, and hot-reads
public assets for every request. Its bounded native HTTP implementation requires
neither Node nor Wrangler. `--dir DIRECTORY` selects a reviewed local worker tree;
this command does not publish or connect to a production directory service.

`home-hosting-check DIRECTORY --json` checks every HTML route and alias in a
local home build, preserving individual header/CSP/framing/COOP policies.
`id-hosting-check --json` checks the repository's relying-party hosting rules;
`--site DIRECTORY` adds a staged apex tree and repeatable `--zone FILE` adds
provider JSON or BIND zone listings. `--observations FILE` evaluates explicit
diagnostic observations and reports that no network was performed. `--live`
performs bounded HTTP/DNS observations on Windows; other platforms explicitly
refuse this mode before network access until their DNS error classification is
reviewed. HTTP redirects are observed directly, credentials are refused, and
timed-out OS resolver calls retain their capacity leases until they finish.
These checks never deploy, change DNS, or certify an unobserved host. The apex
content scan retains the original 4 MiB-per-file limit.

Additional suites cover comments, links, search, images and print output;
drawing history/preview/SVG; strict Markdown; mail invitations; and canvas cells,
XLSX canvas round trips and Excel formulas. The original undo rig still requires
timers and remains unported; the native driver does not suppress that refusal.

Source tests default to UTC. Repeat `--timezone ZONE` for an explicit matrix,
for example `test-scripts --test spaces-journal --timezone UTC --timezone
Europe/Berlin --timezone Australia/Lord_Howe`. Six zones are admitted: UTC,
Europe/Berlin, America/Los_Angeles, Pacific/Kiritimati, Australia/Lord_Howe and
Pacific/Niue. Every zone gets a fresh worker, actual Chrome timezone override
and its own report entry. Native execution recognizes the four complete original
journal/gantt/calc/trail loops, preserving all 18 cases and the trail bundle
recipe. Altered commands, unsupported zones, repeated zones and shell injection
remain blocked. Real Date/Intl, DST, half-hour DST and wrong-zone controls guard
against replacing the matrix with UTC labels.

Native offline artifact commands are `sign-payload`, `sign-release`,
`sign-history`, `sign-packs`, `verify-signature`, `pack-list`, `pack-index-check`,
`history-next` and `history-validate`. Use their `--help` for file options.
Signing always requires an explicit key path; these commands never publish or
perform the maintainer's complete release workflow.

`release --app slides|spaces|dash --key FILE [--no-build] [--out DIR]
[--allow-missing-published] [--results DIR] [--print-notes]` orchestrates
`scripts/release.mjs` without Node: native build, published tree seeding, shell
gate, real pins derivation, signed manifest/history, marker and CNAME/.nojekyll.
A slides release also emits and signs its language packs, rebuilds the
slides-derived landing/gallery/decks/convert/qr pages and re-shells the armed
guestbook epoch. It requires an explicit key path and a green native sweep
proof for a real `site/` release; `--out` rehearsals skip that gate as the
original does. The explicit key's public half is the history trust root, so a
throwaway rehearsal key works without editing the updater. `--home-web
--frame-origin URL` additionally runs the native checked/production home/web
builds and signs the served list before the site is published; the build is
copied outside the site and is never deployed here. Nothing is published.

`ci-catalog --check` checks all historical CI registrations and tiers using Rust
YAML parsing; `--json --out report.json` exports jobs, matrix/composite origins,
providers and explicit unexecuted statuses. It runs no historical commands.
`derive-pins --shell slides/dist-single/bentoo_slides.bento.html --out pins.json`
performs real Ctrl+S download, identity-preserving reopen and pinned-CSP UI
checks in fresh Chrome profiles. A Rust rejecting proxy covers child windows
and workers. Pins are written only after success. `--historic` retains the
old-release backfill allowances; new releases use the strict default.
`pins-check --file saved.html --pins pins.json` checks every block with the full
native gate1 scanner. These are local proof/artifact tools; publication and
complete historical affected-check/sweep coverage remain migration work.

`affected-plan --base HEAD^ --out plan.json` reads native Git snapshots and the
historical dependency graph, providers, tiers and budget rules. Rust source
changes, deleted imports and CI condition/shell/order changes add conservative
edges. Planning never executes the listed commands.

`native-check --full --only 'Native original source suites' --jobs 1 --out
report.json` runs an explicit subset on the current platform in a sealed local
clone. Commands use exact native mappings; shell compounds, unsupported
arguments/conditions/environment variants/providers stay blocked. Reports bind
actual copied source/artifacts, tool recipe, executable, environment and logs;
pass reuse is disabled. Timeout/cancellation clean up the native process tree.

`rust-tests --list` lists the reviewed individual CLI-package Cargo test
contracts. `rust-tests --prepare --json` prepares fresh sealed native test
executables; `rust-tests --suite cli --json` selects the ordinary CLI contract.
The recommended `cli` contract explicitly uses two test threads; `cli-default`
retains the original plain Cargo command and default concurrency.
`--fresh` requests fresh preparation instead of the verified preparation cache.
Execution checks each selected libtest inventory, successful test body and final
summary against the exact contract, with bounded output and actual tool/source
evidence. This covers selected CLI-package commands. Workspace tests, rustdoc
tests, composite shell steps and the full historical sweep remain separate;
availability or a passing selected command cannot grant release eligibility.
The nested native-check dispatch is Windows-only until Unix descendant-group
cleanup has a proven ownership boundary. Unix plans explicitly block these
steps and their preparation provider; the standalone CLI remains available.

The Windows verification at code `286a0799` passed the complete ordinary
two-thread contract: 724 tests across nineteen test executables. It also
passed the source-file controls and all 71 original rigs / 5,541 assertions,
the Unicode generator's complete original/browser oracle, and real rejection
of missing cached targets and aliased images. The sealed run passed eighteen
providers and eighteen selected commands with equal source hashes and no
diagnostics. These measured subsets retain `complete: false`; see
[the verification record](../../docs/NODE-FREE.md) for the original default
timing failure, exact profile boundaries and remaining migration work.

Child/provider reports include observed process-tree resident-memory peaks.
Windows starts roots suspended and assigns their owned job before resuming,
so early children join the same ownership boundary. Successful verified jobs
can teach future reservations through the ignored `native-memory.json` cache;
identity includes platform, builder recipe, executable and environment. Each
semantic job keeps four observations and uses the maximum of its last two.
Failed/flaky/rerun/dry/incomplete results cannot teach estimates. The memory
budget schedules reservations; an oversized job runs alone. It is not an OS
memory limit or a reusable test pass. Linux measurements remain observation-only
until detached-process ownership is complete; macOS measurements are unavailable.

`native-check --affected BASE --dry-run` previews a quick check. `native-sweep`
previews or attempts the full/release selection, with every unported or
unavailable step visible. With `--results DIR`, a real run remembers its sealed
native receipt (`<sha>.native.json` or `<sha>.release-<app>.native.json`). Only
an unfiltered, dry-run-free full or release sweep with every selected step
passing and no blocked/not-here/omitted work sets `release_eligible`; that is
the only receipt the release gate accepts. `native-check`, explicit subsets,
dry runs and incomplete runs never carry release eligibility.

`sweep-status <sha> [--release APP] [--dir PATH] [--status] [--json]` reads a historical
Node sweep receipt and prints its original one-line summary; it exits 0 green,
1 red or 3 when no receipt exists. JSON output marks the answer advisory and
never release-eligible. The original pure summary/green/file helpers run as a
Chrome oracle; native sweep receipts and the release gate are untouched.

`sweep-worktree-plan <sha> [--name NAME] [--worktrees DIR] [--cache DIR] [--stamp ISO] [--json]`
reports the historical sweep's worktree, lock, pid, result and log paths without
creating anything. It observes existing `.git`/lock/pid entries, refuses
symlinks, and exits 0 for a plan or 2 for invalid arguments. JSON output is
advisory and never release-eligible. The original naming expressions run as a
Chrome oracle against the pinned `scripts/sweep.mjs` bytes; git, npm, locks,
receipt writes and the release gate remain untouched.

`sweep-bisect-plan --commits SHA,SHA,... [--bad SHA,SHA,...] [--json]` replays
the original pure `bisect()` probe sequence over an oldest-first commit list,
using `--bad` as the set membership answer. It is advisory, bounded to 200
commits, and checked in Chrome against the pinned original helper. Unlike the
native sweep bisect it does not require the newest commit to be bad; it never
runs a check, checks out a commit, writes a receipt, or changes release
eligibility.

`sweep-since-green-plan <sha> --commits SHA,SHA,... [--dir PATH] [--json]`
replays the original `sinceGreen()` loop using caller-supplied first-parent
rev-list lines and historical Node receipts. The list must begin with `<sha>`.
It reads only the receipt's `ok` field, ignores a green receipt on the target
commit exactly as the original does, and is checked in Chrome against the
pinned source helper. It never runs git/check, writes a receipt, uses native
proof rules, or changes release eligibility.

`sweep-lock-status <name> [--worktrees DIR] [--alive PID,...] [--contended] [--json]`
reports what the original `sweep.mjs` `lock()` would decide: acquire, busy,
stale takeover, or blocked on the second attempt. Liveness comes from
`--alive`, never from probing a real process. The original helper runs in Chrome
against a virtual filesystem; no lock directory, pid file or process is
touched. Exit codes are 0 would-acquire, 1 busy/blocked and 2 invalid input.

`sweep-result-plan CHECK.json [--sha SHA] [--release APP] [--base TEXT] [--subject TEXT]
[--seconds N] [--finished ISO] [--logs TEXT] [--code N] [--json]` replays the original
`countOf()` and inline check-result assembly from a caller-supplied `check.mjs --json`
file: status counts, failed/skipped/not-here/not-run rows, the synthetic check exit
failure and the green/red rule. No check is run, no receipt is written, and no time or
identity is invented. The original source expressions run in Chrome as an oracle.
Exit codes are 0 would-green, 1 would-red and 2 invalid input; JSON is advisory and
never release-eligible.

`schema --check` runs the authoritative app schema function with native esbuild
and Chrome. `schema` writes the current schema and protects differing published
version snapshots. Working-tree CRLF is accepted when checking the current
schema; pinned files retain their exact bytes. `site-assets --shell PATH --out
DIRECTORY` assembles the landing page, embedded fonts/posters and static root
assets without Node. Gallery and publication remain separate.

`qr-page --check [--out PATH] [--json]` builds and checks the QR projector page.
Rust compresses the document, verifies original locked QR sources and assembles
the page/CSP; native esbuild and Chrome run the original QR SVG code at build
time. The output has no Node dependency. LF-normalized output matches the old
builder before the single reviewed bentoo text change. Tests independently
decode rasterized SVG with Rust quircs and restore its compressed document.
The default output is `tools/bentoo-cli/.cache/qr-page/index.html`; no publication
occurs. `--check` tests a temporary candidate before replacing the target.

`id-pages --facts FILE --out DIRECTORY` builds privacy and account-deletion text
pages from explicitly supplied facts. `id-pages --preview DIRECTORY` keeps
placeholders visible for local review and refuses any `site` tree. No facts are
invented. The original text-only/planned-label rules and escaped substitution
are checked against the complete original builder functions in real Chrome.

Native check/sweep providers and steps hold OS-lock capacity leases until
process-group/output cleanup finishes. Capacity belongs to that run's `--jobs`;
independent invocations retain separate pools, matching the original workflow.
Crash/cancellation/deadline/owner-loss controls use real child processes.
Nested mutants do not receive a context and remain unported and blocked.

`guestbook-build [--workspace NAME] [--host URL] [--json]` mints an entirely
local guestbook epoch, using Rust P256 keys, PKCS8 private keys and P1363
invitation signatures. All nine slides, font embedding and plaintext document
splicing are checked against the complete original builder in Chrome. The
default creates a fresh private `tools/bentoo-cli/.cache/guestbooks/NAME`;
reusing a valid owned NAME rolls to a new immutable epoch and archives the old
public file byte for byte. An atomic current pointer commits the epoch.
Public and owner documents are distinct, and the output report contains paths
and hashes rather than credentials. Unix permissions/Windows ACLs protect the
owner files. Existing production guestbooks and release signing keys are not
inputs. This builds locally; publication and daemon orchestration remain work.

`directory-devvars --out FILE --key FILE` generates fresh local directory TEST
configuration and the matching drill key using Rust P-256, Ed25519 and OS
randomness. Both paths are explicit; their existing parent directories must be
direct, and neither file may exist. Plain relative output paths use the process
working directory; `--root` only selects the pinned source checkout. Dot path
components and linked ancestors are refused. Windows creates protected
current-user secret files and rolls back their held objects; Linux uses 0600
and identity-checked cleanup, without hostile same-UID rename isolation.
Both owners remain held until both files finish successfully. This ports only
the lever's `devvars` branch and log-key minting helper, not the incident lever,
drill, log-key CLI or Worker server. The port retains the directory service's
AGPL-3.0-only notice; the package records both component licenses.

`guestbook-archive-pull --base ORIGIN --admin-key FILE --out DIRECTORY [--backup-dir
DIRECTORY] [--json]` mirrors the daemon's single status archive list. It never
discovers a working key or defaults to a production origin. The original
initial-name snapshot, repeated downloads for duplicate new keys, binary bodies
and per-archive HTTP-error continuation are preserved. An HTTP skip still allows
the original successful process exit; JSON reports
`allAvailableMirrored: false`. Existing names are skipped without checking their
bytes (`existingBytesVerified: false`). Unsafe filenames, unknown shapes,
credential redirects outside the origin/archive namespace and bounded byte
limits are refused. Writes retain old/new evidence; an uncertain write leaves
a marker that blocks a later pull until explicit review. This command does not
reseed, write daemon state or publish a guestbook.

`directory-lever keygen --out FILE` creates a fresh private P-256 operator key.
`directory-lever --directory URL --key FILE --id ID open|run|close --t0 TIME
[--t1 TIME] [--page N] [--cursor CURSOR] [--apply]` runs the incident lever with
Rust signing and native HTTP. The default is dry; applying `run` obtains a plan
before paging, and prints each resume cursor immediately. Original exits 0, 1,
2 and 3 are preserved. Output files never overwrite a key. Times admit unsigned
epoch milliseconds and valid supported Gregorian ISO forms; local-time and
other `Date.parse` forms are refused. Response values outside Rust's JSON
representation, including non-finite numbers and lone UTF-16 surrogate escapes,
are explicitly unsupported. Malformed JSON retains the original empty-object
fallback. Requests have bounded bodies/time, no redirects and no retries. The
full original CLI executes as a Chrome test oracle; production uses Rust only.
This command does not replace the directory drill or Worker development server.

`guestbook-reseed --base ORIGIN --admin-key FILE --shell FILE [--dry] [--json]`
loads the public guestbook without credentials, compares its application hash
and carries its full existing document into the supplied fresh shell. The
document's identity, room, walls, epoch and unknown fields survive. Applying
sends an authenticated PUT only to the same origin's seed route; dry mode sends
none. There is no production origin or key discovery default. Original
best-effort operational skips still exit zero; `outcome`, `operationComplete`,
`putAttempted` and `seedAcknowledged` report whether a seed actually completed.
Original dollar-replacement corruption is refused before PUT. Inputs are
verified before sending; uncertain network outcomes must be inspected before
retrying. This command does not roll, deploy or supervise the daemon.

`site-host --tree DIRECTORY [--json]` stages `_headers`, `_redirects`,
`wrangler.toml` and `.assetsignore` from the original authored host templates.
It preserves the original routing, charset/MIME rules, rule limits and UTF-16
sorting. Use a legacy-shaped site tree, such as the `site-assets` output; the
original MIME table deliberately refuses unsupported extensions, including the
Nginx launcher's `.mjs` files. Links, unsafe routing paths and inherited MIME
prototype names are refused before output writes. This command only stages local
files; it does not publish a site.

`site-inventory --staged DIRECTORY --published DIRECTORY [--json]` computes a
read-only comparison of actual files and the original publisher's planned
deletions. It preserves the original pack grouping, insertion order and platform
path separators. It refuses links and nonregular inputs and rechecks the input
snapshot. It does not run the publisher, stage host files or delete anything.

`home-web-build --dev --library-origin http://127.0.0.1:5310 --frame-origin
http://localhost:5311 --release-base http://127.0.0.1:5312/releases/` builds the local home library, frame and offline assets
without Node. Run `bentoo tools` first to prepare the native compiler cache.
The builder uses Chrome/Chromium for the original policy and signature checks.
The output report names its owned cache directory. Add `--check` to verify
the configuration and signed histories without publishing an output tree.
Use `home-web-serve --dist DIRECTORY --releases FIXTURE_DIRECTORY` with the
reported output directory containing both `library/` and `frame/` to serve
the library at `http://127.0.0.1:5310/`, frame at
`http://localhost:5311/frame.html` and release fixtures at
`http://127.0.0.1:5312`. The distinct library/frame hostnames preserve the
original cross-site security boundary. Ports can be selected explicitly.
Release fixtures load once at startup from `<fixture-directory>/<app>/<file>`;
without `--releases` release requests return 404. Library/frame files and their
headers are read on each request.

`site-verify --tree DIRECTORY --base URL [--candidate URL] [--preview]`
compares served bytes, redirects and headers with a real local tree, then
verifies signed update envelopes, shells and language packs through every CORS
hop. `--allow REGEX` uses bounded Chrome JavaScript RegExp semantics; otherwise
verification needs no browser. It defaults to the shipped updater public key;
`--public-key FILE` selects an explicit public test key. `--tree` is required.
The JSON report records its key fingerprint and always marks release eligibility
false: this is a read-only verifier, not the complete release workflow.

`webext-pack --check` validates the actual extension without writing an archive.
`webext-pack --workspace NAME --json` writes a deterministic ZIP and matching
tray manifest into a fresh owned cache workspace. Entry contents and ZIP
structure are checked against the complete original packer; native DEFLATE
bytes need not match the former Node/zlib stream. Original public filenames,
types and URLs remain compatible.

`webext-id --check` regenerates the extension's complete kernel identity import
closure with native Rust SWC and checks every generated byte. Its pinned eraser
matches the existing nine modules, including Unicode whitespace and ASI behavior.
`webext-id --workspace NAME --json` writes a fresh owned `gen/` directory and
input receipts; existing generated JS is never the erasure algorithm's input.
Unknown runtime dependencies and nonerasable TypeScript syntax are refused.

`sign-home-status --key FILE [--from FILE] [--served FILE] [--out FILE]` and
`sign-home-web-served --key FILE --build DIRECTORY --out FILE [--held FILE]`
construct the original signed public envelopes without Node. Initial status
creation with the release key requires `--first` and the published served list;
initial served lists require `--first`. Local home fixtures use the original `--dev` guard.
The commands require explicit keys and never search the maintainer's key
directory. `--at` supplies a valid UTC timestamp with milliseconds for repeatable
local inputs. Tests use throwaway keys only.

File outputs retain exact old/new bytes and intent records before mutation.
Use `--backup-dir DIRECTORY` on the output volume when the repository cache is
on a different volume. `--json` returns a write receipt; status without `--out`
prints only its public envelope. Windows reports non-atomic pinned in-place
updates, retains conflict evidence and refuses automatic recovery. Neither
multi-file atomicity, power-loss recovery nor publication is claimed.

`sign-signin-served --key FILE --out FILE --first --dev [--dir DIRECTORY]
[--origin URL]` constructs the separate frozen `bento/id-signin/served` list.
Subsequent lists use `--held FILE`; `--withdraw TIME` retains original serial,
withdrawal and KEEP rules. The worker's actual admitted module graph supplies
FILES/HEADERS; Rust reads the mapped assets and refuses inline document scripts.
Production keeps the original source/origin/key guards. Local outputs use the
same retained writer, `--backup-dir`, `--at` and `--json` as home signing.

`history-backfill --site DIRECTORY --dir slides --app bento-slides --out FILE`
reads complete local Git history, verifies each signed manifest and its shell
from the same commit, and obtains pins through the shell's actual Ctrl+S save.
It writes unsigned entries only, retaining first-publication order/times and
listing old unpinnable shells. `--ref REVISION` freezes an explicit revision;
`--public-key FILE` supplies a public fixture anchor. Shallow histories, implicit
object downloads and Git administrative output paths are refused. Existing
outputs must have one hard link; exact prior bytes remain archived. A nonzero
exit still records partial unsigned entries when individual publications were
refused, as the original tool did. Save/derivation failures leave the output
unchanged. This command never fetches, checks out, signs or publishes a release.

`build-checked --all` is the strict CI build path: it checks the reviewed build
recipe and existing WASM/catalog bytes before preparing dependencies or writing
outputs. It never regenerates authored generated inputs. Ordinary `build`
retains explicit runtime/catalog generation. Both paths refuse unreviewed npm
hooks, dependency lock drift and build/generator configuration changes.

`typecheck --project kernel` and `typecheck --project convert` cover the shared
kernel and converter in addition to the eight app projects. Fourteen historical
typecheck/catalog commands have exact native replacements, guarded by actual
source snapshots, reviewed generator hashes and strict project shapes. Native
TypeScript7 and deflate-b86 replace the old toolchain; old compiler diagnostics
and Vite/LZMA bundle bytes are not identity claims. Unsupported providers such
as jsdom, platform requirements, environments and conditions stay blocked.

`shell-gate path/to/document.html` ports the complete original gate, including
uncompressed shells, all three permanent carriers, hostile language packs and
previews, transient CSS and test-key hooks. `shell-gate --all` checks all eight
built apps. Missing target returns exit2; conformance failure returns exit1.
Five original algorithm files have reviewed fixed hashes; mutable save-source
guards still inspect actual source. File/expansion budgets are explicit native
hardening. The complete original gate runs in Chrome as a differential oracle.

Build a standalone executable once, then run it without a Rust installation:

```sh
cargo build --release --manifest-path tools/bentoo-cli/Cargo.toml
tools/bentoo-cli/target/release/bentoo serve --root /path/to/bentoo --port 4174
```

On Windows the executable is `bentoo.exe`. `--port 0` chooses an available port;
`--host ::1` selects IPv6 loopback. Non-loopback interfaces are refused.

For an arbitrary local directory, use
`serve-dir --dir DIRECTORY --host IP --port PORT`. It is the native replacement
for the former `python3 -m http.server` preview entries in
`.claude/launch.json`: loopback only, canonical containment, symlink refusal,
`index.html` for directory roots, no directory listing and a bounded file size.

Only the launcher HTML, its three browser modules, `/api/apps`, the favicon
placeholder, and the eight branded `dist-single` HTML files are reachable.
Application aliases are `/type/`, `/dash/`, `/slides/`, `/spaces/`, `/draw/`,
`/form/`, `/mail/` and `/talk/`. Missing builds return 503 and are reported as
unavailable by `/api/apps`. Repository sources and user documents have no route.
The three reviewed local Workers run without Node or Wrangler:

~~~sh
bentoo worker-dev --root /path/to/bentoo --service sync --state /existing/parent/new-sync-state --port 8787
bentoo worker-dev --root /path/to/bentoo --service directory --state /existing/parent/new-directory-state --port 8788
bentoo worker-dev --root /path/to/bentoo --service guestbook --state /existing/parent/new-guestbook-state --port 8789
~~~

Each service runs its actual original source using the pinned native workerd
runtime and Go compiler. SQLite Durable Objects, KV, R2, cron and Cache API
use real built-in native services where required by its original configuration.
This is a local development replacement for these three profiles; it does not
publish a Worker, adopt old Miniflare storage, or implement generic Wrangler.
The admitted runtime platforms are Windows x64 and Linux x64/arm64; only
Windows was exercised locally for this increment. macOS remains unsupported.
The eight editor applications keep their independent WASM files.

The state path must be new on first use, with an existing direct parent.
Subsequent runs reuse that exact owned namespace and private variables.
The process holds an OS lease; simultaneous owners, foreign or partial state,
links and modified ownership records are refused. Local directory keys and
guestbook ADMIN_KEY are generated freshly and retained privately. No production
key is discovered. Directory mail is logged only to private runtime logs.

Use an explicit JSON string map with --vars FILE for local SHELL_URL,
SYNC_HOST or ORIGIN_FALLBACK values. URL variables and actual native outbound
network access are restricted to literal loopback IPs; listeners also refuse
non-loopback addresses. The escaped native configuration is limited to 64 KiB.
Do not point development profiles at production endpoints.

Watch mode is enabled by default. Changed relative source modules rebuild with
exact input receipts. Build failures keep the current process; a candidate
that fails startup restores the previous frozen generation. --no-watch disables
watching; --prepare-only writes a verified generation without starting it;
--duration-ms N bounds its serving lifetime. Runtime diagnostics are retained
inside the private generation directory.

--no-download verifies existing native dependencies without downloading or
repairing them. To install the official runtime from a locally supplied archive,
combine it with --runtime-archive FILE.tgz. This verifies the same fixed SRI,
package identity and exact regular members before writing the owned cache.
An existing damaged cache is refused. It never executes npm package hooks.
The native compiler must already be prepared for a completely offline run.

The directory-logkeys keygen command accepts --out FILE and optional --name
NAME. It implements the original log-key CLI with fresh Ed25519/P-256
credentials, creates a private new file, never overwrites an existing key,
and prints only public values. These commands add no historical or release credit.

The launcher refuses symbolic links at asset paths. Every response disables caching and
MIME sniffing. GET and HEAD are supported; writes receive 405.

The launcher modules and generated application builds are inputs to `serve`.
`serve` does not compile applications or rewrite documents.

```sh
cargo test --manifest-path tools/bentoo-cli/Cargo.toml
cargo clippy --manifest-path tools/bentoo-cli/Cargo.toml --all-targets -- -D warnings
```
