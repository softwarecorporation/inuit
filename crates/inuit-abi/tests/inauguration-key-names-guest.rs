//! Compare the freestanding x86_64 object of `inaug/keys.in` with the Rust
//! over the cases that the Mac test reads too.
//!
//! The harness lends 24 bytes filled with 0xa5 and calls `inuit-key-place` or
//! `inuit-key-modifier` with the code and the room the Rust had. The length it
//! returns and every one of the 24 bytes afterwards must be what the Rust gave:
//! the name when the room holds it, and the fill byte everywhere else. The
//! harness loads the object whole, so its fixed-distance calls stay intact.
//!
//! The cases are those of `inauguration-key-names.rs` in this crate, which
//! calls the library on this Mac: every code of two bytes, every room from
//! none to more than the longest name, codes around powers of two and 50,000
//! from a fixed seed. Every case is written to the file the harness reads.
//! Without the compiler `in`, without `clang` or without an x86_64 runtime the
//! test prints one line and passes.

/// The cases of the Mac test `inauguration-key-names.rs` in this crate. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "common/key_names.rs"]
mod key_names;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

/// The cases of kind 8 for the harness: every case, with the length the Rust
/// returned and what the caller lent must hold afterwards.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(8u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let count = key_names::for_each(|case| {
        let header = [u32::from(case.modifier), case.code, case.room as u32, 0];
        for n in header {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend((case.len() as i64).to_le_bytes());
        bytes.extend_from_slice(&case.written());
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
fn guest_key_names_match_rust() {
    let path = env::var_os("PATH").unwrap_or_default();
    let home = env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo/bin"));
    let Some(compiler) = env::split_paths(&path)
        .chain(home)
        .map(|dir| dir.join("in"))
        .find(|file| file.is_file())
    else {
        println!("inauguration-key-names-guest: skipped: in not found on PATH or in ~/.cargo/bin");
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
            println!("inauguration-key-names-guest: skipped: xcrun not found");
            return;
        }
        Err(e) => panic!("cannot run xcrun: {e}"),
        Ok(output) if !output.status.success() => {
            println!("inauguration-key-names-guest: skipped: xcrun could not find clang");
            return;
        }
        Ok(_) => {}
    }
    if !Command::new("/usr/bin/arch")
        .args(["-x86_64", "/usr/bin/true"])
        .output()
        .is_ok_and(|output| output.status.success())
    {
        println!("inauguration-key-names-guest: skipped: no x86_64 runtime");
        return;
    }

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let name = format!("inuit-keys-{}-{}", std::process::id(), stamp.as_nanos());
    let dir = env::temp_dir().join(name);
    fs::create_dir(&dir).unwrap();
    let temp = Temporary(dir);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let object = temp.0.join("libkeys.a");
    // The compiler writes a cache beside its source, so compile a copy of it.
    let source = temp.0.join("keys.in");
    fs::copy(manifest.join("../../inaug/keys.in"), &source).unwrap();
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

    let file = temp.0.join("keys.cases");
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
