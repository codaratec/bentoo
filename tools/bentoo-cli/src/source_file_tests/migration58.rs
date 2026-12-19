// SPDX-License-Identifier: MIT
//! Complete original sources admitted in migration 58; never generated at build time.
//!
//! No original Node trace was taken for this migration. Each rig was read, its
//! import closure was bundled with the pinned native esbuild to find the modules
//! to stage and pin, and the native driver alone measured it: the unchanged rig
//! runs to its own success summary, and `minimum` is the count of that run.
//!
//! Eight rigs that needed only capabilities earlier migrations had already
//! reviewed, each registered where its own source says it belongs:
//!
//!   * `type-rust-pagination`, `dash-xlsx-package` and `dash-session-replace`
//!     import `assert` from `node:assert/strict` and call the default export
//!     itself or `assert.equal`/`assert.ok`/`assert.deepStrictEqual` inside their
//!     own helpers. A failing check is a thrown original assertion, so each
//!     keeps only a `checks` counter: the checks-only shape `form-rust-runtime`
//!     set. The reviewed bridge's default export was callable all along.
//!   * `dash-xlsx-package` compares preserved package parts with sixteen
//!     `Buffer.from(bytes)` paired into eight `equals`. It rides the closed
//!     byte-compare bridge together with the assertion bridge, the first rig to
//!     combine the two.
//!   * `dash-xlsx-package` and `dash-session-replace` read one independent
//!     openpyxl workbook as bytes.
//!   * `dash-session-replace` drives real `SyncSession`s (an interval heartbeat
//!     it clears itself), awaits its own settle timers and replaces `fetch`
//!     while it runs; `dash-surfaces` awaits one settle timer. Both ride the
//!     reviewed Node event-loop profile.
//!   * `dash-surfaces` registers the reviewed CSS-only hook in its one-line
//!     spelling and keeps two stylesheets pinned. It reads four dash sources
//!     as text; two of them are modules of its own graph as well.
//!   * `type-rust-pagination` and `type-share` register the TypeScript resolve
//!     hook.
//!   * `type-share` and `spaces-copytiers` list an app's top-level `.ts`
//!     sources and read the ones they check; `directory` lists the worker's
//!     source directory and reads every file in it. Each rides one directory
//!     rule.
//!   * `spaces-copytiers` and `spaces-invite` locate the repository by walking
//!     up from the working directory, so both carry the CWD context.
//!   * `directory` is the one terminal rig: it counts `passes`/`fails` and
//!     ends `process.exit(fails)`.
//!   * The other seven are not terminal. Four end with the failure-only
//!     `if (failures) process.exit(1)`, which a passing run never reaches, and
//!     three never call exit at all; the driver's manual completion publishes
//!     their counters.
//!
//! Admitted and then withdrawn in this migration: none.
//!
//! Screened by reading, attempted under the driver, and not admitted:
//!
//!   * `slides-starterdeck` and `spaces-save-revisions` keep a `failures`
//!     counter and no `checks` binding. Their passing checks are calls of a
//!     helper, and the reviewed observer profiles that count such calls were
//!     pinned to other rigs: the first fits the const-arrow profile as it
//!     stands, the second declares its helper as a function and needs that
//!     profile's non-terminal twin.
//!   * `type-rust-math` compares parse trees carrying enumerable accessors,
//!     which the reviewed assertion comparator refuses.
//!   * `type-embed` is stale on main independently of Node: it expects the
//!     fallback embed still to say `Bento Slides`, and `type/src/embed.ts` has
//!     mapped that app to `bentoo/slides` since the rename.
//!
//! Screened by reading and not attempted:
//!
//!   * `type-compare` and `webext-library` read a built shell (the first by
//!     listing its directory): an ignored build artifact, outside the tracked
//!     inventory a snapshot admits.
//!   * `dash-xlsx-independent` keeps no counter of its own; its checks are
//!     `assert` calls only, which the counting contract does not admit for it.
//!   * `dash-rust-pivot` registers a `resolve` hook that answers stylesheets
//!     with a `data:` module (the reviewed hook is `load`-only) and branches on
//!     a command-line flag.
//!   * `webext-i18n-runtime` imports a `data:` URL it builds at runtime, which
//!     the worker's content security policy refuses.
//!   * `dash-dates` and `spaces-rust-query` assign `process.env.TZ`.
//!   * `home-inspector` evaluates its subject with `new Function`.
//!   * `doc-index` needs `createHash` and keeps only a `failed` counter;
//!     `form-box` needs `webcrypto` beside `createHash` and a raw digest.
use super::Rig;
pub(super) const MIGRATION58: &[Rig] = &[
    Rig {
        name: "type-rust-pagination",
        extension: "ts",
        pin: "b3cc6e48738e75ceb62503ce2356ab7fde411bf514ff01e5ce6fa79cb31a9c07",
        terminal: false,
        minimum: 4854,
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
                "kernel/src/svgsafe.ts",
                "b2211b3f1e1aa175611c44f1d01ec27f6cf4a252f9979af6acab5a8c87d0470f",
            ),
            (
                "type/src/canon.ts",
                "4cb21daac74193050cea741b831646d7aaf2fef9e5c3728ff3d91cff5bd0b3e9",
            ),
            (
                "type/src/cite.ts",
                "63eb617204f0c5234e88b7bcd578213e3abddc576fa9db29fd9efaa7e209938f",
            ),
            (
                "type/src/cite/bibtex.ts",
                "a17b5310353850f5cd21944183d8662db12fa2734b9d2e325227f5d22e3bce36",
            ),
            (
                "type/src/cite/format.ts",
                "8b084ecb09408a326af9ce57166f899352fa92dd2d4faf67b089b02b6f17a244",
            ),
            (
                "type/src/cite/types.ts",
                "63101da7749e3806dce000f0e7299a03193a5eae59cfd186ef3bf7a54b1177c1",
            ),
            (
                "type/src/comments.ts",
                "cbcb46411c19640668a80307cfe58bd7302056bb34b37302ae4341f04126535d",
            ),
            (
                "type/src/docclass.ts",
                "ccecf7818375adaae98981cfa140702172cb3f7aca82f14bdaa1bd878e7adfd6",
            ),
            (
                "type/src/docstyles.ts",
                "dc65ec57dea6d4bbe474cb2d190baa62cc2bdb606547b5dac0170247921c6237",
            ),
            (
                "type/src/embed.ts",
                "53cd1d31335458bb9cc72a3dcbc66f2a5b6a5eb74405bb806544af50114afafe",
            ),
            (
                "type/src/features.ts",
                "a3487804bbbbd424771f0934644e58c616ed168572d15e3ca7e254ae7a11d5cb",
            ),
            (
                "type/src/fields.ts",
                "0a099a5ee7f6d7135a937630b6fcac66c5190ca07b58442ca2ac48399c218716",
            ),
            (
                "type/src/i18n.ts",
                "5717ffe80c9a4e4781c1290834c789d67bb1d5f8c83a90fbda40396f9520a2ff",
            ),
            (
                "type/src/i18n/packed.ts",
                "bf34cc078995afca73035b2a62b2c4b1c501c949eb491a58e976668f161caa4a",
            ),
            (
                "type/src/inline.ts",
                "ddf86ebbee34b430304af4ad2e2335d713f56749e8f5ef42d156f6433d8652e6",
            ),
            (
                "type/src/layout-compat.ts",
                "3916b28e0266e25b3ec134de70cd8ec0eafb34113cc3b80bc52f8f1e8b7162ba",
            ),
            (
                "type/src/layout-core.ts",
                "2075b2be3abdaff4eaf072b21f96c694dafbbbaddf5d0b415f5f2294759755cd",
            ),
            (
                "type/src/layout.ts",
                "c2bc18ffcc7cec96c6d6ae038589b53e25523958e6f2fc42f6dccce78385a57f",
            ),
            (
                "type/src/math.ts",
                "77808dd457370c7464e8e97c3c4d1f0db1df7e751c3d8172eb9677499b2bc8b9",
            ),
            (
                "type/src/math/layout-compat.ts",
                "1fbca4d549bcefef3665702742d28b5b3d1e7974f5954a45722a37372a3691d8",
            ),
            (
                "type/src/math/layout.ts",
                "9d9508d60e1dac186225e3d370247021de63ef17ccc58200b9c87b946a86d39b",
            ),
            (
                "type/src/math/parse-compat.ts",
                "be86ac5f662c06024e831ddb288f1173e6466334c64144c23680bfa988559e33",
            ),
            (
                "type/src/math/parse.ts",
                "b3f34d3a61237d5fb108cfec2d28eeb49fc0c94f102a24393c9dadbb6e87c2e8",
            ),
            (
                "type/src/math/runtime.ts",
                "571b6b087edc93f0fb8864705d657844a7d26f34b013ed7ea706afbe28f1be5d",
            ),
            (
                "type/src/math/symbols-compat.ts",
                "a302b4a75eb7b3eab3489cab764be173a3b7f0f539cd735de1c5dc93f1a5e3d3",
            ),
            (
                "type/src/model.ts",
                "607a2c2fab3060678f4ef341d9c19ecdc9d2558db5e160425ea3a505e0284c32",
            ),
            (
                "type/src/paginate-compat.ts",
                "227ebb14fb58fdc69dff6b5410caace61cb0c530d277e695f679728ca4e99875",
            ),
            (
                "type/src/paginate-runtime.ts",
                "db1b799085bc4da5c56a3b65ab9aa47afe9c5eb77359eaeac86ed532a7abc169",
            ),
            (
                "type/src/render.ts",
                "43152751dc021848e5b053f0f5abebf9a9e94c15af78e88aa755e08811494668",
            ),
            (
                "type/src/runtime-bytes.generated.ts",
                "334827f63cbbbb91add0f54f8accd76184a0c4a7f3fc657ebf80ff5078bec3eb",
            ),
            (
                "type/src/runtime.ts",
                "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
            ),
            (
                "type/src/sha256.ts",
                "73e524a83adf6571dba508cd53234095d77bcf52686ab71e00afc29df6aae3d4",
            ),
            (
                "type/src/svgsafe.ts",
                "899e6064d185bd49756bde05fc2cb2b0d298c4b9df270494456e6f683ce0a0c3",
            ),
            (
                "type/src/xref.ts",
                "f777f7df219c00f764b8fab3ce7e9a07ba736dc2ca734d908ea8fc56f783fb0f",
            ),
        ],
    },
    Rig {
        name: "type-share",
        extension: "ts",
        pin: "91912085a7243497d399949605920fe1a3f78dc79d6177a4d5385a82577ab640",
        terminal: false,
        minimum: 120,
        reads: &["type/src/autosave.ts", "type/src/collab.ts"],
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
                "kernel/src/i18n.ts",
                "f0aeb00813a48d11036de43b03ace84efd4e705ccd3529dd25b123d75c636423",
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
                "kernel/src/svgsafe.ts",
                "b2211b3f1e1aa175611c44f1d01ec27f6cf4a252f9979af6acab5a8c87d0470f",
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
            (
                "type/src/canon.ts",
                "4cb21daac74193050cea741b831646d7aaf2fef9e5c3728ff3d91cff5bd0b3e9",
            ),
            (
                "type/src/cite.ts",
                "63eb617204f0c5234e88b7bcd578213e3abddc576fa9db29fd9efaa7e209938f",
            ),
            (
                "type/src/cite/bibtex.ts",
                "a17b5310353850f5cd21944183d8662db12fa2734b9d2e325227f5d22e3bce36",
            ),
            (
                "type/src/cite/format.ts",
                "8b084ecb09408a326af9ce57166f899352fa92dd2d4faf67b089b02b6f17a244",
            ),
            (
                "type/src/cite/types.ts",
                "63101da7749e3806dce000f0e7299a03193a5eae59cfd186ef3bf7a54b1177c1",
            ),
            (
                "type/src/comments.ts",
                "cbcb46411c19640668a80307cfe58bd7302056bb34b37302ae4341f04126535d",
            ),
            (
                "type/src/docclass.ts",
                "ccecf7818375adaae98981cfa140702172cb3f7aca82f14bdaa1bd878e7adfd6",
            ),
            (
                "type/src/docstyles.ts",
                "dc65ec57dea6d4bbe474cb2d190baa62cc2bdb606547b5dac0170247921c6237",
            ),
            (
                "type/src/embed.ts",
                "53cd1d31335458bb9cc72a3dcbc66f2a5b6a5eb74405bb806544af50114afafe",
            ),
            (
                "type/src/features.ts",
                "a3487804bbbbd424771f0934644e58c616ed168572d15e3ca7e254ae7a11d5cb",
            ),
            (
                "type/src/fields.ts",
                "0a099a5ee7f6d7135a937630b6fcac66c5190ca07b58442ca2ac48399c218716",
            ),
            (
                "type/src/i18n.ts",
                "5717ffe80c9a4e4781c1290834c789d67bb1d5f8c83a90fbda40396f9520a2ff",
            ),
            (
                "type/src/i18n/packed.ts",
                "bf34cc078995afca73035b2a62b2c4b1c501c949eb491a58e976668f161caa4a",
            ),
            (
                "type/src/inline.ts",
                "ddf86ebbee34b430304af4ad2e2335d713f56749e8f5ef42d156f6433d8652e6",
            ),
            (
                "type/src/layout-compat.ts",
                "3916b28e0266e25b3ec134de70cd8ec0eafb34113cc3b80bc52f8f1e8b7162ba",
            ),
            (
                "type/src/layout-core.ts",
                "2075b2be3abdaff4eaf072b21f96c694dafbbbaddf5d0b415f5f2294759755cd",
            ),
            (
                "type/src/layout.ts",
                "c2bc18ffcc7cec96c6d6ae038589b53e25523958e6f2fc42f6dccce78385a57f",
            ),
            (
                "type/src/math.ts",
                "77808dd457370c7464e8e97c3c4d1f0db1df7e751c3d8172eb9677499b2bc8b9",
            ),
            (
                "type/src/math/layout-compat.ts",
                "1fbca4d549bcefef3665702742d28b5b3d1e7974f5954a45722a37372a3691d8",
            ),
            (
                "type/src/math/layout.ts",
                "9d9508d60e1dac186225e3d370247021de63ef17ccc58200b9c87b946a86d39b",
            ),
            (
                "type/src/math/parse-compat.ts",
                "be86ac5f662c06024e831ddb288f1173e6466334c64144c23680bfa988559e33",
            ),
            (
                "type/src/math/parse.ts",
                "b3f34d3a61237d5fb108cfec2d28eeb49fc0c94f102a24393c9dadbb6e87c2e8",
            ),
            (
                "type/src/math/runtime.ts",
                "571b6b087edc93f0fb8864705d657844a7d26f34b013ed7ea706afbe28f1be5d",
            ),
            (
                "type/src/math/symbols-compat.ts",
                "a302b4a75eb7b3eab3489cab764be173a3b7f0f539cd735de1c5dc93f1a5e3d3",
            ),
            (
                "type/src/merge.ts",
                "24551c9ca93130bfc16fa422a6c6914450ef066ed63413123ec7d4175d67c99c",
            ),
            (
                "type/src/model.ts",
                "607a2c2fab3060678f4ef341d9c19ecdc9d2558db5e160425ea3a505e0284c32",
            ),
            (
                "type/src/render.ts",
                "43152751dc021848e5b053f0f5abebf9a9e94c15af78e88aa755e08811494668",
            ),
            (
                "type/src/restorerules.ts",
                "e55df033a55ed180796a3ac19ad6fd325bc29de6cdac834809e6749c34d2477b",
            ),
            (
                "type/src/runtime-bytes.generated.ts",
                "334827f63cbbbb91add0f54f8accd76184a0c4a7f3fc657ebf80ff5078bec3eb",
            ),
            (
                "type/src/runtime.ts",
                "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
            ),
            (
                "type/src/sha256.ts",
                "73e524a83adf6571dba508cd53234095d77bcf52686ab71e00afc29df6aae3d4",
            ),
            (
                "type/src/share.ts",
                "860a1230db94c5d23b8eb9909ac614823dbb5690c32dae449f08560327a95167",
            ),
            (
                "type/src/store.ts",
                "8ae9bf2760fb36ae97011e9cb1a641c2806ac96401742510d1c5580083db2c17",
            ),
            (
                "type/src/svgsafe.ts",
                "899e6064d185bd49756bde05fc2cb2b0d298c4b9df270494456e6f683ce0a0c3",
            ),
            (
                "type/src/sync/online.ts",
                "96e8a1e2cc2a22c9e09922780beae8ae293f3849f54b7605549b9397a6605aba",
            ),
            (
                "type/src/xref.ts",
                "f777f7df219c00f764b8fab3ce7e9a07ba736dc2ca734d908ea8fc56f783fb0f",
            ),
        ],
    },
    Rig {
        name: "dash-surfaces",
        extension: "ts",
        pin: "aafb3a05068d54190bcd2e06bbc5b0502f58bb44a412eb262195ee804a61ce68",
        terminal: false,
        minimum: 39,
        reads: &[
            "dash/src/about.ts",
            "dash/src/main.ts",
            "dash/src/saveui.ts",
            "dash/src/settings.ts",
        ],
        modules: &[
            (
                "dash/src/about.css",
                "fd9a30ec23cff78e19e7ba456f20fb555bf6ebc9132fb94f9efe397875466447",
            ),
            (
                "dash/src/about.ts",
                "70edeb6a27fc8c903d6e3325c7883e2b84a84bc48427d68c1c34178659bf7ea8",
            ),
            (
                "dash/src/dialog.ts",
                "6472c86a7c8369af61f6478b24c7593eb0886dcc4da824a550b310c0f837c5a3",
            ),
            (
                "dash/src/i18n.ts",
                "68c3b61ad1e02e14a5162bc383d5cef2fe3eb9a333f486bf3bc7d902afa9d397",
            ),
            (
                "dash/src/i18n/packed.ts",
                "52bab4a1ca026241e0aeaabc629100c5aafdaa3b0eb8a5423dfaa411af17707c",
            ),
            (
                "dash/src/model.ts",
                "a448ca26e05c725b30f96b1b0fa69969cd2d1a6bf6851b54539b37019f1f92a1",
            ),
            (
                "dash/src/placement.ts",
                "9d61aa1f9b1f303aa7300150aa6123445caa9811ad0614f15ce65d0a03b819af",
            ),
            (
                "dash/src/recovery.css",
                "513e1f30783df7ec2ac970a25acba8005579cd0cf6ec616119a4ceb96a3356e5",
            ),
            (
                "dash/src/recovery.ts",
                "6d17dc0598ee16e30ca32879ae16ef81c5fc787e8c853dbfbde38df4f457fb7b",
            ),
            (
                "dash/src/saving.ts",
                "7dfdf91c7abe14d0853110534d5bb52ec0d2e66dd4c95b7327c8ffc9e60155ae",
            ),
            (
                "dash/src/settings.ts",
                "108bf8594234c0229b401a99416c81df4bf4f6f0acd925d322c81c15b9072f23",
            ),
            (
                "dash/src/sync/online.ts",
                "22e538c37567dbbe30f0847e23402959b7bb7ce609964334665c94230d4f757a",
            ),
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
                "kernel/src/documentvalue.ts",
                "7b180bff677fc31327c47ba3a4c14d9cd22d31239d7699d6b13cd97c25dd719a",
            ),
            (
                "kernel/src/i18n.ts",
                "f0aeb00813a48d11036de43b03ace84efd4e705ccd3529dd25b123d75c636423",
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
                "kernel/src/savequeue.ts",
                "3a8820354d901d0b08ab8eed86b5bacfe1f74ab39e5bbe44e04899a035e2688f",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
            (
                "kernel/src/theme.ts",
                "bfdda43d1b59dd8539c1fc79b09248b5be9c3aee90d78ac07056ee553bb76274",
            ),
            (
                "kernel/src/update.ts",
                "07807a7d15fc0cedf67c87fcbe22ec1260cbef01a7b1c27c557f1aa50a7fb48b",
            ),
            (
                "scripts/lib/dash-dom.ts",
                "9b946af52100fdf3f05a2d384e59bb343b8446aab0e58e2a9356f54dc39d932b",
            ),
        ],
    },
    Rig {
        name: "dash-session-replace",
        extension: "ts",
        pin: "43d7fc5dc535253a1ae701616f8622e51477c1836944c2fa5d44eb461adb2596",
        terminal: false,
        minimum: 59,
        reads: &["scripts/fixtures/dash-excel-independent.xlsx"],
        modules: &[
            (
                "dash/src/a1.ts",
                "08c7c49162654d4dde7b5f33d42400b9997da9432f8d9f046930fd27d4e14ea4",
            ),
            (
                "dash/src/cellformula.ts",
                "a6f07805b8a0b253a1bc0b13b517a0f71f81bde4bcef59d7f12bd665ba0bff6c",
            ),
            (
                "dash/src/chart.ts",
                "12401f3c54beb96c143081efd7d206543bbdc92f15af693235b3ecc03894a8b2",
            ),
            (
                "dash/src/color.ts",
                "24ab93480f063454fc089a7805c35a2e1fc0d26a4dc7ae0ae9c514b44e82a732",
            ),
            (
                "dash/src/datavalid.ts",
                "fe851d39c99556c681c70c72700d590726a264af9e375bc10549b5e9cf726841",
            ),
            (
                "dash/src/datetime.ts",
                "94fac4aff76f058b0a56a8e88d84e73b080d558c8bb8060766a61171efedef7c",
            ),
            (
                "dash/src/filter-recovery.ts",
                "c75eaa4be0ad164b69d9a86148fa8519a444525ed70ad7a95fa30b46bbd39654",
            ),
            (
                "dash/src/filter-reference.ts",
                "36b0162819defd1aaf3c9fffa045faba5fb1f193b21f418a0a753158a10897c7",
            ),
            (
                "dash/src/filter.ts",
                "ae9b054b35c0882ed0be0050419409e3c600b27fb1fc2d1948563388b26496c3",
            ),
            (
                "dash/src/format.ts",
                "18f5dc8420c430c7ad0eb3f6557279fdb9b1510d044aaffc3fe339ae105bf7fa",
            ),
            (
                "dash/src/formula-reference.ts",
                "7c013fee5c34ebb719ed3cdb00cb1837fdfa324dc37d208c97d1479827875d1b",
            ),
            (
                "dash/src/formula.ts",
                "09b0bbc1d441441582019d9240da31ec0c9daede856563d9f350cfe1bc19e442",
            ),
            (
                "dash/src/i18n.ts",
                "68c3b61ad1e02e14a5162bc383d5cef2fe3eb9a333f486bf3bc7d902afa9d397",
            ),
            (
                "dash/src/i18n/packed.ts",
                "52bab4a1ca026241e0aeaabc629100c5aafdaa3b0eb8a5423dfaa411af17707c",
            ),
            (
                "dash/src/import.ts",
                "1964ebb0db5bc9a9d75421f7347fb16770b4fb00c59171d30fa24df36071e40d",
            ),
            (
                "dash/src/model.ts",
                "a448ca26e05c725b30f96b1b0fa69969cd2d1a6bf6851b54539b37019f1f92a1",
            ),
            (
                "dash/src/placedsource.ts",
                "68b4f7ca0f86163166b1e2dbbbe370b327d0fe7c8ce4b29f72ddd5043fa5c6dd",
            ),
            (
                "dash/src/placement.ts",
                "9d61aa1f9b1f303aa7300150aa6123445caa9811ad0614f15ce65d0a03b819af",
            ),
            (
                "dash/src/rowcol.ts",
                "bfea522ba31bf4504479a1aa4dea20d0d96802d73d9c76728278933b6442c524",
            ),
            (
                "dash/src/runtime-bytes.generated.ts",
                "a0dd3c026cc85fe9504932454680c7f3d0f082c1b389e20b0548c5d828fb5be1",
            ),
            (
                "dash/src/runtime.ts",
                "d24e34f6d23bf16014293830328137273af493086fdb90c31f7cc3a5c14c20e6",
            ),
            (
                "dash/src/steps.ts",
                "b15765b4e927f09dc84f58bb272542b4b2cb977631fb4aa625d88538c7cf3373",
            ),
            (
                "dash/src/store.ts",
                "6c797bd418e060b7a5d5b8bc7770f647a349daca70d52ff936676a6033497bc1",
            ),
            (
                "dash/src/structured.ts",
                "da6643319204124190d61cebd3b6ef19724aac3b33fd72de5d978220ab0f5356",
            ),
            (
                "dash/src/sync/crdt.ts",
                "428b54a44e9a4261b826eb4d9dc2169415571cf67093128633a2ff7772bd9d4e",
            ),
            (
                "dash/src/sync/online.ts",
                "22e538c37567dbbe30f0847e23402959b7bb7ce609964334665c94230d4f757a",
            ),
            (
                "dash/src/sync/session.ts",
                "cf88ff9be72863fd227e09a8848d2848293f733274e621e9962351d7774cb82e",
            ),
            (
                "dash/src/tocolumns.ts",
                "753d9a85c73daab039446257b7ec86c35757c622502ff2f50bd873a1ffea2887",
            ),
            (
                "dash/src/xlsx-drawing.ts",
                "6fdba0ce6df84320396a75ce270ab34d535294efb9bb02f86e25392b9721086d",
            ),
            (
                "dash/src/xlsx-metadata.ts",
                "c334ed37fa092231172d60075b9b55955f147d79920dd063ae1a8dd27ff163b4",
            ),
            (
                "dash/src/xlsx-package.ts",
                "1a84102499f8ec595b27368efb8f846316ff04fdb02ed21ad232fa527d2f9276",
            ),
            (
                "dash/src/xlsx-roundtrip.ts",
                "bf03b589e2d9ce3af7d9819a41f1f2a233317961a1e960a537510923202b19fd",
            ),
            (
                "dash/src/xlsx.ts",
                "2dec768290b91bf92b352b5b6686a77c08caf1c2f93556fb8f765a2c177d7b29",
            ),
            (
                "dash/src/zip.ts",
                "8664b4dbe55b5af788faa068903e9c54a54d6a52d4bcc9c56b9c7cd9f1be7527",
            ),
            (
                "kernel/src/anim.ts",
                "07ee321f5a4d48c48ffa9b766625f40bf187f6aa46525b248d60826f283afd33",
            ),
            (
                "kernel/src/app.ts",
                "6f6afb2172a963200d9eaa7bbf7f81e0d56245f3730f9ea9134d557a6ebdb75d",
            ),
            (
                "kernel/src/brand.ts",
                "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
            ),
            (
                "kernel/src/charts.ts",
                "f9fcf639bba40d01c22b0797d570216e69277a6880ace0dad70cf4bf71956e24",
            ),
            (
                "kernel/src/convert/zip.ts",
                "bf4b8023c29752a7a72f54c620d94939ac5512c0eeedb4f4ede153774ad121b9",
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
                "kernel/src/update.ts",
                "07807a7d15fc0cedf67c87fcbe22ec1260cbef01a7b1c27c557f1aa50a7fb48b",
            ),
        ],
    },
    Rig {
        name: "dash-xlsx-package",
        extension: "ts",
        pin: "95fff81daffebaf3ce929ddee5a8c74865af372ec30a791fd3910ce099702060",
        terminal: false,
        minimum: 53,
        reads: &["scripts/fixtures/dash-excel-independent.xlsx"],
        modules: &[
            (
                "dash/src/xlsx-package.ts",
                "1a84102499f8ec595b27368efb8f846316ff04fdb02ed21ad232fa527d2f9276",
            ),
            (
                "dash/src/zip.ts",
                "8664b4dbe55b5af788faa068903e9c54a54d6a52d4bcc9c56b9c7cd9f1be7527",
            ),
            (
                "kernel/src/convert/zip.ts",
                "bf4b8023c29752a7a72f54c620d94939ac5512c0eeedb4f4ede153774ad121b9",
            ),
        ],
    },
    Rig {
        name: "spaces-copytiers",
        extension: "ts",
        pin: "fc2f85d78a70e7beb014f0837efecf78bad49bd82acea1e14707894a07ff0ed9",
        terminal: false,
        minimum: 249,
        reads: &["spaces/src/editor.ts"],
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
                "kernel/src/i18n.ts",
                "f0aeb00813a48d11036de43b03ace84efd4e705ccd3529dd25b123d75c636423",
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
                "kernel/src/sync/online.ts",
                "92c0e5afcda2145dacaf5f1deacdd6e54f3a60c808279edf5dfcf18a4c5eddaf",
            ),
            (
                "kernel/src/update.ts",
                "07807a7d15fc0cedf67c87fcbe22ec1260cbef01a7b1c27c557f1aa50a7fb48b",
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
                "spaces/src/reading.ts",
                "8da4733607d0434a317318270eea342974499962168e815848697a0a758f82d5",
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
        name: "spaces-invite",
        extension: "ts",
        pin: "57cdc470b8303101a19f8c1a4e50facd6a7857fac142ac331255b36883cf984c",
        terminal: false,
        minimum: 68,
        reads: &["kernel/src/sync/crdt.ts"],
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
                "kernel/src/sync/online.ts",
                "92c0e5afcda2145dacaf5f1deacdd6e54f3a60c808279edf5dfcf18a4c5eddaf",
            ),
            (
                "kernel/src/update.ts",
                "07807a7d15fc0cedf67c87fcbe22ec1260cbef01a7b1c27c557f1aa50a7fb48b",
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
        name: "directory",
        extension: "ts",
        pin: "071a5aa2920e74f2756d9cd07cf8e316e36aebd68a03c2abe064ef470c241c31",
        terminal: true,
        minimum: 114,
        reads: &[
            "kernel/fixtures/identity-v1.json",
            "server/directory/wrangler.toml",
        ],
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
            (
                "server/directory/src/address.js",
                "600779434c81c124579f612c7a2b9f25398c0337da852f196acd754984f3176d",
            ),
            (
                "server/directory/src/browsers.js",
                "4456c1363601e5e7dfe7f366fbcdc9c42ff595f3be919ea6ec95aa528c31a6be",
            ),
            (
                "server/directory/src/challenge.js",
                "51698594467ea7f10e460572e04457cb8ca30563ba227c7e41f728be2e941ee4",
            ),
            (
                "server/directory/src/consent.js",
                "9b38e8914369b77a7a8491007fcf1c81969379733669b4d5d3c9e5562fb63930",
            ),
            (
                "server/directory/src/deletion.js",
                "8010cc07bf80f6cfa8a4cd849f19893c4e50f78c89873250e4d008c669e08770",
            ),
            (
                "server/directory/src/devclock.js",
                "3f31ea93d036d27438552f59cbca4eef325634f140442bfac710dd8a5a5b5b4e",
            ),
            (
                "server/directory/src/devdrill.js",
                "746e0c6798bcd412a93b73512cc3195fa1b54602d9aa7a619963d1a1e93d85ca",
            ),
            (
                "server/directory/src/dirkeys.js",
                "64f7fed7a70dc8e4d14f34bac73de9c1140b3396033ffef9cb9121ea7d909a67",
            ),
            (
                "server/directory/src/floor.js",
                "b3360415311012ebb806cb5a3d08b7e2421e1268f88572437bf61c9a2df45e74",
            ),
            (
                "server/directory/src/lever.js",
                "cc59cf0e8bfd6a7f039e3263b031b7c75f23ce054631b7298ad9868b22a0533a",
            ),
            (
                "server/directory/src/links.js",
                "038ce76d8b8670b33c05c0558c12659c8be12ccb8b15ddf19670609ecb81af02",
            ),
            (
                "server/directory/src/mail.js",
                "fac1e526fc63eff3b4506877388d8344fa98302345ba9d5b44c594b11d420e2b",
            ),
            (
                "server/directory/src/obindex.js",
                "7a26d537a43517ee016df248ac33a5b64dfeece38281d955b93a6f8f12b041bf",
            ),
            (
                "server/directory/src/passkey.js",
                "fffb58c3e79636dd49b8071372bc9c5d075959e7a969ac750ae299dc20e4671b",
            ),
            (
                "server/directory/src/retire.js",
                "3352fc536aaac29ca2727fce8408442a9a7d2f3203caa577bd8230363d8479e0",
            ),
            (
                "server/directory/src/roster.js",
                "3b0e425a82a9455596416992cf3d13c29e34cb182cf76acd7fed87c126a1c432",
            ),
            (
                "server/directory/src/rosterlog.js",
                "0065368f0a95cb8e28834783ddef265049b9dae8fe8326217b94c39ff8080d27",
            ),
            (
                "server/directory/src/seam.js",
                "0776743919b3334ebd41f6a46d88845f81b9e8fc97a7d3c6af942c6c4c15af51",
            ),
            (
                "server/directory/src/ses.js",
                "c889bcdacae261043f0b1f8a1c023bcd60bdd7bb9489849cad44109dde753141",
            ),
            (
                "server/directory/src/sns.js",
                "270b05a63a1e1d7e793cfbff0eed306f02727a966c442a30e77e2465a161fc6c",
            ),
            (
                "server/directory/src/voidpage.js",
                "6e77b20ad4b91220ec771f39f58373514de1e409895d5ee5d988cacfcfdddbdd",
            ),
            (
                "server/directory/src/vrf.js",
                "0fd997a18c94ba135799612f5e06f1d8a5a93bdfb4aa9fd428aafcec6eca5258",
            ),
            (
                "server/directory/src/worker.js",
                "96b7d5e4522e92652c3fc48cc39b8e65ebbbea51afd8f95c1ab0dd211cde0deb",
            ),
        ],
    },
];
