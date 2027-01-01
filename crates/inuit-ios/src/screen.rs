use inuit::ScreenFrames;
use inuit_core::tree::Role;
use inuit_window::{Control, Field, Frames, Input, Key};

/// Keep status in the spoken label: a listener can turn off hints. The range
/// belongs in the hint, leaving the field's live value available for editing.
pub(crate) fn speech(control: &Control) -> (String, Option<&str>, Option<String>) {
    let info = &control.semantics;
    let mut label = if control.name.is_empty() { info.form_name.clone() } else { control.name.clone() };
    let role = match info.role.as_str() {
        "spinbutton" => "Number field",
        "checkbox" => "Checkbox",
        "radio" => "Radio button",
        "switch" => "Switch",
        "progressbar" => "Progress",
        "" | "textbox" => match info.input_type.as_str() {
            "number" => "Number field",
            "range" => "Slider",
            "password" => "Secure text field",
            "email" => "Email field",
            "tel" => "Phone number field",
            "url" => "URL field",
            _ => "",
        },
        "button" | "heading" | "link" | "img" | "image" | "searchbox" => "",
        other => other,
    };
    for part in [role, if info.required { "Required" } else { "" }, if info.invalid { "Invalid value" } else { "" }] {
        if !part.is_empty() {
            if !label.is_empty() { label.push_str(", "); }
            label.push_str(part);
        }
    }
    let value = match info.role.as_str() {
        "switch" => Some(if control.pressed { "On" } else { "Off" }),
        "checkbox" | "radio" => Some(if control.pressed { "Checked" } else { "Unchecked" }),
        _ if info.input_type == "password" => None,
        _ if control.role == Role::Input => control.value.as_deref(),
        _ => control.value.as_deref().or_else(|| (!info.value.is_empty()).then_some(info.value.as_str())),
    };
    let mut hint = Vec::new();
    for (name, bound) in [("Minimum", &info.min), ("Maximum", &info.max), ("Step", &info.step)] {
        if !bound.is_empty() { hint.push(format!("{name} {bound}")); }
    }
    (label, value, (!hint.is_empty()).then(|| hint.join(". ")))
}

pub(crate) fn voice_over(controls: &[Control]) -> impl Iterator<Item = (usize, &Control, bool)> {
    controls.iter().enumerate().filter_map(|(at, control)| {
        if !control.semantics.label_for.is_empty() {
            return None;
        }
        if matches!(control.role, Role::Text | Role::Image) && controls.iter().any(|other| {
            matches!(other.role, Role::Button | Role::Input) && holds(other.rect, control.rect)
        }) {
            return None;
        }
        if control.role == Role::Text && names_target(controls, control) {
            return None;
        }
        Some((at, control, matches!(control.role, Role::Button | Role::Input)))
    })
}

/// Whether this text is the child of a label whose link names a button or an input.
fn names_target(controls: &[Control], text: &Control) -> bool {
    let Some(parent) = text.path.rsplit_once('/').map(|(parent, _)| parent) else {
        return false;
    };
    controls.iter().any(|label| {
        label.path == parent
            && controls.iter().any(|target| {
                target.path == label.semantics.label_for
                    && matches!(target.role, Role::Button | Role::Input)
            })
    })
}

/// Whether the rectangle `outer` holds the rectangle `inner`, with a point to
/// spare for the rounding of either.
fn holds(outer: [f32; 4], inner: [f32; 4]) -> bool {
    let [x, y, w, h] = outer;
    let [ix, iy, iw, ih] = inner;
    ix >= x - 1.0 && iy >= y - 1.0 && ix + iw <= x + w + 1.0 && iy + ih <= y + h + 1.0
}

pub(crate) enum Update {
    Will { text: bool, selection: bool },
    Did { text: bool, selection: bool, field: Option<Field> },
}

pub(crate) struct Pending {
    pub size: (f32, f32, f32),
    pub input: Vec<Input>,
    pub data: bool,
}

/// The C interface supplies an Inuit screen. Rust callers of `attach` can
/// supply other frame producers, which only accept input at a frame boundary.
pub(crate) enum Screen {
    Inuit(Box<ScreenFrames>),
    Other(Box<dyn Frames>),
}

impl Screen {
    pub fn frames(&mut self) -> &mut dyn Frames {
        match self {
            Self::Inuit(screen) => screen.as_mut(),
            Self::Other(frames) => frames.as_mut(),
        }
    }

    pub fn frame(&mut self, pending: &Pending, draw: &mut dyn FnMut(inuit_gpu::Source<'_>), mut update: impl FnMut(Update)) -> Result<(), String> {
        let (width, height, scale) = pending.size;
        // A frame needed only to display a UIKit edit must not interrupt composition.
        let external = pending.data || matches!(self, Self::Other(frames) if frames.needs_frame());
        let mut text = external;
        let mut selection = external;
        for input in &pending.input {
            match input {
                Input::Hover(_) | Input::Scroll { .. } | Input::FingerScroll { .. } => {}
                Input::Key(Key::Move { .. } | Key::SelectAll | Key::Up | Key::Down) => selection = true,
                _ => { text = true; selection = true; }
            }
        }
        update(Update::Will { text, selection });
        let frames = self.frames();
        let result = frames.frame(width, height, scale, &pending.input, draw);
        let field = frames.field();
        update(Update::Did { text, selection, field });
        result
    }

    /// UIKit reads the selection and marked range before the next frame.
    pub fn edit(&mut self, input: &Input, pending: &Pending, update: impl FnMut(Update)) -> Option<Result<Option<Field>, String>> {
        if matches!(self, Self::Other(_)) { return None }
        // Resolve earlier focus changes and host data without waiting for a Metal drawable.
        if (pending.data || !pending.input.is_empty()) && let Err(error) = self.frame(pending, &mut |_| {}, update) {
            return Some(Err(error));
        }
        let Self::Inuit(screen) = self else { return None };
        Some(screen.apply(input).map(|()| screen.field()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    const EMPTY: Pending = Pending { size: (400., 100., 2.), input: Vec::new(), data: false };

    #[test]
    fn voice_over_keeps_only_the_original_row_across_updates() {
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let ir = br#"{"version":7,"root":[{"kind":"forEach","bind":"rows","itemBody":[
            {"kind":"button","label":"Open","onClick":"open"}]}]}"#;
        let first = br#"{"rows":[{"key":"a"},{"key":"b"}]}"#;
        let mut app = ScreenFrames::from_ir(inuit::Host::new(font.to_vec(), 0).unwrap(), ir.to_vec(), first)
            .unwrap().on_event(|line| panic!("stale action: {line}"));
        let draw = |app: &mut ScreenFrames, data: &[u8]| {
            app.handle().set_data(data).unwrap();
            app.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
            voice_over(app.accessibility()).filter(|(_, _, press)| *press).map(|(i, _, _)| app.reader_key(i).into_owned()).collect::<Vec<_>>()
        };
        let original = draw(&mut app, first);
        let press = app.accessibility()[0].activate.clone();
        assert_eq!(draw(&mut app, first), original);
        assert_eq!(draw(&mut app, br#"{"rows":[{"key":"b"},{"key":"a"}]}"#), [original[1].clone(), original[0].clone()]);
        let replaced = draw(&mut app, br#"{"rows":[{"key":"b"},{"key":"c"}]}"#);
        assert!(!replaced.contains(&original[0]));
        press();
        assert!(!draw(&mut app, first).contains(&original[0]));
    }

    #[test]
    fn voice_over_reads_a_padded_bound_label_once() {
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let ir = br#"{"version":7,"root":[
            {"kind":"stack","axis":"column","style":{"htmlFor":"qty"},"children":[
                {"kind":"text","bind":"caption"}]},
            {"kind":"input","bind":"count","style":{"id":"qty"}}
        ]}"#;
        let mut screen = ScreenFrames::from_ir(inuit::Host::new(font.to_vec(), 0).unwrap(), ir.to_vec(), br#"{"caption":" Qty "}"#).unwrap();
        screen.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
        let elements = voice_over(screen.accessibility()).map(|(_, c, _)| (c.role, c.name.as_str())).collect::<Vec<_>>();
        assert_eq!(elements, [(Role::Input, "Qty")]);
    }

    #[test]
    fn voice_over_reads_a_separated_bound_label_and_a_button_label_once() {
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let ir = br#"{"version":7,"root":[
            {"kind":"stack","axis":"column","style":{"htmlFor":"qty"},"children":[
                {"kind":"text","bind":"caption"}]},
            {"kind":"image","alt":"Fox","style":{"width":20,"height":20}},
            {"kind":"input","bind":"count","style":{"id":"qty"}},
            {"kind":"stack","axis":"column","style":{"htmlFor":"save"},"children":[
                {"kind":"text","content":"Save"}]},
            {"kind":"button","label":"Keep","onClick":"keep","style":{"id":"save"}}
        ]}"#;
        let mut screen = ScreenFrames::from_ir(
            inuit::Host::new(font.to_vec(), 0).unwrap(),
            ir.to_vec(),
            br#"{"caption":" Qty "}"#,
        )
        .unwrap();
        screen.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
        let elements = voice_over(screen.accessibility())
            .map(|(_, c, _)| (c.role, c.name.as_str()))
            .collect::<Vec<_>>();
        assert_eq!(
            elements,
            [(Role::Image, "Fox"), (Role::Input, "Qty"), (Role::Button, "Keep")]
        );
    }

    #[test]
    fn voice_over_reads_the_linked_name_once_and_cannot_press_the_picture() {
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let ir = br#"{"version":7,"root":[
            {"kind":"text","content":"Count","style":{"id":"title","htmlFor":"qty"}},
            {"kind":"image","alt":"Fox","style":{"width":20,"height":20}},
            {"kind":"input","bind":"q","role":"spinbutton","invalid":true,"style":{"id":"qty","required":true,
             "formName":"quantity","formMin":"1","formMax":"99","formStep":"2","inputType":"number"}}
        ]}"#;
        let mut screen = ScreenFrames::from_ir(inuit::Host::new(font.to_vec(), 0).unwrap(), ir.to_vec(), br#"{"q":"1"}"#).unwrap();
        screen.frame(300., 180., 1., &[], &mut |_| {}).unwrap();
        let elements = voice_over(screen.accessibility()).map(|(_, c, press)| (c.role, c.name.as_str(), press)).collect::<Vec<_>>();
        assert_eq!(elements, [(Role::Image, "Fox", false), (Role::Input, "Count", true)]);
        let controls = screen.accessibility();
        assert_eq!(speech(&controls[1]), ("Fox".into(), None, None));
        assert_eq!(speech(&controls[2]), ("Count, Number field, Required, Invalid value".into(), Some("1"), Some("Minimum 1. Maximum 99. Step 2".into())));
    }

    #[test]
    fn voice_over_never_substitutes_a_template_value_for_a_field() {
        let mut field = Control {
            name: "Count".into(), role: Role::Input, path: String::new(), rect: [0.; 4], semantics: Default::default(),
            value: None, pressed: false, focused: false, disabled: false, activate: Rc::new(|| {}),
        };
        field.semantics.value = "private default".into();
        assert_eq!(speech(&field), ("Count".into(), None, None));
        field.value = Some("private edit".into());
        field.semantics.input_type = "password".into();
        assert_eq!(speech(&field).1, None);
    }

    #[test]
    fn voice_over_reads_the_state_of_a_toggle_instead_of_its_form_value() {
        let mut toggle = Control {
            name: String::new(), role: Role::Button, path: String::new(), rect: [0.; 4], semantics: Default::default(),
            value: None, pressed: false, focused: false, disabled: false, activate: Rc::new(|| {}),
        };
        toggle.semantics.form_name = "Notifications".into();
        toggle.semantics.role = "switch".into();
        toggle.semantics.value = "yes".into();
        assert_eq!(speech(&toggle), ("Notifications, Switch".into(), Some("Off"), None));
        toggle.pressed = true;
        assert_eq!(speech(&toggle).1, Some("On"));
        toggle.semantics.role = "checkbox".into();
        assert_eq!(speech(&toggle), ("Notifications, Checkbox".into(), Some("Checked"), None));
    }

    #[test]
    fn will_precedes_the_program_change_and_did_sees_the_new_field() {
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let log = Rc::new(RefCell::new(Vec::new()));
        let events = log.clone();
        let screen = ScreenFrames::new(inuit::Host::new(font.to_vec(), 0).unwrap(), "div\n  input #search bind=query w-80\n", br#"{"query":""}"#)
            .unwrap().on_event(move |_| events.borrow_mut().push("change"));
        let mut screen = Screen::Inuit(Box::new(screen));
        screen.frame(&EMPTY, &mut |_| {}, |_| {}).unwrap();
        let paste = Pending { input: vec![Input::Pasted("word".into())], ..EMPTY };
        screen.frame(&paste, &mut |_| {}, |update| match update {
            Update::Will { text: true, selection: true } => log.borrow_mut().push("will"),
            Update::Did { text: true, selection: true, field: Some(field) } => {
                assert_eq!(field.text, "word");
                log.borrow_mut().push("did");
            }
            _ => panic!("paste changes text and selection"),
        }).unwrap();
        assert_eq!(&*log.borrow(), &["will", "change", "did"]);
    }

    #[test]
    fn keyboard_reads_its_edit_even_after_a_host_echo_or_queued_key() {
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let screen = ScreenFrames::new(inuit::Host::new(font.to_vec(), 0).unwrap(), "div\n  input #search bind=query w-80\n", br#"{"query":""}"#).unwrap();
        let handle = screen.handle();
        let mut screen = Screen::Inuit(Box::new(screen));
        screen.frame(&EMPTY, &mut |_| {}, |_| {}).unwrap();
        screen.edit(&Input::Text("a".into()), &EMPTY, |_| {}).unwrap().unwrap();
        handle.set_data(br#"{"query":"a"}"#).unwrap();
        let echo = Pending { data: true, ..EMPTY };
        let field = screen.edit(&Input::Text("b".into()), &echo, |_| {}).expect("synchronous edit").unwrap().unwrap();
        assert_eq!(field.text, "ab");
        let key = Pending { input: vec![Input::Key(inuit_window::Key::SelectAll)], ..EMPTY };
        let field = screen.edit(&Input::Text("c".into()), &key, |_| {}).unwrap().unwrap().unwrap();
        assert_eq!(field.text, "c");
        screen.frame(&EMPTY, &mut |_| {}, |_| {}).unwrap();
        assert_eq!(screen.frames().field(), Some(field));
    }

    #[test]
    fn keyboard_reads_each_mark_before_drawing_and_confirms_once() {
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let host = inuit::Host::new(font.to_vec(), 0).unwrap();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let log = changes.clone();
        let screen = ScreenFrames::new(host, "div\n  input #search bind=query w-80\n", br#"{"query":""}"#)
            .unwrap().on_event(move |line| {
                let event: serde_json::Value = serde_json::from_str(line).unwrap();
                log.borrow_mut().push(event["change"].clone());
            });
        let mut screen = Screen::Inuit(Box::new(screen));
        let draw = |screen: &mut Screen| screen.frames().frame(400., 100., 2., &[], &mut |_| {}).unwrap();
        draw(&mut screen);
        for text in ["n", "ni", "ni hao"] {
            let end = text.len();
            let field = screen.edit(&Input::Marked { text: text.into(), selected: end..end }, &EMPTY, |_| {}).unwrap().unwrap().unwrap();
            assert_eq!(field, Field { text: text.into(), caret: end, anchor: end, marked: Some((0, end)) });
            draw(&mut screen);
            assert_eq!(screen.frames().field(), Some(field));
        }
        assert!(changes.borrow().is_empty());
        let field = screen.edit(&Input::Text("你好".into()), &EMPTY, |_| {}).unwrap().unwrap().unwrap();
        assert_eq!(field, Field { text: "你好".into(), caret: 2, anchor: 2, marked: None });
        draw(&mut screen);
        assert_eq!(screen.frames().field(), Some(field));
        assert_eq!(&*changes.borrow(), &["你好"]);
        let mut other = Screen::Other(Box::new(ScreenFrames::new(inuit::Host::new(font.to_vec(), 0).unwrap(), "div", b"{}").unwrap()));
        assert!(other.edit(&Input::Unmarked, &EMPTY, |_| {}).is_none());
    }
}
