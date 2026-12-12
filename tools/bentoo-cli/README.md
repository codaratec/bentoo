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

`test-scripts --all` runs ten original pure TypeScript regression rigs (805
assertions) in isolated Chrome module workers, bundled by native esbuild and
driven by Rust CDP. `--list` names the supported rigs; `--test type-math` selects
one. Assertions and fixtures come from the existing scripts unchanged. Worker
exceptions, process exit, empty/repeated completion and forbidden network
capabilities fail the run. The narrow CSS import hook is resolved at bundle
time; unsupported Node imports fail. Reports go to the ignored native cache.
The preview rig retains its encryption veto, hostile markup and historical
PBKDF2 envelope assertions. This covers selected original rigs, not the complete
historical collection.

Native offline artifact commands are `sign-payload`, `sign-release`,
`sign-history`, `sign-packs`, `verify-signature`, `pack-list`, `pack-index-check`,
`history-next` and `history-validate`. Use their `--help` for file options.
Signing always requires an explicit key path; these commands never publish or
perform the maintainer's complete release workflow.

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
affected-check/sweep orchestration remain migration work.

Build a standalone executable once, then run it without a Rust installation:

```sh
cargo build --release --manifest-path tools/bentoo-cli/Cargo.toml
tools/bentoo-cli/target/release/bentoo serve --root /path/to/bentoo --port 4174
```

On Windows the executable is `bentoo.exe`. `--port 0` chooses an available port;
`--host ::1` selects IPv6 loopback. Non-loopback interfaces are refused.

Only the launcher HTML, its three browser modules, `/api/apps`, the favicon
placeholder, and the eight branded `dist-single` HTML files are reachable.
Application aliases are `/type/`, `/dash/`, `/slides/`, `/spaces/`, `/draw/`,
`/form/`, `/mail/` and `/talk/`. Missing builds return 503 and are reported as
unavailable by `/api/apps`. Repository sources and user documents have no route.
Symbolic links at asset paths are refused. Every response disables caching and
MIME sniffing. GET and HEAD are supported; writes receive 405.

The launcher modules and generated application builds are inputs to `serve`.
`serve` does not compile applications or rewrite documents.

```sh
cargo test --manifest-path tools/bentoo-cli/Cargo.toml
cargo clippy --manifest-path tools/bentoo-cli/Cargo.toml --all-targets -- -D warnings
```
