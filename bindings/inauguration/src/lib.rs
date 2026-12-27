//! Native x86-64 Inauguration package. Only the ABI boundary handles Instrings.
use inuit::{Handler, HandlerBinding, Handlers, Host, ScreenFrames};
use inuit_window::{Options, show};
use serde_json::{Map, Value};
use std::{
    cell::{Cell, RefCell},
    fs,
    path::Path,
    rc::Rc,
};

type View = extern "C" fn(i64);
type Update = extern "C" fn(i64, *const u64) -> i64;

/// A borrowed native String: a readable eight-byte little-endian byte count
/// followed by that many UTF-8 bytes in the same immutable allocation. The
/// caller keeps the entire buffer live through the return of the exported call.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct InString(*const u8);

impl InString {
    fn text(&self) -> Result<&str, String> {
        if self.0.is_null() {
            return Err("null string".into());
        }
        // SAFETY: all exports require live, readable Instrings from the native caller.
        unsafe {
            let n = self.0.cast::<u64>().read_unaligned();
            if n > 64 * 1024 * 1024 {
                return Err("oversize string".into());
            }
            std::str::from_utf8(std::slice::from_raw_parts(self.0.add(8), n as usize))
                .map_err(|e| e.to_string())
        }
    }
}

// inuit_core::json::MAX_DEPTH is 48. Each array and its record consume two
// levels below the root. At depth 47 an array may still be empty.
const MAX_ROW_LEVELS: usize = 23;

// Each synchronous view callback writes a fresh object. No model pointer escapes into app code.
#[derive(Default)]
struct Fields {
    root: Map<String, Value>,
    rows: Option<(String, Vec<Value>)>,
    parents: Vec<(String, Vec<Value>)>,
}

impl Fields {
    fn target(&mut self) -> Result<&mut Map<String, Value>, String> {
        match &mut self.rows {
            None => Ok(&mut self.root),
            Some((_, rows)) => rows
                .last_mut()
                .and_then(Value::as_object_mut)
                .ok_or_else(|| "field before first row".into()),
        }
    }
}

thread_local! {
    static FIELDS: RefCell<Option<Result<Fields, String>>> = const { RefCell::new(None) };
}

fn edit(change: impl FnOnce(&mut Fields) -> Result<(), String>) {
    FIELDS.with_borrow_mut(|slot| {
        if let Some(Ok(fields)) = slot {
            if let Err(e) = change(fields) {
                *slot = Some(Err(e));
            }
        }
    });
}

fn bind(key: InString, value: Result<Value, String>) {
    edit(|fields| {
        fields.target()?.insert(key.text()?.to_owned(), value?);
        Ok(())
    });
}

/// # Safety
/// The key must be a live native String during a view callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_rows(key: InString) {
    edit(|fields| {
        fields.target()?;
        if let Some(parent) = fields.rows.replace((key.text()?.to_owned(), Vec::new())) {
            fields.parents.push(parent);
        }
        Ok(())
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn inuit_row() {
    edit(|fields| {
        if fields.parents.len() >= MAX_ROW_LEVELS {
            return Err("rows too deep".into());
        }
        let (_, rows) = fields.rows.as_mut().ok_or("row outside list")?;
        rows.push(Value::Object(Map::new()));
        Ok(())
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn inuit_end_rows() {
    edit(|fields| {
        let (key, rows) = fields.rows.take().ok_or("no open list")?;
        fields.rows = fields.parents.pop();
        fields.target()?.insert(key, Value::Array(rows));
        Ok(())
    });
}

/// # Safety
/// Both arguments must be live native Strings during a view callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_text(key: InString, value: InString) {
    bind(key, value.text().map(Value::from));
}

/// # Safety
/// The key must be a live native String during a view callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_number(key: InString, value: i64) {
    bind(key, Ok(value.into()));
}

/// # Safety
/// The key must be a live native String during a view callback.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_flag_bit(key: InString, bit: i64) {
    let value = match bit {
        0 => Ok(Value::Bool(false)),
        1 => Ok(Value::Bool(true)),
        _ => Err("invalid flag bit".into()),
    };
    bind(key, value);
}

fn model(view: View, state: i64) -> Result<Vec<u8>, String> {
    if FIELDS.with_borrow(Option::is_some) {
        return Err("nested view".into());
    }
    FIELDS.set(Some(Ok(Fields::default())));
    view(state);
    let fields = FIELDS.take().ok_or("missing view")??;
    if fields.rows.is_some() {
        return Err("unclosed rows".into());
    }
    serde_json::to_vec(&fields.root).map_err(|e| e.to_string())
}

fn dispatch(update: Update, state: i64, action: &str) -> i64 {
    // Each synchronous callback borrows its own aligned InString, even on reentry.
    const INLINE: usize = 32;
    #[repr(C)]
    struct Literal {
        len: u64,
        bytes: [u8; INLINE],
    }
    if action.len() <= INLINE {
        let mut text = Literal {
            len: action.len() as u64,
            bytes: [0; INLINE],
        };
        text.bytes[..action.len()].copy_from_slice(action.as_bytes());
        return update(state, (&raw const text).cast());
    }
    let mut words = Vec::with_capacity(1 + action.len().div_ceil(8));
    words.push(action.len() as u64);
    for bytes in action.as_bytes().chunks(8) {
        let mut word = [0; 8];
        word[..bytes.len()].copy_from_slice(bytes);
        words.push(u64::from_ne_bytes(word));
    }
    update(state, words.as_ptr())
}

fn publish(view: View, handle: &inuit::ScreenHandle, state: &Cell<i64>, next: i64) {
    match model(view, next).and_then(|data| handle.set_data(&data)) {
        Ok(_) => state.set(next),
        Err(e) => eprintln!("inuit: {e}"),
    }
}

fn run(
    path: InString,
    w: i64,
    h: i64,
    scale: i64,
    draw: impl FnOnce(Host, Vec<u8>, &str) -> Result<(), String>,
) -> i64 {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let path = path.text()?;
        if !inuit::valid_size(w as f32, h as f32, scale as f32) {
            return Err("invalid dimensions".into());
        }
        let source = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let ir = inuit_crepus::lower_for_inuit(&source).map_err(|e| e.to_string())?;
        let mut host = Host::new(
            include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(),
            0,
        )?;
        host.set_folder(Path::new(path).parent().unwrap_or(Path::new(".")));
        draw(host, ir.into_bytes(), path)
    })) {
        Ok(Ok(())) => 0,
        Ok(Err(e)) => {
            eprintln!("inuit: {e}");
            1
        }
        Err(_) => 2,
    }
}

/// # Safety
/// Use the main thread and a live native path. Non-null callbacks must match
/// `View` and `Update` exactly, never unwind and stay valid until close. The
/// event is an immutable InString owned by dispatch, valid only during update.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_window(
    path: InString,
    w: i64,
    h: i64,
    state: i64,
    view: Option<View>,
    update: Option<Update>,
) -> i64 {
    let (Some(view), Some(update)) = (view, update) else {
        eprintln!("inuit: null window callback");
        return 1;
    };
    run(path, w, h, 1, |host, ir, title| {
        let screen = ScreenFrames::from_ir(host, ir, &model(view, state)?)?;
        let handle = screen.handle();
        let state = Cell::new(state);
        let screen = screen.on_event(move |line| {
            let Ok(event) = serde_json::from_str::<Value>(line) else {
                return;
            };
            let Some(action) = event["event"].as_str() else {
                return;
            };
            publish(view, &handle, &state, dispatch(update, state.get(), action));
        });
        show(
            Options {
                size: (w as f32, h as f32),
                title: title.into(),
            },
            Box::new(screen),
        )
    })
}

type Action = extern "C" fn(i64) -> i64;
enum Callback {
    Action(Action),
    Text(Update),
}

#[derive(Default)]
struct Declarations {
    bindings: Vec<HandlerBinding<String>>,
    exports: Vec<(String, Callback)>,
}

thread_local! {
    static DECLARATIONS: RefCell<Option<Result<Declarations, String>>> = const { RefCell::new(None) };
}

fn register(add: impl FnOnce(&mut Declarations) -> Result<(), String>) {
    DECLARATIONS.with_borrow_mut(|slot| {
        if let Some(Ok(table)) = slot {
            if let Err(error) = add(table) {
                *slot = Some(Err(error));
            }
        }
    });
}

/// # Safety
/// Both names must be live native Strings during declaration.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_on(event: InString, export: InString) {
    register(|table| {
        table.bindings.push(HandlerBinding {
            event: event.text()?.into(),
            export: export.text()?.into(),
            argument: None,
        });
        Ok(())
    });
}

/// # Safety
/// All three arguments must be live native Strings during declaration.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_on_text(event: InString, export: InString, argument: InString) {
    register(|table| {
        table.bindings.push(HandlerBinding {
            event: event.text()?.into(),
            export: export.text()?.into(),
            argument: Some(argument.text()?.into()),
        });
        Ok(())
    });
}

/// # Safety
/// Supply a live native name and a nonthrowing Action valid through window close.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_action(name: InString, call: Option<Action>) {
    register(|table| {
        table.exports.push((
            name.text()?.into(),
            Callback::Action(call.ok_or("null action")?),
        ));
        Ok(())
    });
}

/// # Safety
/// As for inuit_action, but supply an Update borrowing the text only during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_text_action(name: InString, call: Option<Update>) {
    register(|table| {
        table.exports.push((
            name.text()?.into(),
            Callback::Text(call.ok_or("null text action")?),
        ));
        Ok(())
    });
}

/// # Safety
/// As for inuit_window, with a nonthrowing declare() callback instead of update.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_declared_window(
    path: InString,
    w: i64,
    h: i64,
    initial: i64,
    view: Option<View>,
    declare: Option<extern "C" fn()>,
) -> i64 {
    run(path, w, h, 1, |host, ir, title| {
        let view = view.ok_or("null view")?;
        let declare = declare.ok_or("null declaration callback")?;
        if DECLARATIONS.with_borrow(Option::is_some) {
            return Err("nested declaration".into());
        }
        DECLARATIONS.set(Some(Ok(Declarations::default())));
        declare();
        let table = DECLARATIONS.take().ok_or("missing declarations")??;
        let state = Rc::new(Cell::new(initial));
        let exports = table
            .exports
            .into_iter()
            .map(|(name, callback)| {
                let state = state.clone();
                let handler = match callback {
                    Callback::Action(call) => Handler::Action(Box::new(move |handle| {
                        publish(view, handle, &state, call(state.get()));
                    })),
                    Callback::Text(call) => Handler::Text(Box::new(move |handle, text| {
                        publish(view, handle, &state, dispatch(call, state.get(), text));
                    })),
                };
                (name, handler)
            })
            .collect();
        let program = Handlers::from_owned(table.bindings, exports)?;
        let mut screen =
            ScreenFrames::from_ir(host, ir, &model(view, initial)?)?.with_handlers(program);
        // Reject an invalid initial layout before creating a native window.
        screen.show(&[], w as f32, h as f32, 1., &mut |_| {})?;
        show(
            Options {
                size: (w as f32, h as f32),
                title: title.into(),
            },
            Box::new(screen),
        )
    })
}

fn snapshot(
    path: InString,
    output: InString,
    w: i64,
    h: i64,
    scale: i64,
    data: impl FnOnce() -> Result<Vec<u8>, String>,
) -> i64 {
    run(path, w, h, scale, |mut host, ir, _| {
        let data = data()?;
        let frame = host
            .frame(&ir, &data, w as f32, h as f32, scale as f32)
            .map_err(|e| e.to_string())?;
        inuit::write_png(
            output.text()?,
            frame.layout.width as u32,
            frame.layout.height as u32,
            &inuit::software(&frame),
        )
    })
}

/// # Safety
/// Pass live native Strings. A non-null callback must match `View` exactly,
/// never unwind and stay valid throughout the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_snapshot(
    path: InString,
    output: InString,
    w: i64,
    h: i64,
    scale: i64,
    state: i64,
    view: Option<View>,
) -> i64 {
    let Some(view) = view else {
        eprintln!("inuit: null snapshot callback");
        return 1;
    };
    snapshot(path, output, w, h, scale, || model(view, state))
}

/// # Safety
/// All three strings must be live native Strings throughout the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_render_file(
    path: InString,
    context: InString,
    output: InString,
    w: i64,
    h: i64,
    scale: i64,
) -> i64 {
    snapshot(path, output, w, h, scale, || {
        let json = context.text()?;
        serde_json::from_str::<Map<String, Value>>(json).map_err(|e| e.to_string())?;
        Ok(json.as_bytes().to_vec())
    })
}

#[test]
fn child_lists_restore_the_enclosing_row() {
    extern "C" fn view(state: i64) {
        let groups = InString(b"\x06\0\0\0\0\0\0\0groups".as_ptr());
        let items = InString(b"\x05\0\0\0\0\0\0\0items".as_ptr());
        let extra = InString(b"\x05\0\0\0\0\0\0\0extra".as_ptr());
        let id = InString(b"\x02\0\0\0\0\0\0\0id".as_ptr());
        // SAFETY: Each key is a static length-prefixed native string.
        unsafe {
            inuit_rows(groups);
            inuit_row();
            inuit_rows(items);
            inuit_row();
            inuit_number(id, state);
            inuit_end_rows();
            inuit_number(id, 7);
            inuit_rows(extra);
            inuit_end_rows();
            inuit_row();
            inuit_number(id, 8);
            inuit_end_rows();
        }
    }
    let data = model(view, 17).unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&data).unwrap(),
        serde_json::json!({"groups": [{"items": [{"id": 17}], "id": 7, "extra": []}, {"id": 8}]})
    );
}

#[test]
fn text_survives_nested_dispatch_across_the_inline_limit() {
    const CASES: [&str; 6] = [
        "",
        "Café 🌲",
        "12345678123456781234567812345é",
        "1234567812345678123456781234🌲",
        "12345678123456781234567812345🌲",
        "1234567812345678123456781234567812345678",
    ];
    extern "C" fn check(state: i64, words: *const u64) -> i64 {
        if state > 0 && dispatch(check, state - 1, CASES[state as usize - 1]) != state - 1 {
            return -1;
        }
        if InString(words.cast()).text() == Ok(CASES[state as usize]) {
            state
        } else {
            -1
        }
    }
    assert_eq!(dispatch(check, 5, CASES[5]), 5);
}
