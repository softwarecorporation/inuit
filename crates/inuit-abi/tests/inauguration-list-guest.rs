//! Compare the freestanding x86_64 object of `inaug/list.in` with the Rust
//! over the cases that the Mac test reads too.
//!
//! `inaug/list.in` imports nothing, so the harness sets the three words of
//! the arena up itself over a block of the size of the arena, and lends the
//! five words of a list. It then replays the steps of every list in the order
//! they come: `inuit-list-open` opens a list in an arena of which some bytes
//! may have been handed out already, and `inuit-list-push` appends an item to
//! the open list. After every step the status, the size the arena needed, the
//! five words of the list, the bytes handed out and every byte of the arena
//! must be what the Rust gave. The harness loads the object whole, so its
//! fixed-distance calls stay intact.
//!
//! The cases are those of `inauguration-list.rs` in `inuit-core`, which calls
//! the library on this Mac: items of twelve kinds, lists opened with room for
//! no item to eight, up to seventeen items pushed, arenas with one byte too
//! little for each block the list takes, with exactly enough and with room to
//! spare, bytes handed out before the list is opened, and the largest
//! capacities a word can hold. Every step is written to the file the harness
//! reads. Without the compiler `in`, without `clang` or without an x86_64
//! runtime the test prints one line and passes.

/// The cases of the Mac test `inauguration-list.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/lists.rs"]
mod lists;

use lists::Step;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

/// The cases of kind 12 for the harness: every step of every list in the order
/// to replay them, with what the Rust gave after it.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(12u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let count = lists::for_each(|case| {
        let plan = case.plan;
        let (opens, count, value): (u64, u64, &[u8]) = match &case.step {
            Step::Open { count } => (1, *count as u64, &[]),
            Step::Push { value } => (0, 0, value.as_slice()),
        };
        assert!(
            plan.room <= lists::MOST_ROOM
                && case.arena.len() == plan.room
                && (opens == 1 || value.len() == plan.kind.size),
            "{}",
            case.describe()
        );
        let header = [
            plan.kind.size as u64,
            plan.kind.align as u64,
            plan.before as u64,
            plan.room as u64,
            opens,
            count,
            case.status,
            case.needed,
            case.used as u64,
            value.len() as u64,
        ];
        for n in header {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend_from_slice(value);
        for n in case.words {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend_from_slice(&case.arena);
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
fn guest_lists_match_rust() {
    let path = env::var_os("PATH").unwrap_or_default();
    let home = env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo/bin"));
    let Some(compiler) = env::split_paths(&path)
        .chain(home)
        .map(|dir| dir.join("in"))
        .find(|file| file.is_file())
    else {
        println!("inauguration-list-guest: skipped: in not found on PATH or in ~/.cargo/bin");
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
            println!("inauguration-list-guest: skipped: xcrun not found");
            return;
        }
        Err(e) => panic!("cannot run xcrun: {e}"),
        Ok(output) if !output.status.success() => {
            println!("inauguration-list-guest: skipped: xcrun could not find clang");
            return;
        }
        Ok(_) => {}
    }
    if !Command::new("/usr/bin/arch")
        .args(["-x86_64", "/usr/bin/true"])
        .output()
        .is_ok_and(|output| output.status.success())
    {
        println!("inauguration-list-guest: skipped: no x86_64 runtime");
        return;
    }

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let name = format!("inuit-list-{}-{}", std::process::id(), stamp.as_nanos());
    let dir = env::temp_dir().join(name);
    fs::create_dir(&dir).unwrap();
    let temp = Temporary(dir);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let object = temp.0.join("liblist.a");
    // The compiler writes a cache beside its source, so compile a copy of it.
    let source = temp.0.join("list.in");
    fs::copy(manifest.join("../../inaug/list.in"), &source).unwrap();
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

    let file = temp.0.join("list.cases");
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
