//! Links the libraries that `scripts/inaugurate.sh` builds from `inaug/` when
//! they exist for the machine that builds and are each newer than their source.
//!
//! A file `inaug/<name>.in` gives the library `inuit-<name>` and the
//! configuration `inauguration_<name>`, where `_` takes the place of every `-`.
//! The binding of a library is `src/<name>.rs`, with the same rule for its
//! name. This script writes the list of the bindings into the folder of the
//! build, and each entry names its file, so a new binding needs no change to
//! any other file.
//!
//! A file may import another with `import "./name.in";`. The compiler then puts
//! the functions of both into the library of the first, and the library is
//! linked only when it is newer than every file it holds. A file that another
//! file imports is not linked on its own, because the tests link the libraries
//! into one program and the functions of all of them need different names. Its
//! configuration is set when a library that holds it is linked.
//!
//! The configuration `inauguration_bytes` is set when a linked library calls
//! `load8` or `store8`, which the binding then lends it.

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

    let sources = names(&root.join("inaug"), "in", None);
    let imported: Vec<String> = sources
        .iter()
        .flat_map(|source| imports(&text_of(&root, source)))
        .collect();
    println!("cargo::rustc-check-cfg=cfg(inauguration_bytes)");
    let mut bytes = false;
    let mut searched = false;
    for source in &sources {
        let name = source.replace('-', "_");
        println!("cargo::rustc-check-cfg=cfg(inauguration_{name})");
        if imported.contains(source) {
            continue;
        }
        let files = held_by(&root, source);
        let library = dir.join(format!("libinuit-{source}.a"));
        if files.iter().all(|file| !changed_after(&library, &root.join(format!("inaug/{file}.in")))) {
            continue;
        }
        if !searched {
            println!("cargo::rustc-link-search=native={}", dir.display());
            searched = true;
        }
        println!("cargo::rustc-link-lib=static=inuit-{source}");
        for file in &files {
            println!("cargo::rustc-cfg=inauguration_{}", file.replace('-', "_"));
            bytes |= calls_bytes(&text_of(&root, file));
        }
    }
    if bytes {
        println!("cargo::rustc-cfg=inauguration_bytes");
    }
}

/// The text of a file of `inaug/`, or nothing when it cannot be read.
fn text_of(root: &Path, name: &str) -> String {
    std::fs::read_to_string(root.join(format!("inaug/{name}.in"))).unwrap_or_default()
}

/// The names of the files that a file of Inauguration imports, as in
/// `import "./name.in";`.
fn imports(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.trim().strip_prefix("import \"./")?.strip_suffix(".in\";"))
        .map(str::to_owned)
        .collect()
}

/// The files whose functions the library of a file of `inaug/` holds: the
/// file itself and every file it imports, directly or through another, each
/// once.
fn held_by(root: &Path, source: &str) -> Vec<String> {
    let mut files = vec![source.to_owned()];
    let mut at = 0;
    while at < files.len() {
        for imported in imports(&text_of(root, &files[at])) {
            if !files.contains(&imported) {
                files.push(imported);
            }
        }
        at += 1;
    }
    files
}

/// True when the code of a file of Inauguration calls `load8` or `store8`.
/// What follows `//` on a line is a comment and is not code.
fn calls_bytes(text: &str) -> bool {
    text.lines().any(|line| {
        let code = line.split("//").next().unwrap_or_default();
        code.contains("load8(") || code.contains("store8(")
    })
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
