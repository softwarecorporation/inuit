//! Compare the freestanding x86_64 object of `inaug/soft.in` with the
//! arithmetic of numbers of 32 bits in the Rust.
//!
//! `inaug/soft.in` gives the sum, the difference, the product, the larger and
//! the smaller of two numbers from their bits, with whole numbers alone. The
//! harness calls each function on the same pairs as the Rust operators, over the
//! cases of `inauguration-soft.rs` in `inuit-core`, which calls the library on
//! this Mac. Every bit of every result must be the same. The Rust and the code
//! of the guest run here on two kinds of machine, which give different bits to a
//! NaN that an operation makes or carries, so those results are left out, as
//! are the larger and the smaller of two zeros of different signs. One pair in
//! fifty of those drawn from the seed is read. Without the compiler `in`,
//! without `clang` or without an x86_64 runtime the test prints one line and
//! passes.

/// The cases of the Mac test `inauguration-soft.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/soft32.rs"]
mod soft32;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

/// How many pairs drawn from the seed are written: one in fifty.
const EVERY: usize = 50;

/// The cases of kind 18 for the harness, with what the Rust gives for each.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(18u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    soft32::for_each(EVERY, |pair| {
        for (operation, expected) in soft32::answers(pair, false).into_iter().enumerate() {
            let Some(expected) = expected else { continue };
            bytes.extend((operation as u64).to_le_bytes());
            bytes.extend(u64::from(pair.left).to_le_bytes());
            bytes.extend(u64::from(pair.right).to_le_bytes());
            bytes.extend(u64::from(expected).to_le_bytes());
            count += 1;
        }
    });
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}

struct Temporary(PathBuf);

impl Drop for Temporary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn guest_software_arithmetic_matches_rust() {
    let path = env::var_os("PATH").unwrap_or_default();
    let home = env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo/bin"));
    let Some(compiler) = env::split_paths(&path)
        .chain(home)
        .map(|dir| dir.join("in"))
        .find(|file| file.is_file())
    else {
        println!("inauguration-soft-guest: skipped: in not found on PATH or in ~/.cargo/bin");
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
            println!("inauguration-soft-guest: skipped: xcrun not found");
            return;
        }
        Err(e) => panic!("cannot run xcrun: {e}"),
        Ok(output) if !output.status.success() => {
            println!("inauguration-soft-guest: skipped: xcrun could not find clang");
            return;
        }
        Ok(_) => {}
    }
    if !Command::new("/usr/bin/arch")
        .args(["-x86_64", "/usr/bin/true"])
        .output()
        .is_ok_and(|output| output.status.success())
    {
        println!("inauguration-soft-guest: skipped: no x86_64 runtime");
        return;
    }

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let name = format!("inuit-soft-{}-{}", std::process::id(), stamp.as_nanos());
    let dir = env::temp_dir().join(name);
    fs::create_dir(&dir).unwrap();
    let temp = Temporary(dir);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let compiler = compiler.canonicalize().unwrap();
    let object = temp.0.join("libsoft.a");
    let source = temp.0.join("soft.in");
    // The compiler writes a cache beside its source, so the file is compiled
    // from a copy.
    fs::copy(manifest.join("../../inaug/soft.in"), &source).unwrap();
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

    let file = temp.0.join("soft.cases");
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
