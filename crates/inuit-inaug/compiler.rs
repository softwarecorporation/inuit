//! Compiler discovery and Cargo invalidation shared by the native builds.
use std::{env, ffi::OsStr, path::{Path, PathBuf}};

pub fn discover(supported: bool) -> (String, Option<PathBuf>) {
    for name in ["INUIT_INAUGURATION", "PATH", "HOME", "USERPROFILE"] {
        println!("cargo::rerun-if-env-changed={name}");
    }
    let mode = env::var("INUIT_INAUGURATION").unwrap_or_default();
    if !supported || mode == "off" {
        return (mode, None);
    }
    let home = env::var_os("HOME").or_else(|| env::var_os("USERPROFILE"));
    let candidates = candidates_of(env::var_os("PATH").as_deref(), home.as_deref());
    let compiler = candidates.iter().find(|file| file.is_file());
    for path in watched(compiler.map(PathBuf::as_path), &candidates) {
        println!("cargo::rerun-if-changed={}", path.display());
    }
    // The compiler runs in a private output directory, even for a relative PATH.
    (mode, compiler.map(|file| env::current_dir().unwrap().join(file)))
}

pub(super) fn candidates_of(path: Option<&OsStr>, home: Option<&OsStr>) -> Vec<PathBuf> {
    let name = format!("in{}", env::consts::EXE_SUFFIX);
    let on_path = path.into_iter().flat_map(|path| env::split_paths(path)).map(|folder| folder.join(&name));
    let cargo_bin = home.map(|home| PathBuf::from(home).join(".cargo/bin").join(&name));
    on_path.chain(cargo_bin).collect()
}

// Cargo follows symlinks, so a replacement can have an older timestamp.
// Watch directory entries up to the first hit as well as the binary itself.
pub(super) fn watched(chosen: Option<&Path>, candidates: &[PathBuf]) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for candidate in candidates {
        if let Some(folder) = candidate.parent().filter(|folder| folder.is_dir()) {
            if !paths.iter().any(|kept: &PathBuf| kept == folder) {
                paths.push(folder.to_path_buf());
            }
        }
        if Some(candidate.as_path()) == chosen {
            paths.push(candidate.clone());
            break;
        }
    }
    paths
}
