// SPDX-License-Identifier: MIT
use super::*;

#[test]
fn archive_key_admission_never_turns_unknown_keys_into_empty_success() {
    for key in [
        "epoch-1.bento.html",
        "archives/../owner",
        "archives/a/b",
        "archives/a%2fb",
        "archives/a?x",
        "archives/a#x",
        "archives/a\\b",
        "archives/CON.txt",
        "archives/a.",
        "archives/.hidden",
        "archives/中文.bento.html",
    ] {
        assert!(store::local_name(key).is_err(), "accepted {key}");
    }
    assert_eq!(
        store::local_name("archives/epoch-8-2026-07-22-19-15.bento.html").unwrap(),
        "epoch-8-2026-07-22-19-15.bento.html"
    );
    assert_eq!(
        store::local_name("archives/notes.bin").unwrap(),
        "notes.bin"
    );
}
#[test]
fn archive_authorities_are_fixed_complete_originals() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let authorities = source::Authorities::capture(&root).unwrap();
    assert_eq!(authorities.receipts().len(), 2);
    authorities.verify().unwrap();
}
