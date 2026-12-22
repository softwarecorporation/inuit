// Keep unicode-bidi's allocator on the build host. Layout and visual arrows
// use the same paragraph direction in the guest.
use std::{env, fs::File, io::Write, path::PathBuf};
use unicode_bidi::{BidiClass, bidi_class};

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut table = File::create(out.join("marks.rs"))?;
    let mut directions = File::create(out.join("direction.rs"))?;
    writeln!(table, "&[")?;
    writeln!(directions, "&[")?;
    let mut last = "Other";
    let mut inside = false;
    for ch in '\0'..=char::MAX {
        let class = bidi_class(ch);
        let direction = match class {
            BidiClass::L => "Left",
            BidiClass::R | BidiClass::AL => "Right",
            BidiClass::B => "Break",
            BidiClass::LRI | BidiClass::RLI | BidiClass::FSI => "Isolate",
            BidiClass::PDI => "Pop",
            _ => "Other",
        };
        if direction != last {
            writeln!(directions, "({}, {direction}),", ch as u32)?;
            last = direction;
        }
        let mark = class == BidiClass::NSM;
        if mark != inside {
            writeln!(table, "{},", ch as u32)?;
            inside = mark;
        }
    }
    writeln!(directions, "]")?;
    writeln!(table, "]")
}
