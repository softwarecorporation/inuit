//! Compare the freestanding x86_64 object of `inaug/hidden.in` with the
//! removal of the draws that a later solid rectangle hides in the Rust.
//!
//! `inaug/hidden.in` takes a list of records and the starts of its runs, both
//! lent by the caller, and gives how many records are left. The harness lends
//! it a copy of the records and of the starts of each case, calls it on the
//! same words as the Rust and demands that the count it gives, every word of
//! every record and every start after the call are the same. The records that
//! are left are the first ones, and those beyond them keep the mark of a
//! hidden draw, so every record is compared.
//!
//! The cases are those of `inauguration-hidden.rs` in `inuit-scene`, which
//! calls the library on this Mac: lists shaped like a screen, where a later
//! record often hides an earlier one, and lists with numbers from anywhere.
//! One case in four of those drawn from the seed is read. Without the compiler
//! `in`, without `clang` or without an x86_64 runtime the test prints one line
//! and passes.
//!
//! The file needs a compiler that has the type `f32`, which the one installed on
//! most machines has not. When the compiler the test finds cannot read a number
//! of that type, the test prints one line and passes. Any other failure of the
//! compile fails the test.
//!
//! The object uses the vector registers, which Space's guest has none of. So
//! this shows what the compiler writes, and not something a guest can run today.

/// The cases of the Mac test `inauguration-hidden.rs` in `inuit-scene`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-scene/tests/common/hidden.rs"]
mod hidden;

use inuit_scene::DrawRecord;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

/// How many cases drawn from the seed are written: one in four.
const EVERY: usize = 4;

/// The sixteen words of 32 bits of a record.
fn words(record: &DrawRecord) -> [u32; 16] {
    // SAFETY: every field of a record is a number of 32 bits and nothing else.
    unsafe { *(record as *const DrawRecord).cast::<[u32; 16]>() }
}

/// Writes the sixteen words of each record.
fn put_records(bytes: &mut Vec<u8>, records: &[DrawRecord]) {
    for record in records {
        for word in words(record) {
            bytes.extend(word.to_le_bytes());
        }
    }
}

/// The cases of kind 15 for the harness, with what the Rust gives for each.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(15u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let count = hidden::for_each(EVERY, |case| {
        let expected = hidden::answer(case);
        bytes.extend((case.records.len() as u64).to_le_bytes());
        bytes.extend((case.starts.len() as u64).to_le_bytes());
        put_records(&mut bytes, &case.records);
        for start in &case.starts {
            bytes.extend((*start as u64).to_le_bytes());
        }
        bytes.extend((expected.count as u64).to_le_bytes());
        put_records(&mut bytes, &expected.records);
        for start in &expected.starts {
            bytes.extend((*start as u64).to_le_bytes());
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
fn guest_hidden_draws_match_rust() {
    let path = env::var_os("PATH").unwrap_or_default();
    let home = env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo/bin"));
    let Some(compiler) = env::split_paths(&path)
        .chain(home)
        .map(|dir| dir.join("in"))
        .find(|file| file.is_file())
    else {
        println!("inauguration-hidden-guest: skipped: in not found on PATH or in ~/.cargo/bin");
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
            println!("inauguration-hidden-guest: skipped: xcrun not found");
            return;
        }
        Err(e) => panic!("cannot run xcrun: {e}"),
        Ok(output) if !output.status.success() => {
            println!("inauguration-hidden-guest: skipped: xcrun could not find clang");
            return;
        }
        Ok(_) => {}
    }
    if !Command::new("/usr/bin/arch")
        .args(["-x86_64", "/usr/bin/true"])
        .output()
        .is_ok_and(|output| output.status.success())
    {
        println!("inauguration-hidden-guest: skipped: no x86_64 runtime");
        return;
    }

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let name = format!("inuit-hidden-{}-{}", std::process::id(), stamp.as_nanos());
    let dir = env::temp_dir().join(name);
    fs::create_dir(&dir).unwrap();
    let temp = Temporary(dir);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let compiler = compiler.canonicalize().unwrap();
    // A file that needs the type `f32`, to learn whether the compiler can read
    // one before the piece itself is compiled. The compiler writes a cache
    // beside its source, so every file is compiled from a copy.
    let compile = |source: &Path, out: &Path| {
        Command::new(&compiler)
            .current_dir(&temp.0)
            .args(["compile", "--path"])
            .arg(source)
            .args(["--target", "native"])
            .args(["--target-triple", "x86_64-unknown-none"])
            .args(["--linkage", "static-lib", "--profile", "lean", "--out"])
            .arg(out)
            .output()
            .unwrap()
    };
    let probe = temp.0.join("probe.in");
    fs::write(
        &probe,
        "fn probe(value: f32) -> f32 {\n  return value;\n}\n",
    )
    .unwrap();
    let tried = compile(&probe, &temp.0.join("libprobe.a"));
    if !tried.status.success() {
        println!("inauguration-hidden-guest: skipped: the compiler has no type f32");
        return;
    }
    let object = temp.0.join("libhidden.a");
    let source = temp.0.join("hidden.in");
    fs::copy(manifest.join("../../inaug/hidden.in"), &source).unwrap();
    let compiled = compile(&source, &object);
    assert!(
        compiled.status.success(),
        "in compile failed: {}\\n{}\\n{}",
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

    let file = temp.0.join("hidden.cases");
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
