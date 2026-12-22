// unicode-bidi links alloc even without std. Keep it on the build host and
// ship only the changes in strong direction needed by the guest's arrows.
use std::{env, fs::File, io::Write, path::PathBuf};
use unicode_bidi::{BidiClass, bidi_class};

fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("direction.rs");
    let mut table = File::create(path)?;
    writeln!(table, "&[")?;
    let mut last = None;
    for ch in '\0'..=char::MAX {
        let direction = match bidi_class(ch) {
            BidiClass::L => Some(false),
            BidiClass::R | BidiClass::AL => Some(true),
            _ => None,
        };
        if direction != last {
            writeln!(table, "({:?}, {direction:?}),", ch as u32)?;
            last = direction;
        }
    }
    writeln!(table, "]")
}
