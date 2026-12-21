//! Compare the freestanding x86_64 object of `inaug/binding.in` with the Rust
//! over the cases that the Mac test reads too.
//!
//! The harness lends two words that hold the largest word and calls
//! `inuit-binding-parse-step` with the text, then `inuit-binding-is-path` with
//! the same text. The kind of the step, the length of its name, its position
//! and whether the text is a plain path must be what the Rust gave, and a word
//! that the Rust leaves without a value must still hold what it held. The
//! harness loads the object whole, so its fixed-distance calls stay intact.
//!
//! The cases are those of `inauguration-binding.rs` in `inuit-core`, which
//! calls the library on this Mac: every text of up to five pieces from ten and
//! of up to four pieces from eighteen, every character of ASCII in the places
//! that matter, every character of whitespace, every position around the
//! largest word, long names and paths, and 150,000 texts from a fixed seed.
//! Every case is written to the file the harness reads. Without the compiler
//! `in`, without `clang` or without an x86_64 runtime the test prints one
//! line and passes.

/// The cases of the Mac test `inauguration-binding.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/binding_steps.rs"]
mod binding_steps;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

/// The cases of kind 9 for the harness: every text, with the kind of its step,
/// the length of its name, its position and whether it is a plain path.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(9u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let count = binding_steps::for_each(|case| {
        // The record holds the length of the text in a `u32`.
        let Ok(len) = u32::try_from(case.text.len()) else {
            panic!("the text is too long for the record: {}", case.describe());
        };
        for n in [len, 0, 0, 0] {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend_from_slice(case.text.as_bytes());
        bytes.extend((case.kind as i64).to_le_bytes());
        for n in [case.name, case.position, case.path] {
            bytes.extend(n.to_le_bytes());
        }
    });
    bytes[12..16].copy_from_slice(&(count as u32).to_le_bytes());
    bytes
}

struct Temporary(PathBuf);

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn guest_binding_steps_match_rust() {
    let path = env::var_os("PATH").unwrap_or_default();
    let home = env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo/bin"));
    let Some(compiler) = env::split_paths(&path)
        .chain(home)
        .map(|dir| dir.join("in"))
        .find(|file| file.is_file())
    else {
        println!("inauguration-binding-guest: skipped: in not found on PATH or in ~/.cargo/bin");
        return;
    };
    let developer = env::var_os("DEVELOPER_DIR")
        .unwrap_or_else(|| "/Applications/Xcode.app/Contents/Developer".into());
    let xcrun = || {
        let mut command = Command::new("xcrun");
        command.env("DEVELOPER_DIR", &developer);
        command
    };
    match xcrun().args(["--find", "clang"]).output() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            println!("inauguration-binding-guest: skipped: xcrun not found");
            return;
        }
        Err(e) => panic!("cannot run xcrun: {e}"),
        Ok(output) if !output.status.success() => {
            println!("inauguration-binding-guest: skipped: xcrun could not find clang");
            return;
        }
        Ok(_) => {}
    }
    if !Command::new("/usr/bin/arch")
        .args(["-x86_64", "/usr/bin/true"])
        .output()
        .is_ok_and(|output| output.status.success())
    {
        println!("inauguration-binding-guest: skipped: no x86_64 runtime");
        return;
    }

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let name = format!("inuit-binding-{}-{}", std::process::id(), stamp.as_nanos());
    let dir = env::temp_dir().join(name);
    fs::create_dir(&dir).unwrap();
    let temp = Temporary(dir);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let object = temp.0.join("libbinding.a");
    // The compiler writes a cache beside its source, so compile a copy of it.
    let source = temp.0.join("binding.in");
    fs::copy(manifest.join("../../inaug/binding.in"), &source).unwrap();
    let status = Command::new(compiler.canonicalize().unwrap())
        .current_dir(&temp.0)
        .args(["compile", "--path"])
        .arg(&source)
        .args(["--target", "native"])
        .args(["--target-triple", "x86_64-unknown-none"])
        .args(["--linkage", "static-lib", "--profile", "lean", "--out"])
        .arg(&object)
        .status()
        .unwrap();
    assert!(status.success(), "in compile failed: {status}");

    let harness = temp.0.join("harness");
    let status = xcrun()
        .args(["clang", "-arch", "x86_64", "-O1"])
        .arg(manifest.join("tests/guest/harness.c"))
        .arg("-o")
        .arg(&harness)
        .status()
        .unwrap();
    assert!(status.success(), "building the harness failed: {status}");

    let file = temp.0.join("binding.cases");
    fs::write(&file, cases()).unwrap();
    let ran = Command::new("/usr/bin/arch")
        .arg("-x86_64")
        .arg(&harness)
        .arg(&object)
        .arg(file)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&ran.stdout);
    let wrong = String::from_utf8_lossy(&ran.stderr);
    assert!(ran.status.success(), "{said}{wrong}");
    print!("{said}");
}
