//! Compare the freestanding x86_64 object of `inaug/math.in` with the
//! arithmetic of the Rust over the cases that the Mac test reads too.
//!
//! `inaug/math.in` needs no memory, no data and nothing lent, except four words
//! where two of its functions write a rectangle. Each of its eleven functions
//! takes the 32 bits of its numbers as integers and gives the 32 bits of its
//! results as integers. The harness calls them on the same bits as the Rust
//! and demands that every bit of every result, and of every word written, is
//! the same, and that nothing is written when two rectangles do not meet. The
//! harness loads the object whole, so its fixed-distance calls stay intact.
//!
//! The cases are those of `inauguration-math.rs` in `inuit-core`, which calls
//! the library on this Mac: the numbers at their edges two and three at a time,
//! and millions of patterns of bits from a fixed seed. One case in a hundred of
//! those drawn from the seed is written, and every other case. Without the
//! compiler `in`, without `clang` or without an x86_64 runtime the test prints
//! one line and passes.
//!
//! The file needs a compiler that has the type `f32`, which the one installed on
//! most machines has not. When the compiler the test finds cannot read a number
//! of that type, the test prints one line and passes. Any other failure of the
//! compile fails the test.

/// The cases of the Mac test `inauguration-math.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/rects.rs"]
mod rects;

use rects::Ask;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

/// How many cases drawn from the seed are written: one in a hundred.
const EVERY: usize = 100;

/// The cases of kind 14 for the harness: every call, with the 32 bits the Rust
/// gives for it.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(14u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    // The Rust and the guest's code run here on two kinds of machine, which give
    // different bits to a NaN that an operation makes.
    let count = rects::for_each(EVERY, false, |case| {
        let (ask, inputs): (u8, &[u32]) = match &case.ask {
            Ask::Clamp(values) => (0, values),
            Ask::Floor(value) => (1, std::slice::from_ref(value)),
            Ask::Ceil(value) => (2, std::slice::from_ref(value)),
            Ask::Round(value) => (3, std::slice::from_ref(value)),
            Ask::Sqrt(value) => (4, std::slice::from_ref(value)),
            Ask::Right(values) => (5, values),
            Ask::Bottom(values) => (6, values),
            Ask::Empty(values) => (7, values),
            Ask::Contains(values) => (8, values),
            Ask::Meet(values) => (9, values),
            Ask::Inflate(values) => (10, values),
        };
        bytes.push(ask);
        bytes.extend([0; 7]);
        let mut all = [0u64; 8];
        for (slot, input) in all.iter_mut().zip(inputs) {
            *slot = u64::from(*input);
        }
        for n in all {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend((case.expected.len() as u64).to_le_bytes());
        for n in &case.expected {
            bytes.extend(u64::from(*n).to_le_bytes());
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
fn guest_rectangles_match_rust() {
    let path = env::var_os("PATH").unwrap_or_default();
    let home = env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo/bin"));
    let Some(compiler) = env::split_paths(&path)
        .chain(home)
        .map(|dir| dir.join("in"))
        .find(|file| file.is_file())
    else {
        println!("inauguration-math-guest: skipped: in not found on PATH or in ~/.cargo/bin");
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
            println!("inauguration-math-guest: skipped: xcrun not found");
            return;
        }
        Err(e) => panic!("cannot run xcrun: {e}"),
        Ok(output) if !output.status.success() => {
            println!("inauguration-math-guest: skipped: xcrun could not find clang");
            return;
        }
        Ok(_) => {}
    }
    if !Command::new("/usr/bin/arch")
        .args(["-x86_64", "/usr/bin/true"])
        .output()
        .is_ok_and(|output| output.status.success())
    {
        println!("inauguration-math-guest: skipped: no x86_64 runtime");
        return;
    }

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let name = format!("inuit-math-{}-{}", std::process::id(), stamp.as_nanos());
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
        println!("inauguration-math-guest: skipped: the compiler has no type f32");
        return;
    }
    let object = temp.0.join("libmath.a");
    let source = temp.0.join("math.in");
    fs::copy(manifest.join("../../inaug/math.in"), &source).unwrap();
    let compiled = compile(&source, &object);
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

    let file = temp.0.join("math.cases");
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
