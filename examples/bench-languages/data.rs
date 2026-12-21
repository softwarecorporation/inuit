use inuit_core::{json, scratch::Scratch};
use std::io::Write;

const CONTEXT: &[u8] = include_bytes!("../companion/context.json");
// Bound text and resolved click actions in CompanionScreen.inui order.
pub const SIZE: usize = 309;

fn rust_data(source: &[u8], mut out: &mut [u8]) -> usize {
    let mut arena = [0; 4096];
    let root = json::parse(source, &mut Scratch::new(&mut arena)).unwrap();
    for key in ["title", "subtitle", "linkStatus", "itemsTitle"] {
        out.write_all(root.field(key).unwrap().str().unwrap().as_bytes())
            .unwrap();
    }
    for item in root.field("items").unwrap().arr() {
        write!(out, "choose:{}", item.field("id").unwrap().num().unwrap()).unwrap();
        for key in ["label", "tag"] {
            out.write_all(item.field(key).unwrap().str().unwrap().as_bytes())
                .unwrap();
        }
    }
    for entry in root.field("log").unwrap().arr() {
        for key in ["caption", "json"] {
            out.write_all(entry.field(key).unwrap().str().unwrap().as_bytes())
                .unwrap();
        }
    }
    SIZE - out.len()
}

// Pass literals rather than referring to static data in the native In object.
#[repr(C)]
struct Literal(*const u8, usize);

const LITERALS: [Literal; 12] = {
    const fn lit(s: &str) -> Literal {
        Literal(s.as_ptr(), s.len())
    }
    [
        lit("title"),
        lit("subtitle"),
        lit("linkStatus"),
        lit("itemsTitle"),
        lit("items"),
        lit("id"),
        lit("label"),
        lit("tag"),
        lit("log"),
        lit("caption"),
        lit("json"),
        lit("choose:"),
    ]
};

unsafe extern "C" {
    fn zig_data(src: *const u8, len: usize, dst: *mut u8, cap: usize) -> usize;
    fn in_data(
        src: *const u8,
        len: usize,
        dst: *mut u8,
        cap: usize,
        literals: *const Literal,
        tokens: *mut u64,
    ) -> usize;
}

pub fn run(lang: usize, out: &mut [u8]) {
    let src = std::hint::black_box(CONTEXT);
    let out = &mut out[..SIZE];
    // Both foreign readers handle the compact fixture's unescaped strings and
    // decimal IDs only. Each token occupies three words in the In scratch area.
    let n = match lang {
        0 => rust_data(src, out),
        1 => unsafe { zig_data(src.as_ptr(), src.len(), out.as_mut_ptr(), SIZE) },
        2 => {
            let mut tokens = [0; 64 * 3];
            unsafe {
                in_data(
                    src.as_ptr(),
                    src.len(),
                    out.as_mut_ptr(),
                    SIZE,
                    LITERALS.as_ptr(),
                    tokens.as_mut_ptr(),
                )
            }
        }
        _ => panic!("unknown data benchmark language"),
    };
    assert_eq!(n, SIZE);
}
