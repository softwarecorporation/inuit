use inuit::ScreenFrames;
use inuit_window::{Field, Frames, Input};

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

    /// UIKit reads the selection and marked range before the next frame.
    pub fn edit(&mut self, input: &Input) -> Option<Result<Option<Field>, String>> {
        let Self::Inuit(screen) = self else { return None };
        Some(screen.apply(input).map(|()| screen.field()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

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
            let field = screen.edit(&Input::Marked { text: text.into(), selected: end..end }).unwrap().unwrap().unwrap();
            assert_eq!(field, Field { text: text.into(), caret: end, anchor: end, marked: Some((0, end)) });
            draw(&mut screen);
            assert_eq!(screen.frames().field(), Some(field));
        }
        assert!(changes.borrow().is_empty());
        let field = screen.edit(&Input::Text("你好".into())).unwrap().unwrap().unwrap();
        assert_eq!(field, Field { text: "你好".into(), caret: 2, anchor: 2, marked: None });
        draw(&mut screen);
        assert_eq!(screen.frames().field(), Some(field));
        assert_eq!(&*changes.borrow(), &["你好"]);
        let mut other = Screen::Other(Box::new(ScreenFrames::new(inuit::Host::new(font.to_vec(), 0).unwrap(), "div", b"{}").unwrap()));
        assert!(other.edit(&Input::Unmarked).is_none());
    }
}
