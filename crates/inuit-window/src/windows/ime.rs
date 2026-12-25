use super::input::{Events, PREVIOUS_DOWN};
use crate::Input;
use std::{cell::RefCell, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Input::Ime::*, WindowsAndMessaging::*},
};

#[derive(Default)]
pub(super) struct Text {
    input: Vec<Input>,
    repeats: Vec<usize>,
    high: Option<(u16, bool)>,
    marked: bool,
    handled_result: bool,
    blurred: bool,
}

impl Text {
    pub fn drain_into(&mut self, events: &mut Events) {
        let offset = events.input.len();
        events
            .repeats
            .extend(self.repeats.drain(..).map(|i| offset + i));
        events.input.append(&mut self.input);
    }

    fn cancel(&mut self) {
        // Unmarked keeps the preedit. Replace only a live mark with nothing.
        if self.marked {
            self.input.push(Input::Text(String::new()));
            self.marked = false;
        }
    }

    fn update(&mut self, result: Option<String>, preedit: Option<String>, cursor: i32) {
        if self.blurred {
            return;
        }
        self.high = None;
        // A single message can commit one clause and start the next.
        if let Some(text) = result.filter(|s| !s.is_empty()) {
            self.input.push(Input::Text(text));
            self.handled_result = true;
            self.marked = false;
        }
        if let Some(text) = preedit {
            if text.is_empty() {
                self.cancel();
                return;
            }
            // IMM and Input count UTF-16 units. Never split a surrogate pair.
            let mut at = 0;
            for c in text.chars() {
                let next = at + c.len_utf16();
                if cursor >= 0 && next > cursor as usize {
                    break;
                }
                at = next;
            }
            self.input.push(Input::Marked {
                text,
                selected: at..at,
            });
            self.marked = true;
        }
    }
}

pub(super) fn handle(
    cell: &RefCell<Text>,
    hwnd: HWND,
    message: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> bool {
    if message == WM_IME_COMPOSITION && lp != 0 {
        let flags = lp as u32;
        if flags & GCS_RESULTSTR != 0 {
            // If this read fails, let USER32 translate this result even if
            // we already handled a previous clause in the same composition.
            cell.borrow_mut().handled_result = false;
        }
        // No RefCell borrow across IMM calls: they can reenter the procedure.
        // SAFETY: hwnd is the window receiving this message. Release its
        // context after copying the byte-counted, unterminated UTF-16 strings.
        unsafe {
            let context = ImmGetContext(hwnd);
            if context.is_null() {
                return false;
            }
            let read = |index| {
                let bytes = ImmGetCompositionStringW(context, index, null_mut(), 0);
                if bytes < 0 || bytes % 2 != 0 {
                    return None;
                }
                let mut units = vec![0u16; bytes as usize / 2];
                if bytes != 0
                    && ImmGetCompositionStringW(
                        context,
                        index,
                        units.as_mut_ptr().cast(),
                        bytes as u32,
                    ) != bytes
                {
                    return None;
                }
                Some(String::from_utf16_lossy(&units))
            };
            let result = if flags & GCS_RESULTSTR != 0 {
                read(GCS_RESULTSTR)
            } else {
                None
            };
            let preedit = if flags & GCS_COMPSTR != 0
                || (flags & GCS_CURSORPOS != 0 && flags & GCS_RESULTSTR == 0)
            {
                read(GCS_COMPSTR)
            } else {
                None
            };
            let cursor = ImmGetCompositionStringW(context, GCS_CURSORPOS, null_mut(), 0);
            ImmReleaseContext(hwnd, context);
            if flags & GCS_RESULTSTR != 0 && result.is_none() {
                return false;
            }
            cell.borrow_mut().update(result, preedit, cursor);
        }
        // DefWindowProc would turn the same result into WM_IME_CHAR / WM_CHAR.
        return true;
    }
    let mut state = cell.borrow_mut();
    match message {
        WM_SETFOCUS => {
            state.blurred = false;
            return false;
        }
        WM_KILLFOCUS => {
            state.blurred = true;
            state.handled_result = false;
            state.high = None;
            state.cancel();
            return false;
        }
        WM_IME_STARTCOMPOSITION => {
            state.high = None;
            state.handled_result = false;
        }
        WM_IME_CHAR => return state.handled_result || state.blurred,
        WM_IME_ENDCOMPOSITION | WM_IME_COMPOSITION => {
            state.handled_result = false;
            state.cancel();
        }
        WM_CHAR => {
            let unit = wp as u16;
            let repeated = lp & PREVIOUS_DOWN != 0;
            if (0xd800..=0xdbff).contains(&unit) {
                state.high = Some((unit, repeated));
            } else {
                let high = state
                    .high
                    .take()
                    .filter(|_| (0xdc00..=0xdfff).contains(&unit));
                let text: String =
                    char::decode_utf16(high.map(|(u, _)| u).into_iter().chain([unit]))
                        .flatten()
                        .filter(|c| !c.is_control())
                        .collect();
                if !text.is_empty() {
                    state.marked = false;
                    if repeated && high.is_none_or(|(_, repeat)| repeat) {
                        let index = state.input.len();
                        state.repeats.push(index);
                    }
                    state.input.push(Input::Text(text));
                }
            }
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn send(cell: &RefCell<Text>, message: u32, unit: u16) -> bool {
        handle(cell, null_mut(), message, unit.into(), 0)
    }

    #[test]
    fn repeats_follow_emitted_scalars_across_drains() {
        let cell = RefCell::new(Text::default());
        let mut events = Events::default();
        events.input.push(Input::Hover(None));
        cell.borrow_mut().update(Some("a".into()), None, 0);
        for (unit, flags) in [
            (13, PREVIOUS_DOWN),
            (97, 3),
            (97, PREVIOUS_DOWN | 3),
            (0xd83d, 0),
        ] {
            handle(&cell, null_mut(), WM_CHAR, unit, flags);
        }
        cell.borrow_mut().drain_into(&mut events);
        for unit in [0xde00, 0xd83d, 0xde00] {
            handle(&cell, null_mut(), WM_CHAR, unit, PREVIOUS_DOWN);
        }
        cell.borrow_mut().drain_into(&mut events);
        assert_eq!(
            events.input[1..],
            ["a", "a", "a", "😀", "😀"].map(|s| Input::Text(s.into()))
        );
        assert_eq!(events.repeats, [3, 5]);
    }

    #[test]
    fn commit_once_even_with_ime_char_then_accept_identical_typed_text() {
        let cell = RefCell::new(Text::default());
        send(&cell, WM_IME_STARTCOMPOSITION, 0);
        cell.borrow_mut().update(None, Some("か".into()), 1);
        cell.borrow_mut()
            .update(Some("加".into()), Some(String::new()), 0);
        assert!(send(&cell, WM_IME_CHAR, '加' as u16));
        send(&cell, WM_IME_ENDCOMPOSITION, 0);
        send(&cell, WM_CHAR, '加' as u16);
        assert_eq!(
            cell.into_inner().input,
            [
                Input::Marked {
                    text: "か".into(),
                    selected: 1..1
                },
                Input::Text("加".into()),
                Input::Text("加".into()),
            ]
        );
    }

    #[test]
    fn cancel_removes_only_the_uncommitted_clause_once() {
        for end in [WM_IME_ENDCOMPOSITION, WM_IME_COMPOSITION] {
            let cell = RefCell::new(Text::default());
            cell.borrow_mut()
                .update(Some("東".into()), Some("き".into()), 1);
            send(&cell, end, 0);
            send(&cell, WM_IME_ENDCOMPOSITION, 0);
            assert_eq!(
                cell.into_inner().input,
                [
                    Input::Text("東".into()),
                    Input::Marked {
                        text: "き".into(),
                        selected: 1..1
                    },
                    Input::Text(String::new()),
                ]
            );
        }
    }

    #[test]
    fn focus_loss_clears_mark_and_pending_surrogate() {
        let cell = RefCell::new(Text::default());
        cell.borrow_mut().update(None, Some("x".into()), 0);
        send(&cell, WM_CHAR, 0xd83d);
        assert!(!send(&cell, WM_KILLFOCUS, 0));
        cell.borrow_mut().update(Some("late".into()), None, 0);
        send(&cell, WM_IME_ENDCOMPOSITION, 0);
        send(&cell, WM_SETFOCUS, 0);
        for unit in [0xde00, 13, 0xd83d, 0xde00, 65] {
            send(&cell, WM_CHAR, unit);
        }
        assert_eq!(
            cell.into_inner().input,
            [
                Input::Marked {
                    text: "x".into(),
                    selected: 0..0
                },
                Input::Text(String::new()),
                Input::Text("😀".into()),
                Input::Text("A".into()),
            ]
        );
    }

    #[test]
    fn cursor_counts_utf16_units_and_stays_on_scalar_boundaries() {
        for (cursor, at) in [(0, 0), (1, 1), (2, 1), (3, 3), (20, 4), (-1, 4)] {
            let mut state = Text::default();
            state.update(None, Some("あ😀b".into()), cursor);
            assert_eq!(
                state.input,
                [Input::Marked {
                    text: "あ😀b".into(),
                    selected: at..at
                }]
            );
        }
    }
}
