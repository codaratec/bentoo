// SPDX-License-Identifier: MIT
//! Complete original sources reviewed in migration 50; never generated at build time.
//!
//! Every entry was derived from the unchanged rig with a developer-side trace under
//! its original Node runtime (exit status, printed assertion count, the repository
//! files it reads) and is re-measured by the native driver once registered.
//!
//!   * `type-canon` audits the document canon across its whole 37-module graph
//!     and reads the pinned main source as text. Its byte assertions ride the
//!     reviewed byte-object bridge, which now also decodes latin1 and
//!     base64url strings in `Buffer.from`. It ends with
//!     `if (failures) process.exit(1);`, so it is not a terminal rig.
//!   * `mail-jmap` drives the real JMAP engine over the pinned jmap mock. Its
//!     byte assertions use `Buffer.alloc` and `equals`, which the reviewed
//!     bridge now admits as audited operations, and its abort scheduling needs
//!     the reviewed event-loop profile. It never exits: the empty final suffix
//!     pins that and the driver's manual completion publishes its original
//!     counters (checks/failures, standard).
//!
//! Deferred with reasons: `webext-connect` imports Node 24's native `argon2`
//! and `gate1` verifies P-256 signatures synchronously through
//! `createPublicKey`/`verify` — both stand-ins would need a full asymmetric
//! or memory-hard implementation; `type-docx-import-fixtures` reads binary
//! DOCX bytes through `readFileSync`, which the reviewed UTF-8 text bridge
//! deliberately does not admit; `mail-jmap`'s mock serves the JMAP API over a
//! real loopback HTTP server (`node:http`), which the worker has no way to
//! listen on.
use super::Rig;
pub(super) const MIGRATION50: &[Rig] = &[
    // scripts/test-type-canon.ts
    Rig {
        name: "type-canon",
        extension: "ts",
        pin: "ff28ee0465e8e81857e056065d388111cc132416a9be01b63edb4eef6cf4c78a",
        terminal: false,
        minimum: 180,
        reads: &["type/src/main.ts"],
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
];
