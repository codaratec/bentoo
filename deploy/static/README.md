# Static bentoo deployment

This image serves the launcher and eight self-contained HTML apps through
Nginx. Each app executes its own embedded WASM in the browser. The online
container has no Node.js/npm or application build SDK. Nginx serves the static
files without an application backend. Build, test and release tools are also
being migrated; see [remaining work](../../docs/NODE-FREE.md).

Use native builds and verification from the repository root (POSIX shell):

```sh
cargo build --release --locked --manifest-path tools/bentoo-cli/Cargo.toml
tools/bentoo-cli/target/release/bentoo build --all
tools/bentoo-cli/target/release/bentoo check --all --browser
tools/bentoo-cli/target/release/bentoo test-runtime --all
tools/bentoo-cli/target/release/bentoo export --out deploy/static/public
docker build -t bentoo-static deploy/static
docker run --rm -p 8080:80 bentoo-static
```

Open `http://localhost:8080/`. These commands prepare a local image and start a
local container; they do not publish a release or deploy to a remote service.
Use `bentoo online-check --base-url http://localhost:8080/ --all` from a second
terminal to exercise the launcher and actual editors through the static host.
The native deflate carrier can be larger than historical LZMA output,
particularly for slides. Native builds supply the branded files under each app's `dist-single/`
directory. The exporter accepts all three frozen runtime carrier formats,
including LZMA used by existing slides builds. Build tools are not copied into
the running container.

The export contains only four launcher files, eight `<app>/index.html` files
and `manifest.json`. App files and launcher modules are copied byte for byte;
document identities and embedded payloads are not rewritten. The manifest
records file sizes and SHA-256 checksums; it is not a release signature.
Exporter checks cover shell identity, plaintext document blocks, carrier
shape and external resource tags. Normal build, shell and per-app WASM gates
remain responsible for decoding and checking the embedded runtimes.

All inputs are checked before staging. An existing nonempty output must have
a matching managed-export manifest and contain only the explicit allowlist.
Unknown directories, modified exports, source-directory targets, symlinks
and junctions are refused. A failed preflight leaves an existing export in
place. To use a manually modified directory, choose a fresh export target.

The server exposes only the launcher, its three modules, the checksum
manifest and eight app paths. It does not have an API or SPA fallback, and
does not expose repository sources. `.mjs` uses the JavaScript MIME type.
The relative `root public;` works with the container's `/srv/bentoo/` prefix
or with portable Nginx using this directory as its `-p` prefix and including
`nginx.conf` inside an `http` block.

Use HTTPS in production so browser cryptography and secure-context features
are available. Editing and saving run in the browser; this container does
not store documents or provide account services. Optional E2EE sync relay,
authentication and directory services retain their existing edge deployment
and are not bundled into this static image.
