// As in inuit-abi, keep unicode-bidi's allocator on the build host. Each
// boundary toggles membership in the nonspacing mark class.
use std::{env, fs::File, io::Write, path::PathBuf};
use unicode_bidi::{BidiClass, bidi_class};

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    let mut table = File::create(PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("marks.rs"))?;
    writeln!(table, "&[")?;
    let mut inside = false;
    for ch in '\0'..=char::MAX {
        let mark = bidi_class(ch) == BidiClass::NSM;
        if mark != inside {
            writeln!(table, "{},", ch as u32)?;
            inside = mark;
        }
    }
    writeln!(table, "]")
}
