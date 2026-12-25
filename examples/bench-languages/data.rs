use inuit_core::{json, scratch::Scratch};
use std::io::Write;

const CONTEXT: &[u8] = include_bytes!("../companion/context.json");
// Bound text and resolved click actions in CompanionScreen.inui order.
pub const SIZE: usize = 300;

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

// Only the linked data.in calls these bindings. Its Int handles borrow the
// document, its immutable values and a separate writer for one synchronous call.
struct Document<'a> {
    source: &'a [u8],
    scratch: Scratch<'a>,
    root: json::Json<'a>,
}

#[repr(transparent)]
struct Literal(*const u8);

impl Literal {
    fn text(&self) -> &str {
        // SAFETY: data.in passes only native String literals: a byte count
        // followed by that many UTF-8 bytes, live throughout the call.
        unsafe {
            let len = self.0.cast::<u64>().read_unaligned() as usize;
            std::str::from_utf8_unchecked(std::slice::from_raw_parts(self.0.add(8), len))
        }
    }
}

#[unsafe(no_mangle)]
extern "C" fn bench_parse<'a, 'b>(doc: &'b mut Document<'a>) -> Option<&'b json::Json<'a>> {
    doc.root = json::parse(doc.source, &mut doc.scratch).ok()?;
    Some(&doc.root)
}

#[unsafe(no_mangle)]
extern "C" fn bench_field<'a>(obj: &json::Json<'a>, key: Literal) -> Option<&'a json::Json<'a>> {
    let name = key.text();
    obj.fields()
        .iter()
        .find(|f| f.key == name)
        .map(|f| &f.value)
}

#[unsafe(no_mangle)]
extern "C" fn bench_count(value: Option<&json::Json>) -> i64 {
    match value {
        Some(json::Json::Arr(rows)) => rows.len() as i64,
        _ => -1,
    }
}

#[unsafe(no_mangle)]
extern "C" fn bench_at<'a>(array: &json::Json<'a>, index: usize) -> Option<&'a json::Json<'a>> {
    array.arr().get(index)
}

// Once a write fails, subsequent writes cannot turn a partial result into success.
type Output<'a> = Option<&'a mut [u8]>;

#[unsafe(no_mangle)]
extern "C" fn bench_text(out: &mut Output, obj: &json::Json, key: Literal) {
    *out = out.take().and_then(|mut dst| {
        dst.write_all(obj.field(key.text())?.str()?.as_bytes())
            .ok()?;
        Some(dst)
    });
}

#[unsafe(no_mangle)]
extern "C" fn bench_number(out: &mut Output, obj: &json::Json, key: Literal) {
    *out = out.take().and_then(|mut dst| {
        write!(dst, "{}", obj.field(key.text())?.num()?).ok()?;
        Some(dst)
    });
}

#[unsafe(no_mangle)]
extern "C" fn bench_append(out: &mut Output, text: Literal) {
    *out = out.take().and_then(|mut dst| {
        dst.write_all(text.text().as_bytes()).ok()?;
        Some(dst)
    });
}

unsafe extern "C" {
    fn zig_data(src: *const u8, len: usize, dst: *mut u8, cap: usize) -> usize;
    fn in_data(source: *mut std::ffi::c_void, out: *mut std::ffi::c_void) -> i64;
}

fn bound_data(source: &[u8], out: &mut [u8]) -> usize {
    let mut arena = [0; 4096];
    let mut doc = Document {
        source,
        scratch: Scratch::new(&mut arena),
        root: json::Json::Null,
    };
    let capacity = out.len();
    let mut writer = Some(out);
    // SAFETY: data.in parses once, indexes only within bench_count and keeps no handles.
    let ok = unsafe { in_data((&raw mut doc).cast(), (&raw mut writer).cast()) };
    if ok == 0 {
        return 0;
    }
    writer.map_or(0, |remaining| capacity - remaining.len())
}

// Independent of the compact timing fixture and the Rust reference. Exercise
// escaped strings, reordered fields, a multi-digit ID and repeated log rows.
pub fn check_bindings() {
    let source = br#"{
        "log":[{"json":"\"ok\"","caption":"A"},{"caption":"B","json":"!"}],
        "items":[{"tag":"?","id":42,"label":"\u00e9"}],
        "subtitle":"two", "linkStatus":"up", "itemsTitle":"list", "title":"one"
    }"#;
    let expected = "onetwouplistchoose:42é?A\"ok\"B!".as_bytes();
    let mut out = [0; 64];
    let n = bound_data(source, &mut out);
    assert_eq!(&out[..n], expected);
    assert_eq!(bound_data(source, &mut out[..n - 1]), 0);
    assert_eq!(bound_data(&source[..source.len() - 1], &mut out), 0);
}

pub fn run(lang: usize, out: &mut [u8]) {
    let src = std::hint::black_box(CONTEXT);
    let out = &mut out[..SIZE];
    let n = match lang {
        0 => rust_data(src, out),
        1 => unsafe { zig_data(src.as_ptr(), src.len(), out.as_mut_ptr(), SIZE) },
        2 => bound_data(src, out),
        _ => panic!("unknown data benchmark language"),
    };
    assert_eq!(n, SIZE);
}
