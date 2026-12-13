// SPDX-License-Identifier: MIT
//! Complete original sources admitted in migration 53; never generated at build time.
//!
//! No original Node trace was taken for this migration. Each rig was read, its
//! import closure was bundled with the pinned native esbuild to find the modules
//! to stage and pin, and the native driver alone measured it: the unchanged rig
//! runs to its own success summary, and `minimum` is the count of that run.
//!
//!   * `link` audits the device-link contract against the pinned identity
//!     vectors (443 assertions). Its `Buffer.from`/hex use rides the reviewed
//!     byte-object bridge; it ends with `process.exit(failures ? 1 : 0)`.
//!   * `sync-show` (28) and `sync-snapshot-collab` (24) drive the real slides
//!     SyncSession over a real Store with a recording transport. They register
//!     the reviewed TypeScript resolve hook, schedule real timers (reviewed
//!     Node event-loop profile) and install their own `window` stand-in; the
//!     snapshot rig also reads the pinned kernel session source as text and
//!     rides the byte-object bridge for base64url. Both end with
//!     `process.exit(failures ? 1 : 0);`.
//!   * `sync-spaces-session` (79) does the same for the spaces session, with
//!     the default `process.exit(failures ? 1 : 0)` tail.
//!   * `docstore` (43) drives the host-held per-document store with its own
//!     in-memory `localStorage`/`indexedDB` stand-ins.
//!
//! Admitted and then withdrawn in this migration: none.
//!
//! Tried and not admitted, with the driver's own verdict: `form-box` (its
//! helper imports `webcrypto` from `node:crypto`, which the reviewed hash
//! stand-in does not export); `sync-inbound-docfields` (installs
//! `process.on('uncaughtException')`); `sync-keyproof` and `sync-session`
//! (open `fetch`/WebSocket transports, and one decodes base64); `type-compare`
//! (lists a built shell directory); `type-share`, `type-embed`,
//! `type-rust-pagination`, `type-rust-math`, `spaces-rust-query`,
//! `spaces-save-revisions` and `slides-starterdeck` (computed or directory
//! reads, an exit that is not the final statement, the assertion-first
//! counter shape, or a `process.env` write — each needs its own review).
use super::Rig;
pub(super) const MIGRATION53: &[Rig] = &[
    Rig {
        name: "link",
        extension: "ts",
        pin: "4cd65f7237e6f168af923dcc1d71b75a5c674072453d69dc6b48fb82d6854178",
        terminal: true,
        minimum: 443,
        reads: &["kernel/fixtures/identity-v1.json"],
        modules: &[
            (
                "kernel/src/address.ts",
                "1f1e030bd1292ab6c2eaa9a76814a44914c401accfd86ff271e729a429b3f048",
            ),
            (
                "kernel/src/devices.ts",
                "5fea33531f37d9e5ee43ea42b1333e03cc54e613e3f7d538edf9843233969ddb",
            ),
            (
                "kernel/src/display-table.ts",
                "9e8c47ac559274ce4d92534bf60695623351a3c83a11a3e3017a784afc9f28c5",
            ),
            (
                "kernel/src/link.ts",
                "e40d0d66ff6f325c286b932b4a7559904192f691782a90680d2ec8bddad9977e",
            ),
            (
                "kernel/src/recovery.ts",
                "d41f24f64810699b9ce2e8ca87dc912cb4236e093cdedf60408f3dc8d87374d5",
            ),
            (
                "kernel/src/roster.ts",
                "aebfa5b3400f6e8dfedbf94480e4eae6367d7ec89943ec0bef42ad681829e208",
            ),
            (
                "kernel/src/statements.ts",
                "224f29ec843cb88b80501d00cd52e0c6bb6c5068aee3284b6ea033d49361a6e1",
            ),
            (
                "kernel/src/webauthn.ts",
                "bee355c84c4ea48992fbbd49cfb1b69eb041e9cb5e05db8bd2752643761e4a62",
            ),
        ],
    },
    Rig {
        name: "sync-show",
        extension: "ts",
        pin: "dcdd5ed0e391c52307204c0f2a9ece257586763e8a7b63e52b73cb20749d6649",
        terminal: true,
        minimum: 28,
        reads: &[],
        modules: &[
            (
                "kernel/src/app.ts",
                "6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
            ),
            (
                "kernel/src/brand.ts",
                "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
            ),
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/docstore.ts",
                "ec77d566ae551c8831164a5296446a74d33f6aa6870f3f3bf58e319d3e33137b",
            ),
            (
                "kernel/src/docstoreport.ts",
                "087367eaed1fd37aee07bb22fbbf8e86197ee52fb48cdda2104d17a9262a6662",
            ),
            (
                "kernel/src/documentvalue.ts",
                "7b180bff677fc31327c47ba3a4c14d9cd22d31239d7699d6b13cd97c25dd719a",
            ),
            (
                "kernel/src/identity.ts",
                "c2c2e8836e93066ff6a0ea5f016d8e97d99900cd1c76aa14f1af012c8560c4fd",
            ),
            (
                "kernel/src/net.ts",
                "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
            ),
            (
                "kernel/src/runtime.ts",
                "1d0893a8dd49acf30db6270d9b0c68aa90b70b06986005da9dd6259d3148dbd2",
            ),
            (
                "kernel/src/save.ts",
                "e091df8c5df49ad7ecfd1029a7f39a33ae4f41079f9c8720b060f92feb2659ba",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
            (
                "kernel/src/sync/blobs.ts",
                "814f041dda20ac386f3f8b5973c8502dd835f2ec4c5e5535c7744317a8b7a41b",
            ),
            (
                "kernel/src/sync/crdt.ts",
                "577e538a0c856d15bfde67deb57e4e3b58920b55a0860254a1f0e08978fdf6ea",
            ),
            (
                "kernel/src/sync/idproof.ts",
                "9ab0ed0688358f3022a5ceda3608916608bf258a331ab4c8511b0cae262db6cc",
            ),
            (
                "kernel/src/sync/keyproof.ts",
                "542694fc1358f353597c30d02349e4874b58549ae4da29b468bc133f9d766818",
            ),
            (
                "kernel/src/sync/online.ts",
                "92c0e5afcda2145dacaf5f1deacdd6e54f3a60c808279edf5dfcf18a4c5eddaf",
            ),
            (
                "kernel/src/sync/session.ts",
                "ece288a1e909d05d4a935d0e0ae3ba56981ada16e2a60fb14031e0d07757a933",
            ),
            (
                "kernel/src/update.ts",
                "07807a7d15fc0cedf67c87fcbe22ec1260cbef01a7b1c27c557f1aa50a7fb48b",
            ),
            (
                "slides/src/docclass.ts",
                "1d1d32e0be7e129c7b95e52b8b61ef1d437cb6abd48892b9f05de1d49cae1edf",
            ),
            (
                "slides/src/model.ts",
                "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
            ),
            (
                "slides/src/runtime-bytes.generated.ts",
                "5554c47d1de9fe0d78c0272695b40fcda7680574abea31f92ec3cb83a725a020",
            ),
            (
                "slides/src/runtime-view.ts",
                "b97fb147a3a7c9259afb57abaf12776866087415cd35004e0551e6fb6b9b17e0",
            ),
            (
                "slides/src/runtime.ts",
                "e4dc13056ba45f7a502b79e8bb0be9c27b638ac1dd7f5318dd6eb503bc0e7048",
            ),
            (
                "slides/src/store.ts",
                "3ee0a5590ba1d93c0525313e799a8c69acf59c9918cd4287dc24057cd7683a20",
            ),
            (
                "slides/src/sync/crdt.ts",
                "06cefe63c42020f4b48b2b8cfc338ce3d20c511a9261907caa1a4c89521936a1",
            ),
            (
                "slides/src/sync/session.ts",
                "84fb4241df8b9537d8d5302a0c1bed321a3d0ae0b5d295e1d98be96698db4245",
            ),
        ],
    },
    Rig {
        name: "sync-snapshot-collab",
        extension: "ts",
        pin: "3874e150359777ce52f1e02219b937e5346ae2802d5dcb2bf66a155bae0b305e",
        terminal: true,
        minimum: 24,
        reads: &["kernel/src/sync/session.ts"],
        modules: &[
            (
                "kernel/src/app.ts",
                "6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
            ),
            (
                "kernel/src/brand.ts",
                "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
            ),
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/docstore.ts",
                "ec77d566ae551c8831164a5296446a74d33f6aa6870f3f3bf58e319d3e33137b",
            ),
            (
                "kernel/src/docstoreport.ts",
                "087367eaed1fd37aee07bb22fbbf8e86197ee52fb48cdda2104d17a9262a6662",
            ),
            (
                "kernel/src/documentvalue.ts",
                "7b180bff677fc31327c47ba3a4c14d9cd22d31239d7699d6b13cd97c25dd719a",
            ),
            (
                "kernel/src/identity.ts",
                "c2c2e8836e93066ff6a0ea5f016d8e97d99900cd1c76aa14f1af012c8560c4fd",
            ),
            (
                "kernel/src/net.ts",
                "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
            ),
            (
                "kernel/src/runtime.ts",
                "1d0893a8dd49acf30db6270d9b0c68aa90b70b06986005da9dd6259d3148dbd2",
            ),
            (
                "kernel/src/save.ts",
                "e091df8c5df49ad7ecfd1029a7f39a33ae4f41079f9c8720b060f92feb2659ba",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
            (
                "kernel/src/sync/blobs.ts",
                "814f041dda20ac386f3f8b5973c8502dd835f2ec4c5e5535c7744317a8b7a41b",
            ),
            (
                "kernel/src/sync/crdt.ts",
                "577e538a0c856d15bfde67deb57e4e3b58920b55a0860254a1f0e08978fdf6ea",
            ),
            (
                "kernel/src/sync/idproof.ts",
                "9ab0ed0688358f3022a5ceda3608916608bf258a331ab4c8511b0cae262db6cc",
            ),
            (
                "kernel/src/sync/keyproof.ts",
                "542694fc1358f353597c30d02349e4874b58549ae4da29b468bc133f9d766818",
            ),
            (
                "kernel/src/sync/online.ts",
                "92c0e5afcda2145dacaf5f1deacdd6e54f3a60c808279edf5dfcf18a4c5eddaf",
            ),
            (
                "kernel/src/sync/session.ts",
                "ece288a1e909d05d4a935d0e0ae3ba56981ada16e2a60fb14031e0d07757a933",
            ),
            (
                "kernel/src/update.ts",
                "07807a7d15fc0cedf67c87fcbe22ec1260cbef01a7b1c27c557f1aa50a7fb48b",
            ),
            (
                "slides/src/docclass.ts",
                "1d1d32e0be7e129c7b95e52b8b61ef1d437cb6abd48892b9f05de1d49cae1edf",
            ),
            (
                "slides/src/model.ts",
                "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
            ),
            (
                "slides/src/runtime-bytes.generated.ts",
                "5554c47d1de9fe0d78c0272695b40fcda7680574abea31f92ec3cb83a725a020",
            ),
            (
                "slides/src/runtime-view.ts",
                "b97fb147a3a7c9259afb57abaf12776866087415cd35004e0551e6fb6b9b17e0",
            ),
            (
                "slides/src/runtime.ts",
                "e4dc13056ba45f7a502b79e8bb0be9c27b638ac1dd7f5318dd6eb503bc0e7048",
            ),
            (
                "slides/src/store.ts",
                "3ee0a5590ba1d93c0525313e799a8c69acf59c9918cd4287dc24057cd7683a20",
            ),
            (
                "slides/src/sync/crdt.ts",
                "06cefe63c42020f4b48b2b8cfc338ce3d20c511a9261907caa1a4c89521936a1",
            ),
            (
                "slides/src/sync/session.ts",
                "84fb4241df8b9537d8d5302a0c1bed321a3d0ae0b5d295e1d98be96698db4245",
            ),
        ],
    },
    Rig {
        name: "sync-spaces-session",
        extension: "ts",
        pin: "859f1289f7a3a7b81630cdeb45f644138a6638f7bae98908e8d51317455147aa",
        terminal: true,
        minimum: 79,
        reads: &[],
        modules: &[
            (
                "kernel/src/app.ts",
                "6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
            ),
            (
                "kernel/src/brand.ts",
                "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
            ),
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/docstore.ts",
                "ec77d566ae551c8831164a5296446a74d33f6aa6870f3f3bf58e319d3e33137b",
            ),
            (
                "kernel/src/docstoreport.ts",
                "087367eaed1fd37aee07bb22fbbf8e86197ee52fb48cdda2104d17a9262a6662",
            ),
            (
                "kernel/src/documentvalue.ts",
                "7b180bff677fc31327c47ba3a4c14d9cd22d31239d7699d6b13cd97c25dd719a",
            ),
            (
                "kernel/src/i18n.ts",
                "f0aeb00813a48d11036de43b03ace84efd4e705ccd3529dd25b123d75c636423",
            ),
            (
                "kernel/src/identity.ts",
                "c2c2e8836e93066ff6a0ea5f016d8e97d99900cd1c76aa14f1af012c8560c4fd",
            ),
            (
                "kernel/src/net.ts",
                "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
            ),
            (
                "kernel/src/runtime.ts",
                "1d0893a8dd49acf30db6270d9b0c68aa90b70b06986005da9dd6259d3148dbd2",
            ),
            (
                "kernel/src/save.ts",
                "e091df8c5df49ad7ecfd1029a7f39a33ae4f41079f9c8720b060f92feb2659ba",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
            (
                "kernel/src/sync/blobs.ts",
                "814f041dda20ac386f3f8b5973c8502dd835f2ec4c5e5535c7744317a8b7a41b",
            ),
            (
                "kernel/src/sync/crdt.ts",
                "577e538a0c856d15bfde67deb57e4e3b58920b55a0860254a1f0e08978fdf6ea",
            ),
            (
                "kernel/src/sync/idproof.ts",
                "9ab0ed0688358f3022a5ceda3608916608bf258a331ab4c8511b0cae262db6cc",
            ),
            (
                "kernel/src/sync/keyproof.ts",
                "542694fc1358f353597c30d02349e4874b58549ae4da29b468bc133f9d766818",
            ),
            (
                "kernel/src/sync/online.ts",
                "92c0e5afcda2145dacaf5f1deacdd6e54f3a60c808279edf5dfcf18a4c5eddaf",
            ),
            (
                "kernel/src/sync/session.ts",
                "ece288a1e909d05d4a935d0e0ae3ba56981ada16e2a60fb14031e0d07757a933",
            ),
            (
                "kernel/src/update.ts",
                "07807a7d15fc0cedf67c87fcbe22ec1260cbef01a7b1c27c557f1aa50a7fb48b",
            ),
            (
                "spaces/src/collabui.ts",
                "fea182e525b07ddf0f469d83231aeb21edfe4356fd40fb857b49432358a1b6d0",
            ),
            (
                "spaces/src/docclass.ts",
                "d06164f7d33f3fe60da0473b6062c6de8c712e276b3361b8c57ae09cf5c0e578",
            ),
            (
                "spaces/src/docmaps.ts",
                "3f3a1d13230f704c136301544fa54fa66d513193ebd3a2defb395ade218ef0dd",
            ),
            (
                "spaces/src/embed.ts",
                "0c24df6fd6c35c9de1120c418feb19f388b908ec4c5d0280e28e39cb9f0d7e9c",
            ),
            (
                "spaces/src/history.ts",
                "508a7c1e3e602761c93fb3a6a4ff56a9ccd2c37c0c945e2b7f550938294ff6db",
            ),
            (
                "spaces/src/i18n.ts",
                "a02223b262abe1cee0a05f5b775c603846f1aeca4e00e1e007068b68862ed9fd",
            ),
            (
                "spaces/src/i18n/packed.ts",
                "d4af255aecac6a1069bb92625c27371e6843b62c600178e9c3d2a0036448264a",
            ),
            (
                "spaces/src/icons.ts",
                "fe8a65d90ffc68f96da34fd2f65dcdd9d79a3639de7fcdaf6e32f9f3fb018afb",
            ),
            (
                "spaces/src/index-links.ts",
                "10f16992a4b2f75824807710e20c600b999ccddc9491fc161584ef3561d33cef",
            ),
            (
                "spaces/src/marks.ts",
                "9e4929da9b6a95ce5fa7dd9299cb1499a078b523bfd996bcfc335d6ae9224e55",
            ),
            (
                "spaces/src/model.ts",
                "ec935a5b55807bece3001688cfaf849130bab7ddb22a2d3823b13406e3ead645",
            ),
            (
                "spaces/src/runtime-bytes.generated.ts",
                "19166320f9d4e6068e5c088fa54ea5a1adee00fe7c7aff0d84cd96ec449db6ad",
            ),
            (
                "spaces/src/runtime-index.ts",
                "eae023e18e13cd48453352d32fde3bdb9e32ccd57913c829fe1d015996e8ad7d",
            ),
            (
                "spaces/src/runtime.ts",
                "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
            ),
            (
                "spaces/src/sanitize.ts",
                "34e35674c0ca3090f0d597b7f8fede8ca910117317001c17dfc97618f2624114",
            ),
            (
                "spaces/src/share.ts",
                "d882be37f521b8417c210797ca526682f46ffda7410de6c49fcc5b809c5fe82a",
            ),
            (
                "spaces/src/store.ts",
                "795df8df33c35a7d1237645a5acff93cd21df63bde306b270f31d02b996646f0",
            ),
            (
                "spaces/src/sync/crdt.ts",
                "a7b228315e662e02ecc0413eba2beefdb7c3c5a0986c0ac8412b84ed55a69336",
            ),
            (
                "spaces/src/sync/session.ts",
                "c3eb051d671c4d783e98323e7a4b92b9f9339c66b6e6e70aecbf3b87a88cb19b",
            ),
            (
                "spaces/src/tags.ts",
                "0dcdf791cc559c142fd19243561eed344bb69454a1f56c922c84042776774c0d",
            ),
            (
                "spaces/src/trail.ts",
                "f148ef348a131c41157c6c27be9768213fdc97bce45e7786ddd17d8aae29b154",
            ),
        ],
    },
    Rig {
        name: "docstore",
        extension: "ts",
        pin: "188b8e57cccde2fff44b405b09f43d368212f1782d583eb59b2a8b559b64439d",
        terminal: true,
        minimum: 43,
        reads: &[],
        modules: &[
            (
                "kernel/src/app.ts",
                "6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
            ),
            (
                "kernel/src/autosave.ts",
                "1d44be21c6a25e81e1d77d51c2a24c84348504a19eebb3c1b2ae884b443d34c7",
            ),
            (
                "kernel/src/brand.ts",
                "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
            ),
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/docstore.ts",
                "ec77d566ae551c8831164a5296446a74d33f6aa6870f3f3bf58e319d3e33137b",
            ),
            (
                "kernel/src/docstoreport.ts",
                "087367eaed1fd37aee07bb22fbbf8e86197ee52fb48cdda2104d17a9262a6662",
            ),
            (
                "kernel/src/net.ts",
                "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
            ),
            (
                "kernel/src/save.ts",
                "e091df8c5df49ad7ecfd1029a7f39a33ae4f41079f9c8720b060f92feb2659ba",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
            (
                "kernel/src/sync/blobs.ts",
                "814f041dda20ac386f3f8b5973c8502dd835f2ec4c5e5535c7744317a8b7a41b",
            ),
            (
                "kernel/src/sync/online.ts",
                "92c0e5afcda2145dacaf5f1deacdd6e54f3a60c808279edf5dfcf18a4c5eddaf",
            ),
            (
                "kernel/src/update.ts",
                "07807a7d15fc0cedf67c87fcbe22ec1260cbef01a7b1c27c557f1aa50a7fb48b",
            ),
        ],
    },
];
