//! Links the libraries that `scripts/inaugurate.sh` builds from `inaug/` when
//! they exist for the machine that builds and are each newer than their source.
//!
//! A file `inaug/<name>.in` gives the library `inuit-<name>` and the
//! configuration `inauguration_<name>`, where `_` takes the place of every `-`.
//! The binding of a library is `src/<name>.rs`, with the same rule for its
//! name. This script writes the list of the bindings into the folder of the
//! build, and each entry names its file, so a new binding needs no change to
//! any other file.

use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

fn main() {
    let crate_dir = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let root = crate_dir.join("../..");
    let dir = root.join("target/inaug").join(std::env::var("HOST").unwrap());
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=HOST");
    for watched in [root.join("inaug"), crate_dir.join("src")] {
        println!("cargo::rerun-if-changed={}", watched.display());
    }
    println!("cargo::rerun-if-changed={}", dir.display());

    let mut list = String::new();
    for binding in names(&crate_dir.join("src"), "rs", Some("lib")) {
        let module = binding.replace('-', "_");
        // The list is included from another folder, so each module names its file.
        let file = crate_dir.join(format!("src/{binding}.rs")).display().to_string().replace('\\', "\\\\");
        writeln!(list, "#[path = \"{file}\"] mod {module};").unwrap();
        writeln!(list, "pub use {module}::*;").unwrap();
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("bindings.rs"), list).unwrap();

    let mut searched = false;
    for source in names(&root.join("inaug"), "in", None) {
        let name = source.replace('-', "_");
        println!("cargo::rustc-check-cfg=cfg(inauguration_{name})");
        let library = dir.join(format!("libinuit-{source}.a"));
        if !changed_after(&library, &root.join(format!("inaug/{source}.in"))) {
            continue;
        }
        if !searched {
            println!("cargo::rustc-link-search=native={}", dir.display());
            searched = true;
        }
        println!("cargo::rustc-link-lib=static=inuit-{source}");
        println!("cargo::rustc-cfg=inauguration_{name}");
    }
}

/// The names of the files of a folder that end in `extension`, without it,
/// in order, leaving out the one named in `skip`.
fn names(folder: &Path, extension: &str, skip: Option<&str>) -> Vec<String> {
    // The first `flatten` opens the result around the listing and the second the
    // result around each entry.
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != extension) {
                return None;
            }
            Some(path.file_stem()?.to_string_lossy().into_owned())
        })
        .filter(|name| Some(name.as_str()) != skip)
        .collect();
    names.sort();
    names
}

/// True when `later` was changed after `earlier` was.
fn changed_after(later: &Path, earlier: &Path) -> bool {
    let changed = |path: &Path| std::fs::metadata(path).and_then(|data| data.modified()).ok();
    match (changed(later), changed(earlier)) {
        (Some(later), Some(earlier)) => later > earlier,
        _ => false,
    }
}
