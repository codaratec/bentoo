// SPDX-License-Identifier: MIT
mod recipe_hash;
fn main() {
    let root = std::path::PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    for path in [
        "src",
        "Cargo.toml",
        "Cargo.lock",
        "native-tools.lock.json",
        "worker-tools.lock.json",
        "browser-assets.d.ts",
        "build.rs",
        "recipe_hash.rs",
    ] {
        println!("cargo:rerun-if-changed={path}");
    }
    let hash = recipe_hash::fingerprint(&root).expect("native builder recipe fingerprint");
    println!("cargo:rustc-env=BENTOO_COMPILED_RECIPE={hash}");
}
