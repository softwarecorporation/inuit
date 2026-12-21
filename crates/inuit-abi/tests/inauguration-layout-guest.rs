//! Compare the freestanding x86_64 object of `inaug/layout.in` with the small
//! helpers of the layout in the Rust.
//!
//! `inaug/layout.in` holds `fixed`, `sized`, `along`, `across`, `width_of`,
//! `height_of`, `limit_of`, `gaps` and `clipped`, and imports `inaug/style.in`,
//! which holds `gap_points`. All of them are compiled into one object. The
//! harness calls each function on the same numbers and tokens as the Rust, over
//! the cases of `inauguration-layout.rs` in `inuit-layout`, which calls the
//! library on this Mac. Every word written must be the same, and a word that is
//! not written must stay as it was. The gaps of a stack are not read here. One
//! case in fifty of those drawn from the seed is read. Without the compiler
//! `in`, without `clang` or without an x86_64 runtime the test prints one line
//! and passes.

/// The cases of the Mac test `inauguration-layout.rs` in `inuit-layout`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-layout/tests/common/layout.rs"]
mod layout;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

/// How many cases drawn from the seed are written: one in fifty.
const EVERY: usize = 50;

/// What the words lent hold before a call.
const MARK: u64 = 0xa5a5_a5a5_a5a5_a5a5;

/// The cases of kind 19 for the harness, with what the Rust gives for each.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(19u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    // A helper that may write nothing gives a code and then a word, which keeps
    // the mark when the code is 0.
    let code = |expected: &[u64]| -> Vec<u64> {
        if expected.is_empty() {
            vec![0, MARK]
        } else {
            let mut words = vec![1];
            words.extend_from_slice(expected);
            words
        }
    };
    layout::for_each(EVERY, |ask| {
        if matches!(ask, layout::Ask::Stack(_)) {
            return;
        }
        let expected = layout::answer(ask);
        let (helper, mut words, results): (u64, Vec<u64>, Vec<u64>) = match ask {
            layout::Ask::Fixed(kind, number) => (0, vec![u64::from(*kind), u64::from(*number)], code(&expected)),
            layout::Ask::Sized(kind, number, fixed, limit, content) => (
                1,
                vec![
                    u64::from(*kind),
                    u64::from(*number),
                    u64::from(fixed.is_some()),
                    fixed.map_or(0, |bits| u64::from(bits)),
                    u64::from(limit.is_some()),
                    limit.map_or(0, |bits| u64::from(bits)),
                    u64::from(*content),
                ],
                expected,
            ),
            layout::Ask::Along(first, second, direction) => (2, vec![u64::from(*first), u64::from(*second), u64::from(*direction)], expected),
            layout::Ask::Across(first, second, direction) => (3, vec![u64::from(*first), u64::from(*second), u64::from(*direction)], expected),
            layout::Ask::WidthOf(direction, main_kind, main, cross_kind, cross) => (
                4,
                vec![u64::from(*direction), u64::from(*main_kind), u64::from(*main), u64::from(*cross_kind), u64::from(*cross)],
                expected,
            ),
            layout::Ask::HeightOf(direction, main_kind, main, cross_kind, cross) => (
                5,
                vec![u64::from(*direction), u64::from(*main_kind), u64::from(*main), u64::from(*cross_kind), u64::from(*cross)],
                expected,
            ),
            layout::Ask::LimitOf(kind, number) => (6, vec![u64::from(*kind), u64::from(*number)], code(&expected)),
            layout::Ask::Gaps(count) => (7, vec![*count], expected),
            layout::Ask::Clipped(clip, rect) => {
                let mut words = vec![u64::from(clip.is_some())];
                words.extend(clip.unwrap_or([0; 4]).iter().map(|bits| u64::from(*bits)));
                words.extend(rect.iter().map(|bits| u64::from(*bits)));
                (8, words, expected)
            }
            layout::Ask::Gap(token) => (9, vec![token.len() as u64], code(&expected)),
            layout::Ask::Stack(_) => unreachable!("stacks are not read in the guest"),
        };
        bytes.extend(helper.to_le_bytes());
        bytes.extend((words.len() as u64).to_le_bytes());
        for word in words.drain(..) {
            bytes.extend(word.to_le_bytes());
        }
        if let layout::Ask::Gap(token) = ask {
            bytes.extend(token.as_bytes());
            let padding = (8 - token.len() % 8) % 8;
            bytes.resize(bytes.len() + padding, 0);
        }
        bytes.extend((results.len() as u64).to_le_bytes());
        for word in results {
            bytes.extend(word.to_le_bytes());
        }
        count += 1;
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
fn guest_layout_helpers_match_rust() {
    let path = env::var_os("PATH").unwrap_or_default();
    let home = env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo/bin"));
    let Some(compiler) = env::split_paths(&path)
        .chain(home)
        .map(|dir| dir.join("in"))
        .find(|file| file.is_file())
    else {
        println!("inauguration-layout-guest: skipped: in not found on PATH or in ~/.cargo/bin");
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
            println!("inauguration-layout-guest: skipped: xcrun not found");
            return;
        }
        Err(e) => panic!("cannot run xcrun: {e}"),
        Ok(output) if !output.status.success() => {
            println!("inauguration-layout-guest: skipped: xcrun could not find clang");
            return;
        }
        Ok(_) => {}
    }
    if !Command::new("/usr/bin/arch")
        .args(["-x86_64", "/usr/bin/true"])
        .output()
        .is_ok_and(|output| output.status.success())
    {
        println!("inauguration-layout-guest: skipped: no x86_64 runtime");
        return;
    }

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let name = format!("inuit-layout-{}-{}", std::process::id(), stamp.as_nanos());
    let dir = env::temp_dir().join(name);
    fs::create_dir(&dir).unwrap();
    let temp = Temporary(dir);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let compiler = compiler.canonicalize().unwrap();
    let object = temp.0.join("liblayout.a");
    let source = temp.0.join("layout.in");
    // The compiler writes a cache beside its source, so the files are compiled
    // from copies. Every file that `inaug/layout.in` imports must be beside it.
    for file in ["layout.in", "style.in", "decimal.in", "soft.in"] {
        fs::copy(manifest.join("../../inaug").join(file), temp.0.join(file)).unwrap();
    }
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

    let file = temp.0.join("layout.cases");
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
