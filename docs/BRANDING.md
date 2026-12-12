# bentoo naming and compatibility

The product is **bentoo**, the wordmark is **bentoo/.**, and the apps are
**bentoo/slides**, **bentoo/spaces**, **bentoo/dash**, **bentoo/type**,
**bentoo/draw**, **bentoo/form**, **bentoo/talk**, **bentoo/mail** and
**bentoo/home**. Keep these names lowercase in every language.

The rename changes display names, interface text, starter examples and current
guides. It preserves the following compatibility surface deliberately:

| Existing name | Why it stays |
| --- | --- |
| `bento/*`, `application/bento+json`, `bento/enc` | On-disk formats, MIME types and encryption envelopes already read by distributed files |
| `.bento.html`, `.bento-response`, existing build output filenames | Files and download links already used by installed hosts and build tooling |
| `#bento-doc`, CSS/DOM identifiers, `window.bento`, `__bento*` | Existing shells, host bridges and automation clients |
| Storage keys, sync messages, file-picker IDs, installed package/bundle IDs | Persistent user data, collaboration sessions and installed app identities |
| Cryptographic domain strings, keys and signature identities | Changing these would invalidate existing data or verification |
| `bento.page`, upstream GitHub and plugin installation identifiers | Existing services and published artifacts; the rename does not move them |
| `The Bento authors` | Existing copyright attribution |
| English translation keys | Catalog and signed language-pack compatibility; only displayed templates change |

The preferred scripting name is `window.bentoo`; `window.bento` remains a
supported alias. A JSON example continues to use `"format": "bento/slides"`.
These identifiers describe the compatible file format, not the visible brand.
Private npm package names use `bentoo-*`; installed application identities stay
compatible. Fresh interfaces default to English, with saved language choices
retained across reloads.

Each app's locale list comes from its i18n generator, with dash deriving its
list from catalogs on disk. Update brand names in catalog **values**, preserve
their keys and placeholders, and regenerate `packed.ts` with that generator.
English fallback branding happens on the message template before parameter
interpolation, so a user's text is never renamed.

`node scripts/test-branding.mjs` checks visible names, catalogs and the explicit
compatibility identifiers. Historical fixtures and generated release files
are intentionally outside the rename.
