// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 43; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
//!
//! Both rigs end with `if (failures) process.exit(1)`, so neither is a reviewed
//! terminal-exit rig: on success the original body simply ends and the native
//! driver's manual completion publishes the original `checks`/`failures`.
//!
//!   * `blobs` replaces the network global with its own in-process fake, which is
//!     only possible under the reviewed event-loop profile (there the refused
//!     network globals are writable bindings, as they are in Node). It reads no
//!     repository file; its whole graph is the kernel blob path plus the slides
//!     re-export the rig imports.
//!   * `spaces-undo` is one of the two spaces rigs that cannot be handed to Node
//!     directly (`store.ts` imports `./model` without an extension). The native
//!     bundler already resolves and transforms the whole graph, so no reviewed
//!     resolve-hook registration is involved; the graph is listed in full,
//!     including the pinned generated runtime bytes it reaches through
//!     `spaces/src/runtime.ts`. It reads no repository file.
use super::Rig;
pub(super) const MIGRATION43: &[Rig] = &[
    // scripts/test-blobs.ts
    Rig {
        name: "blobs",
        extension: "ts",
        pin: "4e1eaa79c072c70a200441d64a83ff5f5611adf1cd8ffb029adbc9a7bbdb7b30",
        terminal: false,
        minimum: 7,
        reads: &[],
        modules: &[
            (
                "kernel/src/net.ts",
                "7bd2d3121623730f4d2d2284757f365db637219df1d61a41b8fb53e09bb0b22a",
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
                "slides/src/sync/blobs.ts",
                "5e8a06d192ca4d58832c2baf1185241302d719e210c0016df549f70d6a7eebb9",
            ),
        ],
    },
    // scripts/test-spaces-undo.ts
    Rig {
        name: "spaces-undo",
        extension: "ts",
        pin: "3eddf5620a0fbdc222565e352fdd8d6148778822f740c9edbb9e7c7c22ad3c87",
        terminal: false,
        minimum: 49,
        reads: &[],
        modules: &[
            (
                "kernel/src/brand.ts",
                "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
            ),
            (
                "kernel/src/docfields.ts",
                "76cda4a200fd2b35305d7b4d0b4d31df6fb954c537768d5760794bc41cc53c69",
            ),
            (
                "kernel/src/i18n.ts",
                "f0aeb00813a48d11036de43b03ace84efd4e705ccd3529dd25b123d75c636423",
            ),
            (
                "kernel/src/runtime.ts",
                "1d0893a8dd49acf30db6270d9b0c68aa90b70b06986005da9dd6259d3148dbd2",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
            (
                "kernel/src/sync/crdt.ts",
                "577e538a0c856d15bfde67deb57e4e3b58920b55a0860254a1f0e08978fdf6ea",
            ),
            (
                "spaces/src/designs.ts",
                "9c2c5bdff6dadb083ec06b2886ae9d61d0fedde1fb7a2fe13abca2b4e159e43c",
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
                "spaces/src/fields-query-compat.ts",
                "63ceeee6ab147249740720194d6ac22ab957dfdaa925cd6ffd35ce46d9d80535",
            ),
            (
                "spaces/src/fields.ts",
                "2ab7122aaec1ef3767b80461f499d8ac1dc1edee7f6ba376fc9aa7d5f35862ba",
            ),
            (
                "spaces/src/footnotes.ts",
                "cd2590cfa52c1639df9fd9f761dd0bc4d1c43018b702926e2e40f095e0569bbe",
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
                "spaces/src/index-links.ts",
                "10f16992a4b2f75824807710e20c600b999ccddc9491fc161584ef3561d33cef",
            ),
            (
                "spaces/src/journal.ts",
                "56ecb3e744eb849f7550911e3c0c7935a00857221a8148f762ac6a7ce04d7751",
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
                "spaces/src/observe.ts",
                "8abab5b5d5d51795d1f1201b27b91db54183f4dd58c53fbefa802b67e81bbef2",
            ),
            (
                "spaces/src/periods.ts",
                "4b8d9ea106e9016e673df107ddb64a3a36f6b1723d6a2ce25f8d94c170f24a57",
            ),
            (
                "spaces/src/portable.ts",
                "e3043936b40695558b4dc263ef70041aa63957304d86651b0b5d63631189dd92",
            ),
            (
                "spaces/src/query-compat.ts",
                "d9362684639bd309293f6e0e9374aa3312598797b488153232b4899a7f362b76",
            ),
            (
                "spaces/src/query-runtime.ts",
                "e0d944cdc16d063c91d1e545db5f8c82b92433d698c79a0981c136b382cfabc8",
            ),
            (
                "spaces/src/query.ts",
                "0d53d68bf579c727cb78c0d3b75454cde89121330059fe89a24668bef9a80a47",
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
                "spaces/src/store.ts",
                "795df8df33c35a7d1237645a5acff93cd21df63bde306b270f31d02b996646f0",
            ),
            (
                "spaces/src/sync/crdt.ts",
                "a7b228315e662e02ecc0413eba2beefdb7c3c5a0986c0ac8412b84ed55a69336",
            ),
            (
                "spaces/src/tags.ts",
                "0dcdf791cc559c142fd19243561eed344bb69454a1f56c922c84042776774c0d",
            ),
            (
                "spaces/src/templates.ts",
                "16815892e08a56a9f6cfccb2244ad929e9fa058897e30c5b11b6a44b93401eb8",
            ),
            (
                "spaces/src/trail.ts",
                "f148ef348a131c41157c6c27be9768213fdc97bce45e7786ddd17d8aae29b154",
            ),
        ],
    },
];
