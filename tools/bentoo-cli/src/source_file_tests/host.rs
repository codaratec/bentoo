// SPDX-License-Identifier: MIT
// Complete original entries and actual native esbuild runtime graphs reviewed at bbb22fcc.
// Fixed approval pins: never regenerated from the current checkout at build/test time.
use super::Rig;
pub(super) const HOST: &[Rig] = &[
    Rig {
        name: "webext-update",
        extension: "ts",
        pin: "3e3cb48ca508b1cb0fb81d12f5e8e122aade47d1701977ad04be45b15d5548a5",
        terminal: false,
        minimum: 34,
        reads: &[],
        modules: &[
            (
                "home/webext/src/db.js",
                "cc3500e30a6d213156b6664b4c9b6c1c1a7da52f89dca97820015182608ca5b3",
            ),
            (
                "home/webext/src/update.js",
                "d199458eb427e38bd22bcdf19db7e00a0fd5b8ff50026af6b6b2f8841f765f73",
            ),
        ],
    },
    Rig {
        name: "webext-route",
        extension: "ts",
        pin: "23ae559adbbfa4f3d5fa731aee0f7ce293247c79c3356810311c789b6fc9072e",
        terminal: false,
        minimum: 14,
        reads: &[],
        modules: &[(
            "home/webext/src/route.js",
            "5ebad6110adafe48ce67e297a93191861614f31967349f44f3a1772fa168d070",
        )],
    },
    Rig {
        name: "storage",
        extension: "ts",
        pin: "d487420120025fba859d63cfecb5c386d6f27bbe358d6a109b0dc9fa57a1d18d",
        terminal: false,
        minimum: 21,
        reads: &[],
        modules: &[
            (
                "kernel/src/brand.ts",
                "d42745b86a08c07ef8848945f504d62884b3d8a1d6a166902e57528f2a8f0d86",
            ),
            (
                "kernel/src/i18n.ts",
                "f0aeb00813a48d11036de43b03ace84efd4e705ccd3529dd25b123d75c636423",
            ),
            (
                "kernel/src/storage.ts",
                "a9032f01240ee24ca2ba968d8373def1dfe30978cd76e5f57c1f0f7de50a0a77",
            ),
        ],
    },
    Rig {
        name: "ui-toggle",
        extension: "ts",
        pin: "8ca08d6f01a0dc8964be3ce70183ed774d83654c087db45c3622ad2f7858aa12",
        terminal: true,
        minimum: 61,
        reads: &[
            "kernel/src/ui/toggle.css",
            "slides/src/styles.css",
            "spaces/src/styles.css",
            "dash/src/styles.css",
            "type/src/styles.css",
        ],
        modules: &[
            (
                "kernel/src/ui/toggle.ts",
                "7b2dccadbcf475d40534c24b7a7c379dcdc0307de26a97dd8be2f57844e24b6c",
            ),
            (
                "scripts/lib/ui-theme-guard.ts",
                "cd44ff7eaf3e6ded6a84e940323905695b876c453d641985b2c6621d4ec2f5ca",
            ),
        ],
    },
    Rig {
        name: "ui-dialog",
        extension: "ts",
        pin: "2d257e7594188fed667ea6d9609447af2149d5fef3045a6c7cb447dfae73dd95",
        terminal: true,
        minimum: 66,
        reads: &[
            "kernel/src/ui/dialog.css",
            "slides/src/styles.css",
            "spaces/src/styles.css",
            "dash/src/styles.css",
            "type/src/styles.css",
        ],
        modules: &[
            (
                "kernel/src/ui/dialog.ts",
                "002e6f5fde0242b2e826019b70922e094ead5b4f4a7d59274baba908c7641487",
            ),
            (
                "scripts/lib/ui-theme-guard.ts",
                "cd44ff7eaf3e6ded6a84e940323905695b876c453d641985b2c6621d4ec2f5ca",
            ),
        ],
    },
    Rig {
        name: "ui-menu",
        extension: "ts",
        pin: "a5e87a7d1d86739cb48214210ac138e276dccde0360b4caaeeb3d0190a9f7540",
        terminal: true,
        minimum: 118,
        reads: &[
            "kernel/src/ui/menu.css",
            "slides/src/styles.css",
            "spaces/src/styles.css",
            "dash/src/styles.css",
            "type/src/styles.css",
        ],
        modules: &[
            (
                "kernel/src/ui/menu.ts",
                "defe9b4605bceebbb404fa164e0413fd5376ae0db1f5c0ade00a25bacfede6df",
            ),
            (
                "scripts/lib/dash-dom.ts",
                "9b946af52100fdf3f05a2d384e59bb343b8446aab0e58e2a9356f54dc39d932b",
            ),
            (
                "scripts/lib/ui-theme-guard.ts",
                "cd44ff7eaf3e6ded6a84e940323905695b876c453d641985b2c6621d4ec2f5ca",
            ),
        ],
    },
    Rig {
        name: "slides-schema",
        extension: "ts",
        pin: "fcecb093e23c404033efe5d929db7a4170e7b76b6d8a42bd947996b44c69389f",
        terminal: true,
        minimum: 50,
        reads: &[
            "slides/package.json",
            "schema/slides.json",
            "schema/slides-1.3.0.json",
            "slides/src/main.ts",
            "slides/src/model.ts",
            "slides/src/save.ts",
            "scripts/postbuild-compress.mjs",
            "site-src/llms.txt",
            "scripts/release.mjs",
        ],
        modules: &[
            (
                "kernel/src/geom.ts",
                "f200a11b82cf23f9d3cdb3982356063ba44dfd6f612b040da9e1076d26f13b36",
            ),
            (
                "kernel/src/tips.ts",
                "36c334d8acd0615b929b71984a06a86c489843530dd63a56c49639e2bf1a9068",
            ),
            (
                "slides/src/components.ts",
                "d85cbd037e80fb6431fb9fa1a68f0aefdc05fc4e1d7e2beff06b8f5c3e42f17e",
            ),
            (
                "slides/src/connectors.ts",
                "c1aa742dec44f1b85fec30194284a3441c44930f70366b08b437669a65ff2a1f",
            ),
            (
                "slides/src/derive.ts",
                "591a8f88f44b2085be83ff91bc2c5c3f97d5b2877cb3bcd53fcba6b1cfede931",
            ),
            (
                "slides/src/envelope.ts",
                "fdb4645d7388c35276568339535ad4a4f374cbae1865085ce984dad5af63dd2b",
            ),
            (
                "slides/src/layout.ts",
                "f35bc2f23f7775f8eb0b6e139172327664004ab23219ac5c22c4a50ee66df9c1",
            ),
            (
                "slides/src/model.ts",
                "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
            ),
            (
                "slides/src/modelkeys.generated.ts",
                "f7c303fd72d43da94899066595b9b6bdd34041567c22401818a25e8be1288ae6",
            ),
            (
                "slides/src/palette.ts",
                "8ffb3f1d58a6efe100c261696e39ab3b3b379daa2cd52be88059d58d76976dbb",
            ),
            (
                "slides/src/schema.ts",
                "2260b65b0aecf499aa15f2872eb4572d923f1365fd709bdeb44a65ce0f8a4cf9",
            ),
            (
                "slides/src/stacks.ts",
                "88325234d7de28585d7ba0c9e5025c1befcfa351a24c423eb0be2b62de4c3735",
            ),
            (
                "slides/src/starterdeck.ts",
                "9d5de75534024c66874365c2fd98b8ca7d1725b75c5564d74b39c524e7fa552b",
            ),
            (
                "slides/src/tips.ts",
                "d94a894001968423cf3c9d2a3b61dc4a54897e931df558aee604f9f6ea227b4f",
            ),
            (
                "slides/src/tokens.ts",
                "b6511f1179efcf45daa4a21f242c60508b15c79f20658f3b090174fba73ecc0d",
            ),
            (
                "slides/src/untrusted.ts",
                "773d0ce6ad17ea4e5e4b66ed6ea29209f33b831b5b3757286536aeadff4dc3f6",
            ),
        ],
    },
    Rig {
        name: "export-secrets",
        extension: "ts",
        pin: "8787d9f51b8d79a04c6f9c7fd2c58c8486e583e8b4665583470496ce0fd548f9",
        terminal: false,
        minimum: 104,
        reads: &[
            "slides/src/editor/editor.ts",
            "slides/src/model.ts",
            "slides/src/envelope.ts",
            "slides/src/untrusted.ts",
            "slides/src/main.ts",
            "slides/src/save.ts",
            "slides/src/autosave.ts",
            "slides/src/present.ts",
            "slides/src/share.ts",
            "spaces/src/about.ts",
            "spaces/src/main.ts",
            "spaces/src/editor.ts",
            "spaces/src/model.ts",
            "spaces/src/share.ts",
            "dash/src/about.ts",
            "dash/src/main.ts",
            "dash/src/model.ts",
            "dash/src/share.ts",
            "dash/src/sync/online.ts",
            "type/src/about.ts",
            "type/src/main.ts",
            "type/src/editor.ts",
            "type/src/model.ts",
            "type/src/embed.ts",
            "type/src/share.ts",
            "type/src/collab.ts",
            "kernel/src/docfields.ts",
        ],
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
                "kernel/src/sync/crdt.ts",
                "577e538a0c856d15bfde67deb57e4e3b58920b55a0860254a1f0e08978fdf6ea",
            ),
            (
                "slides/src/audience.ts",
                "12d83d69f11da7edbb09fd6982c5da95d8e69858badfb834238fc5a43a145267",
            ),
            (
                "slides/src/docclass.ts",
                "1d1d32e0be7e129c7b95e52b8b61ef1d437cb6abd48892b9f05de1d49cae1edf",
            ),
            (
                "slides/src/envelope.ts",
                "fdb4645d7388c35276568339535ad4a4f374cbae1865085ce984dad5af63dd2b",
            ),
            (
                "slides/src/model.ts",
                "00986ecabeb3e6b7b4308e5dc60518a4ff615125df16ee07e046a65a384588a9",
            ),
            (
                "slides/src/sync/crdt.ts",
                "06cefe63c42020f4b48b2b8cfc338ce3d20c511a9261907caa1a4c89521936a1",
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
                "type/src/editor.ts",
                "add995746f67d12a74e077d93168d9cfd05db2c5935ba690a40c44e07aba94b0",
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
                "type/src/paginate.ts",
                "a98a453f6bb1d0b0fe059dce50cd548f2f520cd75fb588273c55146020b17cda",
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
                "type/src/store.ts",
                "8ae9bf2760fb36ae97011e9cb1a641c2806ac96401742510d1c5580083db2c17",
            ),
            (
                "type/src/svgsafe.ts",
                "899e6064d185bd49756bde05fc2cb2b0d298c4b9df270494456e6f683ce0a0c3",
            ),
            (
                "type/src/sync/crdt.ts",
                "15bbfcfb2b345a04ffe27e69fff3b83eb1dd6bf36c1c1232c100d76897a90d82",
            ),
            (
                "type/src/track.ts",
                "e134fd034ee58639e34a34ed6da84d89e3a7eb62a13effaf40927c7369f5cc8e",
            ),
            (
                "type/src/xref.ts",
                "f777f7df219c00f764b8fab3ce7e9a07ba736dc2ca734d908ea8fc56f783fb0f",
            ),
        ],
    },
    Rig {
        name: "webauthn",
        extension: "ts",
        pin: "163dc8aa75d00c54756c7b601610cfbb7787f8fecf5f8f31ba5c3ffd3a9375bf",
        terminal: true,
        minimum: 366,
        reads: &["kernel/fixtures/webauthn-v1.json"],
        modules: &[
            (
                "kernel/src/address.ts",
                "1f1e030bd1292ab6c2eaa9a76814a44914c401accfd86ff271e729a429b3f048",
            ),
            (
                "kernel/src/display-table.ts",
                "9e8c47ac559274ce4d92534bf60695623351a3c83a11a3e3017a784afc9f28c5",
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
];
