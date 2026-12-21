//! Compare the x86_64 guest entry point with the Rust C ABI, including untouched bytes.

#[path = "common/edit_entry.rs"]
mod edit_entry;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(6u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    // Kind 6 starts with two zero report words and compares exactly `room` bytes.
    let count = edit_entry::for_each([0; 4], |case, (code, report, out)| {
        let edit_entry::Case { op, extend, caret, anchor, text, inserted, room, null } = case;
        for n in [op, extend, caret, anchor, text.len() as u32, inserted.len() as u32, room as u32, null as u32] {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend_from_slice(text);
        bytes.extend_from_slice(inserted);
        bytes.resize(bytes.len() + room, edit_entry::FILL);
        bytes.extend(i64::from(code).to_le_bytes());
        for n in report {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend_from_slice(&out[..room]);
    });
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}

fn run(command: &mut Command) {
    let output = command.output().unwrap_or_else(|e| panic!("{command:?}: {e}"));
    assert!(output.status.success(), "{command:?}: {}\n{}\n{}", output.status,
        String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
}

#[test]
fn guest_edit_matches_rust() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let source = root.join("tests/guest/harness.c");
    if !source.try_exists().unwrap() {
        eprintln!("skipping guest edit: tests/guest/harness.c is missing");
        return;
    }
    let path = env::var_os("PATH").unwrap_or_default();
    let fallback = env::var_os("HOME").map(|home| PathBuf::from(home).join(".cargo/bin"));
    let Some(compiler) = env::split_paths(&path).chain(fallback).map(|p| p.join("in")).find(|p| p.is_file()) else {
        eprintln!("skipping guest edit: in not found on PATH or in ~/.cargo/bin");
        return;
    };
    if !env::split_paths(&path).any(|p| p.join("xcrun").is_file()) {
        eprintln!("skipping guest edit: xcrun not found on PATH");
        return;
    }
    if !Command::new("/usr/bin/arch").args(["-x86_64", "/usr/bin/true"]).output().is_ok_and(|o| o.status.success()) {
        eprintln!("skipping guest edit: x86_64 execution unavailable");
        return;
    }

    let dir = env::temp_dir().join(format!("inuit-edit-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let object = dir.join("edit.o");
    let harness = dir.join("harness");
    let data = dir.join("cases");
    fs::write(&data, cases()).unwrap();
    // The compiler can also cache beside an absolute source path.
    fs::copy(root.join("../../inaug/edit.in"), dir.join("edit.in")).unwrap();
    run(Command::new(std::path::absolute(compiler).unwrap()).current_dir(&dir)
        .args(["compile", "--path", "edit.in"])
        .args(["--target", "native", "--target-triple", "x86_64-unknown-none",
            "--linkage", "static-lib", "--profile", "lean", "--out"]).arg(&object));
    let developer = env::var_os("DEVELOPER_DIR").unwrap_or_else(|| "/Applications/Xcode.app/Contents/Developer".into());
    run(Command::new("xcrun").env("DEVELOPER_DIR", developer)
        .args(["clang", "-arch", "x86_64", "-O1"]).arg(source).arg("-o").arg(&harness));
    let ran = Command::new("/usr/bin/arch").arg("-x86_64").arg(&harness).arg(&object).arg(&data).output().unwrap();
    assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
    print!("{}", String::from_utf8_lossy(&ran.stdout));
    fs::remove_dir_all(dir).unwrap();
}
