//! Links the library that `scripts/inaugurate.sh` builds from `inaug/edit.in`
//! when it exists for the machine that builds and is newer than its source.
//!
//! The crate then gets the cfg `inauguration`. Without such a library nothing is
//! linked and the cfg is not set, so every machine can build and run the tests.

use std::{path::Path, path::PathBuf};

fn main() {
    println!("cargo::rustc-check-cfg=cfg(inauguration)");
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=HOST");
    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let source = root.join("inaug/edit.in");
    let dir = root.join("target/inaug").join(std::env::var("HOST").unwrap());
    let library = dir.join("libinuit-edit.a");
    println!("cargo::rerun-if-changed={}", dir.display());
    println!("cargo::rerun-if-changed={}", source.display());
    if !changed_after(&library, &source) {
        return;
    }
    println!("cargo::rustc-link-search=native={}", dir.display());
    println!("cargo::rustc-link-lib=static=inuit-edit");
    println!("cargo::rustc-cfg=inauguration");
}

/// True when `later` was changed after `earlier` was.
fn changed_after(later: &Path, earlier: &Path) -> bool {
    let changed = |path: &Path| std::fs::metadata(path).and_then(|data| data.modified()).ok();
    match (changed(later), changed(earlier)) {
        (Some(later), Some(earlier)) => later > earlier,
        _ => false,
    }
}
