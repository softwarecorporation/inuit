//! Compare the freestanding x86_64 object of `inaug/float.in` with the
//! arithmetic of the Rust over the cases that the Mac test reads too.
//!
//! `inaug/float.in` needs no memory, no data and nothing lent: each of its four
//! functions takes the bits of a number of 64 bits and returns the bits of its
//! result, made with whole numbers only. The harness calls `inuit-float-from-word`,
//! `inuit-float-times-ten`, `inuit-float-over-ten` or `inuit-float-lives` with the
//! same bits as the Rust and demands that every bit of the result is the same
//! as the Rust's own arithmetic gives. The harness loads the object whole, so
//! its fixed-distance calls stay intact.
//!
//! The cases are those of `inauguration-float.rs` in `inuit-core`, which calls
//! the library on this Mac: every exponent with significands at their edges,
//! the neighbours of every power of ten, every whole number up to 65,536 and
//! the values halfway between two floats, chains of four hundred steps, and
//! millions of patterns of bits from a fixed seed. One case in thirty of the
//! groups from the seed is written, and every structured case. Without the
//! compiler `in`, without `clang` or without an x86_64 runtime the test prints
//! one line and passes.

/// The cases of the Mac test `inauguration-float.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/floats.rs"]
mod floats;

use floats::Ask;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

/// How many cases of the groups from the seed are written: one in thirty.
const EVERY: usize = 30;

/// The cases of kind 13 for the harness: every call, with the bits the Rust
/// gives for it.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(13u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let count = floats::for_each(EVERY, |case| {
        let (ask, input) = match case.ask {
            Ask::FromWord(word) => (0, word),
            Ask::TimesTen(bits) => (1, bits),
            Ask::OverTen(bits) => (2, bits),
            Ask::Lives(bits) => (3, bits),
        };
        bytes.push(ask);
        bytes.extend([0; 7]);
        bytes.extend(input.to_le_bytes());
        bytes.extend(case.expected.to_le_bytes());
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
fn guest_floats_match_rust() {
    let path = env::var_os("PATH").unwrap_or_default();
    let home = env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo/bin"));
    let Some(compiler) = env::split_paths(&path)
        .chain(home)
        .map(|dir| dir.join("in"))
        .find(|file| file.is_file())
    else {
        println!("inauguration-float-guest: skipped: in not found on PATH or in ~/.cargo/bin");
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
            println!("inauguration-float-guest: skipped: xcrun not found");
            return;
        }
        Err(e) => panic!("cannot run xcrun: {e}"),
        Ok(output) if !output.status.success() => {
            println!("inauguration-float-guest: skipped: xcrun could not find clang");
            return;
        }
        Ok(_) => {}
    }
    if !Command::new("/usr/bin/arch")
        .args(["-x86_64", "/usr/bin/true"])
        .output()
        .is_ok_and(|output| output.status.success())
    {
        println!("inauguration-float-guest: skipped: no x86_64 runtime");
        return;
    }

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let name = format!("inuit-float-{}-{}", std::process::id(), stamp.as_nanos());
    let dir = env::temp_dir().join(name);
    fs::create_dir(&dir).unwrap();
    let temp = Temporary(dir);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let object = temp.0.join("libfloat.a");
    // The compiler writes a cache beside its source, so compile a copy of it.
    let source = temp.0.join("float.in");
    fs::copy(manifest.join("../../inaug/float.in"), &source).unwrap();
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

    let file = temp.0.join("float.cases");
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
