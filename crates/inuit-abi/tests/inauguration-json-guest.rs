//! Compare the freestanding x86_64 object of `inaug/json.in` with the Rust
//! over the cases that the Mac test reads too.
//!
//! `inaug/json.in` imports `inaug/scratch.in`, so the compiler writes the
//! functions of both files into one library. The harness sets up an arena with
//! `inuit-scratch-start` and `inuit-scratch-alloc`, takes in it the blocks the
//! Rust took before the string, and calls `inuit-json-string` with the same
//! document, at the same byte and over the same bytes of arena. What it
//! returns, where the string lies, the byte the result names, the bytes the
//! arena handed out and every byte of the arena afterwards must be what the
//! Rust gave. The harness loads the object whole, so its fixed-distance calls
//! stay intact.
//!
//! The cases are those of `inauguration-json.rs` in `inuit-core`, which calls
//! the library on this Mac. One case in sixteen is written to the file the
//! harness reads, which keeps the file small. Without the compiler `in`,
//! without `clang` or without an x86_64 runtime the test prints one line and
//! passes.

/// The cases of the Mac test `inauguration-json.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/json_string.rs"]
mod json_string;

use json_string::Place;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

/// The cases of kind 7 for the harness: one in sixteen of those the Mac test
/// reads, each with what the Rust gave for it.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(7u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut written = 0u32;
    let mut seen = 0usize;
    json_string::for_each(|case| {
        let number = seen;
        seen += 1;
        if number % 16 != 0 {
            return;
        }
        assert_eq!(case.arena.len(), case.room, "{}", case.describe());
        let (base, offset, length): (u64, u64, u64) = match case.kind {
            // A string lies in the document or in the arena.
            0 => {
                let (base, offset) = match case.place {
                    Some(Place::Source(offset)) => (1, offset),
                    Some(Place::Arena(offset)) => (2, offset),
                    None => unreachable!("a string lies somewhere: {}", case.describe()),
                };
                (base, offset as u64, case.text.len() as u64)
            }
            // A malformed document or string writes nothing into the output.
            1 | 2 => (3, 0, u64::MAX),
            // A full arena gives the size it needed.
            3 => (0, 0, case.needed as u64),
            kind => unreachable!("the Rust gave {kind}: {}", case.describe()),
        };
        let header = [
            case.at,
            case.source.len(),
            case.room,
            case.before.count,
            case.before.len,
            case.before.align,
            0, // reserved
            0, // reserved
        ];
        for n in header {
            bytes.extend((n as u32).to_le_bytes());
        }
        bytes.extend_from_slice(case.source);
        bytes.resize(bytes.len() + case.room, json_string::FILL);
        bytes.extend((case.kind as i64).to_le_bytes());
        for n in [base, offset, length, case.after as u64, case.used as u64] {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend_from_slice(case.arena);
        written += 1;
    });
    bytes[12..16].copy_from_slice(&written.to_le_bytes());
    bytes
}

struct Temporary(PathBuf);

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn guest_json_strings_match_rust() {
    let path = env::var_os("PATH").unwrap_or_default();
    let home = env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo/bin"));
    let Some(compiler) = env::split_paths(&path)
        .chain(home)
        .map(|dir| dir.join("in"))
        .find(|file| file.is_file())
    else {
        println!("inauguration-json-guest: skipped: in not found on PATH or in ~/.cargo/bin");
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
            println!("inauguration-json-guest: skipped: xcrun not found");
            return;
        }
        Err(e) => panic!("cannot run xcrun: {e}"),
        Ok(output) if !output.status.success() => {
            println!("inauguration-json-guest: skipped: xcrun could not find clang");
            return;
        }
        Ok(_) => {}
    }
    if !Command::new("/usr/bin/arch")
        .args(["-x86_64", "/usr/bin/true"])
        .output()
        .is_ok_and(|output| output.status.success())
    {
        println!("inauguration-json-guest: skipped: no x86_64 runtime");
        return;
    }

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let name = format!("inuit-json-{}-{}", std::process::id(), stamp.as_nanos());
    let dir = env::temp_dir().join(name);
    fs::create_dir(&dir).unwrap();
    let temp = Temporary(dir);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let object = temp.0.join("libjson.a");
    // The compiler writes a cache beside its source, so compile copies of it
    // and of the file it imports.
    let source = temp.0.join("json.in");
    let scratch = temp.0.join("scratch.in");
    fs::copy(manifest.join("../../inaug/json.in"), &source).unwrap();
    fs::copy(manifest.join("../../inaug/scratch.in"), &scratch).unwrap();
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

    let file = temp.0.join("json.cases");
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
