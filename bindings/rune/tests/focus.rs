use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, col, el};

fn board(_: &String, _: &mut Cx<String>) -> El {
    col().size(300., 300.).children(["a", "b"].map(|id| {
        el().key(id)
            .size(200., 80.)
            .focusable(true)
            .child(el().size(100., 60.).focusable(false))
            .on_key(move |log: &mut String, event, tx| {
                log.push_str(id);
                if tx.key_repeat() {
                    log.push('*');
                }
                event.key == Key::Down
            })
    }))
}

#[test]
fn repeats_follow_pointer_focus_and_fall_through_once() {
    let mut rt = Runtime::new(String::new(), board, (300., 300.), Env::default());
    rt.on_key = Some(|log, _, tx| {
        log.push(if tx.key_repeat() { 'G' } else { 'g' });
        true
    });
    rt.frame(0.);
    rt.key(Key::Down.into());
    rt.pointer_down(40., 30.);
    rt.key(Key::Down.into());
    rt.frame(0.);
    assert_eq!(rt.state, "ga");
    rt.pointer_up(40., 30.);
    rt.frame(0.);
    rt.state.clear();
    // One batch: the later pointer-down must not redirect the earlier key.
    rt.key(Key::Down.into());
    rt.pointer_down(40., 110.);
    rt.repeat_key(Key::Down.into());
    rt.frame(0.);
    assert_eq!(rt.state, "ab*");
    rt.pointer_up(40., 110.);
    rt.frame(0.);
    assert_eq!(rt.state, "ab*");
    rt.repeat_key(Key::Text("x".into()).into());
    rt.pointer_down(40., 240.);
    rt.pointer_up(40., 240.);
    rt.key(Key::Down.into());
    rt.frame(0.);
    assert_eq!(rt.state, "ab*b*Gg");
}

#[test]
fn tab_enters_and_cycles_in_both_directions_without_an_app_handler() {
    let mut rt = Runtime::new(String::new(), board, (300., 300.), Env::default());
    rt.frame(0.);
    rt.key(Key::Tab.into());
    rt.key(Key::Down.into());
    rt.repeat_key(Key::Tab.into());
    rt.repeat_key(Key::Down.into());
    rt.frame(0.);
    assert_eq!(rt.state, "aa*b*");
    for _ in 0..2 {
        rt.key(KeyEvent {
            key: Key::Tab,
            mods: Mods::SHIFT,
        });
        rt.key(Key::Down.into());
        rt.frame(0.);
    }
    assert_eq!(rt.state, "aa*b*baab");
}

#[test]
fn focus_follows_the_key_on_reorder_and_moves_when_disabled() {
    let view = |log: &String, _: &mut Cx<String>| {
        let ids = if log.is_empty() {
            ["a", "b"]
        } else {
            ["b", "a"]
        };
        col().size(300., 300.).children(ids.map(|id| {
            el().key(id)
                .size(200., 80.)
                .focusable(id == "b" || log.len() < 2)
                .on_key(move |log: &mut String, _, _| {
                    log.push_str(id);
                    true
                })
        }))
    };
    let mut rt = Runtime::new(String::new(), view, (300., 300.), Env::default());
    rt.on_key = Some(|log, _, _| {
        log.push('g');
        true
    });
    rt.frame(0.);
    rt.pointer_down(40., 30.);
    rt.pointer_up(40., 30.);
    rt.key(Key::Down.into());
    rt.frame(0.);
    for _ in 0..2 {
        rt.repeat_key(Key::Down.into());
        rt.frame(0.);
    }
    assert_eq!(rt.state, "aab");
}
