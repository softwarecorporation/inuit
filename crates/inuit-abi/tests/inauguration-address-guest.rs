//! Compare the freestanding x86_64 object of `inaug/address.in` with the Rust
//! over the cases that the Mac test reads too.
//!
//! `inaug/address.in` imports nothing, so the harness sets the three words of
//! the arena up itself over a block of the size of the arena, with the bytes
//! handed out before the call marked as handed out. It then calls
//! `inuit-address-decimal`, `inuit-address-concat`, `inuit-address-item` or
//! `inuit-address-unnamed` with what the Rust had. The status, where the text
//! lies in the arena, its length or the size the arena needed, the bytes
//! handed out and every byte of the arena afterwards must be what the Rust
//! gave. The harness loads the object whole, so its fixed-distance calls stay
//! intact.
//!
//! The cases are those of `inauguration-address.rs` in `inuit-core`, which
//! calls the library on this Mac: every number up to 20,000 and the edges of
//! the word, every list of up to three pieces of text, every name of a list of
//! up to three pieces with positions at the edges, and names in and out of
//! loops, each with one byte too little room for its text, with exactly enough
//! and with two bytes to spare. Every case is written to the file the harness
//! reads. Without the compiler `in`, without `clang` or without an x86_64
//! runtime the test prints one line and passes.

/// The cases of the Mac test `inauguration-address.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/addresses.rs"]
mod addresses;

use addresses::Call;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

/// The cases of kind 10 for the harness: every call in its arena, with the
/// status, the place and length of the text or the size needed, the bytes
/// handed out and the bytes of the arena afterwards.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(10u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let count = addresses::for_each(|case| {
        assert!(
            case.room <= addresses::MOST_ROOM && case.arena.len() == case.room,
            "{}",
            case.describe()
        );
        // The two numbers a call takes, and whether an unnamed node is in a
        // loop and is the only child of the body.
        let (call, a, b, flags) = match &case.call {
            Call::Decimal(value) => (0, *value as u64, 0, 0),
            Call::Concat(_) => (1, 0, 0, 0),
            Call::Item { position, .. } => (2, *position as u64, 0, 0),
            Call::Unnamed { index, turn } => (
                3,
                u64::from(*index),
                turn.as_ref().map_or(0, |(_, at, _)| *at as u64),
                turn.as_ref()
                    .map_or(0, |(_, _, alone)| u64::from(*alone) * 2 + 1),
            ),
        };
        // The pieces of text a call takes: the list of `item` and of an unnamed
        // node in a loop, and the pieces of `concat`.
        let pieces: Vec<&str> = match &case.call {
            Call::Concat(parts) => parts.iter().map(String::as_str).collect(),
            Call::Item { list, .. } => vec![list.as_str()],
            Call::Unnamed {
                turn: Some((list, _, _)),
                ..
            } => vec![list.as_str()],
            _ => Vec::new(),
        };
        let header = [
            call,
            case.before as u64,
            case.room as u64,
            pieces.len() as u64,
            a,
            b,
            flags,
        ];
        for n in header {
            bytes.extend(n.to_le_bytes());
        }
        for piece in pieces {
            bytes.extend((piece.len() as u64).to_le_bytes());
            bytes.extend_from_slice(piece.as_bytes());
        }
        bytes.extend((case.status as i64).to_le_bytes());
        for n in [case.place, case.length, case.used as u64] {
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
fn guest_addresses_match_rust() {
    let path = env::var_os("PATH").unwrap_or_default();
    let home = env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo/bin"));
    let Some(compiler) = env::split_paths(&path)
        .chain(home)
        .map(|dir| dir.join("in"))
        .find(|file| file.is_file())
    else {
        println!("inauguration-address-guest: skipped: in not found on PATH or in ~/.cargo/bin");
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
            println!("inauguration-address-guest: skipped: xcrun not found");
            return;
        }
        Err(e) => panic!("cannot run xcrun: {e}"),
        Ok(output) if !output.status.success() => {
            println!("inauguration-address-guest: skipped: xcrun could not find clang");
            return;
        }
        Ok(_) => {}
    }
    if !Command::new("/usr/bin/arch")
        .args(["-x86_64", "/usr/bin/true"])
        .output()
        .is_ok_and(|output| output.status.success())
    {
        println!("inauguration-address-guest: skipped: no x86_64 runtime");
        return;
    }

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let name = format!("inuit-address-{}-{}", std::process::id(), stamp.as_nanos());
    let dir = env::temp_dir().join(name);
    fs::create_dir(&dir).unwrap();
    let temp = Temporary(dir);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let object = temp.0.join("libaddress.a");
    // The compiler writes a cache beside its source, so compile a copy of it.
    let source = temp.0.join("address.in");
    fs::copy(manifest.join("../../inaug/address.in"), &source).unwrap();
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

    let file = temp.0.join("address.cases");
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
