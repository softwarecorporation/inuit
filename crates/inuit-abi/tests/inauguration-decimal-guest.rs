//! Compare the freestanding x86_64 object of `inaug/decimal.in` with the
//! reader of a decimal in the Rust.
//!
//! `inaug/decimal.in` reads a decimal and gives the 32 bits of the nearest
//! number of 32 bits, or -1 when the Rust refuses the text. The harness lends
//! it the text and 40 words of work and calls it on the same text as
//! `parse::<f32>()`, over the cases of `inauguration-decimal.rs` in
//! `inuit-core`, which calls the library on this Mac. Every word of work beyond
//! the 40 lent must stay as it was. One case in ten is read. Without the
//! compiler `in`, without `clang` or without an x86_64 runtime the test prints
//! one line and passes.

/// The cases of the Mac test `inauguration-decimal.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/decimals.rs"]
mod decimals;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

/// How many cases are written: one in ten.
const EVERY: usize = 10;

/// The cases of kind 16 for the harness, with what the Rust gives for each.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let count = decimals::for_each(EVERY, |text| {
        let expected = match text.parse::<f32>() {
            Ok(value) => value.to_bits() as i64,
            Err(_) => -1,
        };
        bytes.extend((text.len() as u64).to_le_bytes());
        // The text in a block whose size is a multiple of eight bytes.
        bytes.extend(text.as_bytes());
        let padding = (8 - text.len() % 8) % 8;
        bytes.resize(bytes.len() + padding, 0);
        bytes.extend(expected.to_le_bytes());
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
fn guest_decimals_match_rust() {
    let path = env::var_os("PATH").unwrap_or_default();
    let home = env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo/bin"));
    let Some(compiler) = env::split_paths(&path)
        .chain(home)
        .map(|dir| dir.join("in"))
        .find(|file| file.is_file())
    else {
        println!("inauguration-decimal-guest: skipped: in not found on PATH or in ~/.cargo/bin");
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
            println!("inauguration-decimal-guest: skipped: xcrun not found");
            return;
        }
        Err(e) => panic!("cannot run xcrun: {e}"),
        Ok(output) if !output.status.success() => {
            println!("inauguration-decimal-guest: skipped: xcrun could not find clang");
            return;
        }
        Ok(_) => {}
    }
    if !Command::new("/usr/bin/arch")
        .args(["-x86_64", "/usr/bin/true"])
        .output()
        .is_ok_and(|output| output.status.success())
    {
        println!("inauguration-decimal-guest: skipped: no x86_64 runtime");
        return;
    }

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let name = format!("inuit-decimal-{}-{}", std::process::id(), stamp.as_nanos());
    let dir = env::temp_dir().join(name);
    fs::create_dir(&dir).unwrap();
    let temp = Temporary(dir);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let compiler = compiler.canonicalize().unwrap();
    let object = temp.0.join("libdecimal.a");
    let source = temp.0.join("decimal.in");
    // The compiler writes a cache beside its source, so the file is compiled
    // from a copy.
    fs::copy(manifest.join("../../inaug/decimal.in"), &source).unwrap();
    let compiled = Command::new(&compiler)
        .current_dir(&temp.0)
        .args(["compile", "--path"])
        .arg(&source)
        .args(["--target", "native"])
        .args(["--target-triple", "x86_64-unknown-none"])
        .args(["--linkage", "static-lib", "--profile", "lean", "--out"])
        .arg(&object)
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "in compile failed: {}\n{}\n{}",
        compiled.status,
        String::from_utf8_lossy(&compiled.stdout),
        String::from_utf8_lossy(&compiled.stderr)
    );

    let harness = temp.0.join("harness");
    let status = xcrun()
        .args(["clang", "-arch", "x86_64", "-O1"])
        .arg(manifest.join("tests/guest/harness.c"))
        .arg("-o")
        .arg(&harness)
        .status()
        .unwrap();
    assert!(status.success(), "building the harness failed: {status}");

    let file = temp.0.join("decimal.cases");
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
