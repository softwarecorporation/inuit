//! Compare the freestanding x86_64 object of `inaug/edit.in` with Rust. The
//! harness loads the object whole so its fixed-distance calls stay intact.

use inuit_core::Selection;
use inuit_core::edit::{self, Field, Move};
use inuit_core::scratch::Scratch;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{env, fs};

const UNWRITTEN: u8 = 0xa5;
const INSERTIONS: &[&str] = &[
    "",
    "x",
    "é",
    "文",
    "😀",
    "ab文cd",
    "A longer text, with 文 and é and 😀 inside.",
];

fn cases(kind: u32) -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(kind.to_le_bytes());
    let mut count = 0u32;
    bytes.extend(count.to_le_bytes());

    let texts = (0..=17).map(|len| &"abcdefghijklmnopqr"[..len]).chain([
        "é",
        "文件",
        "😀",
        "aé文😀x",
        "The quick 文 fox jumps 😀 over the lazy é dog.",
        "😀😀😀😀",
    ]);
    for text in texts {
        let positions = (0..=text.len()).chain([text.len() + 1, text.len() + 5]);
        for caret in positions.clone() {
            for anchor in positions.clone() {
                let field = Field {
                    text,
                    selection: Selection { caret, anchor },
                };
                let mut record = |op: usize,
                                  extend: bool,
                                  inserted: &str,
                                  returned: i64,
                                  selection: Option<Selection>,
                                  expected: &[u8]| {
                    let room = expected.len();
                    for value in [
                        op,
                        usize::from(extend),
                        caret,
                        anchor,
                        text.len(),
                        inserted.len(),
                        room,
                        0, // flags
                    ] {
                        bytes.extend((value as u32).to_le_bytes());
                    }
                    bytes.extend_from_slice(text.as_bytes());
                    bytes.extend_from_slice(inserted.as_bytes());
                    bytes.resize(bytes.len() + room, UNWRITTEN);
                    bytes.extend(returned.to_le_bytes());
                    let caret = selection.map_or(u64::MAX, |s| s.caret as u64);
                    let anchor = selection.map_or(u64::MAX, |s| s.anchor as u64);
                    bytes.extend(caret.to_le_bytes());
                    bytes.extend(anchor.to_le_bytes());
                    bytes.extend_from_slice(expected);
                    count += 1;
                };

                match kind {
                    0..=2 => {
                        let insertions = if kind == 0 { INSERTIONS } else { &[""] };
                        for &inserted in insertions {
                            let mut buffer = [0; 256];
                            let mut scratch = Scratch::new(&mut buffer);
                            let result = match kind {
                                0 => edit::insert(&field, inserted, &mut scratch),
                                1 => edit::delete_backward(&field, &mut scratch),
                                _ => edit::delete_forward(&field, &mut scratch),
                            }
                            .unwrap();

                            // The guest needs whole words even when Rust's text fits.
                            let needed = result.text.len().next_multiple_of(8);
                            let mut out = [UNWRITTEN; 264];
                            if needed > 0 {
                                record(0, false, inserted, needed as i64, None, &out[..needed - 1]);
                            }
                            out[..result.text.len()].copy_from_slice(result.text.as_bytes());
                            out[result.text.len()..needed].fill(0);
                            for room in [needed, needed + 8] {
                                record(0, false, inserted, 0, Some(result.selection), &out[..room]);
                            }
                        }
                    }
                    3 => {
                        let moves = [Move::Backward, Move::Forward, Move::Start, Move::End];
                        for (op, way) in moves.into_iter().enumerate() {
                            for extend in [false, true] {
                                let moved = edit::move_caret(&field, way, extend);
                                record(op, extend, "", 0, Some(moved.selection), &[]);
                            }
                        }
                    }
                    4 => {
                        let all = edit::select_all(&field);
                        record(0, false, "", 0, Some(all.selection), &[]);
                    }
                    5 => {
                        let at = edit::boundary(text, caret);
                        record(0, false, "", at as i64, Some(Selection::at(0)), &[]);
                        break; // Boundary has no anchor.
                    }
                    _ => unreachable!(),
                }
            }
        }
    }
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
fn guest_edits_match_rust() {
    let path = env::var_os("PATH").unwrap_or_default();
    let home = env::var_os("HOME").map(|h| PathBuf::from(h).join(".cargo/bin"));
    let Some(compiler) = env::split_paths(&path)
        .chain(home)
        .map(|dir| dir.join("in"))
        .find(|file| file.is_file())
    else {
        println!("inauguration-edit-guest: skipped: in not found on PATH or in ~/.cargo/bin");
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
            println!("inauguration-edit-guest: skipped: xcrun not found");
            return;
        }
        Err(e) => panic!("cannot run xcrun: {e}"),
        Ok(output) if !output.status.success() => {
            println!("inauguration-edit-guest: skipped: xcrun could not find clang");
            return;
        }
        Ok(_) => {}
    }
    if !Command::new("/usr/bin/arch")
        .args(["-x86_64", "/usr/bin/true"])
        .output()
        .is_ok_and(|output| output.status.success())
    {
        println!("inauguration-edit-guest: skipped: no x86_64 runtime");
        return;
    }

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let name = format!("inuit-edit-{}-{}", std::process::id(), stamp.as_nanos());
    let dir = env::temp_dir().join(name);
    fs::create_dir(&dir).unwrap();
    let temp = Temporary(dir);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let object = temp.0.join("libedit.a");
    // The compiler writes a cache beside its source, so compile a copy of it.
    let source = temp.0.join("edit.in");
    fs::copy(manifest.join("../../inaug/edit.in"), &source).unwrap();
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

    for kind in 0..=5 {
        let file = temp.0.join(format!("{kind}.cases"));
        fs::write(&file, cases(kind)).unwrap();
        let status = Command::new("/usr/bin/arch")
            .arg("-x86_64")
            .arg(&harness)
            .arg(&object)
            .arg(file)
            .status()
            .unwrap();
        assert!(status.success(), "guest edit kind {kind} failed: {status}");
    }
}
