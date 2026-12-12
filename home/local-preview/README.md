# bentoo local suite preview

A developer launcher for all eight app builds. It is an entry page, not a new
document format or a unified file library. Each link opens an independent editor
in a new tab. Product status and important limitations appear on the cards.

From the repository root:

```sh
cargo run --release --locked --manifest-path tools/bentoo-cli/Cargo.toml -- serve
```

Open `http://127.0.0.1:4174/`. Use `--port 4180` to choose another port. A
missing app returns build instructions; build it with the native CLI's
`build --app NAME` command, or `build --all`. Node/npm are not needed for this
workflow; see [the native setup](../../docs/NODE-FREE.md). The preview uses the renamed
`dist-single/bentoo_<app>.bento.html` artifacts.

The server binds only to loopback and serves an explicit list of launcher
assets and built app files. It has no file-write endpoint and never serves the
repository root, Git metadata, source files or a user's document directory.

The launcher defaults to English and includes Simplified Chinese. Its locale
picker is derived from `catalogs.mjs`; each catalog carries all message keys.
An explicit language choice uses the apps' existing viewer preference so new
tabs follow that choice. The apps retain their own fuller language catalogs.

cargo tests in `tools/bentoo-cli` check real native HTTP responses, all eight
routes, the launcher/catalog bytes, traversal boundaries and bounded connection
handling. The retained legacy `node scripts/test-suite-preview.mjs` checks all
eight real app routes and catalog completeness, and verifies the read-only
route boundary. All eight app artifacts must already be built. The temporary
test server stops afterward; a user-started preview remains until Ctrl+C.

See [the feature inventory](../../docs/FEATURES.md) for implemented features and
known gaps, including the distinction between the released apps and local
development builds.
