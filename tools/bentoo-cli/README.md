# bentoo native tools

The native CLI builds, typechecks, packs, verifies and serves all eight apps.
It also builds the offline converter and checks the iOS public release-history
floor. These commands do not launch or require Node.js, npm or Python. See
[the workflow and remaining migration boundaries](../../docs/NODE-FREE.md).

From the repository root:

```sh
cargo run --release --locked --manifest-path tools/bentoo-cli/Cargo.toml -- build --all
cargo run --release --locked --manifest-path tools/bentoo-cli/Cargo.toml -- check --all --browser
cargo run --release --locked --manifest-path tools/bentoo-cli/Cargo.toml -- serve --port 4174
```

Open `http://127.0.0.1:4174/` for the existing English-default launcher and its
language picker. Each card opens its independently built office application.
The server serves the current files; rebuilding an app takes effect on refresh.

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
