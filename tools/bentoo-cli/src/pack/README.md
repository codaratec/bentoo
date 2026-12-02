# Native development shell packing

`pack_html(root, app, frontend_html)` takes newly compiled inline JavaScript and
CSS. It compresses both with Rust Zopfli (15 iterations, unlimited block splits)
and verifies their bytes with an independent bounded DEFLATE decoder. No Node.js
subprocess, precompiled app bundle, or JavaScript build script is used.

Every native development build uses the already supported `bento/deflate-b86`
carrier, including slides. This differs from the historical slides LZMA release
encoder and can produce larger files. Native development outputs are unsigned;
the maintainer's existing release, reproducibility and signing workflow remains
separate. No new payload format or document format is introduced.

The plaintext `#bento-doc` and other escaped JSON blocks retain their exact
bytes. Title, generator, notice, favicon, splash, body attributes and existing
previews remain. Tooling comments and the synchronous inline/function/blob
loader derive from the project's MIT-licensed `postbuild-compress.mjs`; the
embedded RFC 1951 browser decoder is copied from `scripts/lib/inflate-raw.js`.
These source-owned assets are compiled into the native executable with
`include_str!`, rather than read from JavaScript build tools during a build.

`gate_html` checks all three permanent carriers (`deflate-b64`, `deflate-b86`,
`lzma-b91`). Inspection is limited to 64 MiB HTML and 32 MiB per decoded payload;
LZMA's declared length, dictionary and output writer are bounded before decoding.
It verifies frozen document extraction/splicing, escaped JSON, duplicate ids,
transient marking, no plaintext runtime copy, encrypted-preview refusal and no
sealed-test key handoff. Escaped/unsafe language packs and first-page previews
are independent positive/negative controls inside the gate. The separate public
`check_source_contract(root)` verifies both save escaping paths and every preview
veto/remover source assertion. `runtime_javascript` and `runtime_stylesheet`
fully gate a shell before returning its exact decompressed bytes.

```sh
cargo test --manifest-path tools/bentoo-cli/Cargo.toml --test pack
```

For a browser smoke fixture, set `BENTOO_NATIVE_PACK_FIXTURE` to an output HTML
path and run the test. It records `window.__nativePackRuns` and
`window.__nativePackBeforeReady` so a real browser can verify exactly one
synchronous mount, alongside `window.bento.loader` and the transient stylesheet.
