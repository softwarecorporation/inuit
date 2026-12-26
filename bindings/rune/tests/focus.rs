use rune::{Cx, El, Env, Key, KeyEvent, Mods, Runtime, Tx, col, el};

#[test]
fn previews_descend_the_focused_branch_before_keys_bubble() {
    type Log = Vec<(&'static str, bool, bool)>;
    let view = |_: &Log, _: &mut Cx<Log>| {
        let record = |name| {
            move |log: &mut Log, _: &KeyEvent, tx: &mut Tx| {
                log.push((name, tx.key_on_focused(), tx.key_repeat()));
                false
            }
        };
        let target = el()
            .key("target")
            .size(120., 40.)
            .focusable(true)
            .on_key_preview(record("target preview"))
            .on_key(record("target"));
        let parent = col()
            .size(120., 40.)
            .on_key_preview(record("parent preview"))
            .child(target);
        col()
            .size(120., 100.)
            .on_key_preview(record("replaced"))
            .on_key(record("root"))
            .on_key_preview(record("root preview"))
            .child(parent)
            .child(el().size(120., 40.).on_key_preview(record("sibling")))
    };
    let mut rt = Runtime::new(vec![], view, (120., 100.), Env::default());
    rt.on_key = Some(|log, _, tx| {
        log.push(("app", tx.key_on_focused(), tx.key_repeat()));
        false
    });
    rt.frame(0.);
    rt.key(Key::Tab.into());
    rt.repeat_key(Key::Down.into());
    rt.frame(0.);
    assert_eq!(
        rt.state,
        [
            ("app", false, false),
            ("root preview", false, true),
            ("parent preview", false, true),
            ("target preview", true, true),
            ("target", true, true),
            ("root", false, true),
            ("app", false, true),
        ]
    );
}

#[test]
fn a_consumed_preview_stops_navigation_activation_and_fallback() {
    let view = |_: &String, _: &mut Cx<String>| {
        let item = |id: &'static str| {
            el().key(id)
                .size(120., 40.)
                .focusable(true)
                .on_key_preview(move |log: &mut String, event, tx| {
                    assert!(tx.key_on_focused());
                    log.push_str(id);
                    event.key == Key::Tab || event.key == Key::Text(" ".into())
                })
                .on_press(|log: &mut String| log.push('!'))
        };
        let group = col()
            .size(120., 80.)
            .focus_group()
            .on_key_preview(|log: &mut String, event, tx| {
                log.push('p');
                event.key == Key::Escape || (event.key == Key::Right && tx.key_repeat())
            })
            .on_key(|log: &mut String, _, _| {
                log.push('k');
                false
            })
            .children([item("a"), item("b")]);
        col().size(120., 120.).children([group, item("c")])
    };
    let mut rt = Runtime::new(String::new(), view, (120., 120.), Env::default());
    rt.frame(0.);
    rt.key(Key::Tab.into());
    rt.frame(0.);
    rt.on_key = Some(|log, _, _| {
        log.push('g');
        false
    });
    for (key, repeat, expected) in [
        (Key::Right, false, "pak"),
        (Key::Right, true, "p"),
        (Key::Escape, false, "p"),
        (Key::Tab, false, "pb"),
        (Key::Text(" ".into()), false, "pb"),
        (Key::Enter, false, "pbkg"),
    ] {
        rt.state.clear();
        if repeat {
            rt.repeat_key(key.into());
        } else {
            rt.key(key.into());
        }
        rt.frame(0.);
        assert_eq!(rt.state, expected);
    }
}

#[test]
fn queued_activation_repeats_do_not_transfer_to_the_next_control() {
    type State = (bool, String);
    let view = |(remove, log): &State, _: &mut Cx<State>| {
        let mut root = col().size(200., 150.).focus_group();
        for id in ['a', 'b', 'c'] {
            let gone = id == 'a' && !log.is_empty();
            if gone && *remove {
                continue;
            }
            root = root.child(
                el().key(id.to_string())
                    .size(100., 40.)
                    .focusable(!gone)
                    .on_key(move |s: &mut State, event, tx| {
                        s.1.push(if tx.key_repeat() {
                            id.to_ascii_uppercase()
                        } else {
                            id
                        });
                        event.key == Key::Enter
                    })
                    .on_press(|s: &mut State| s.1.push('!')),
            );
        }
        root
    };
    for remove in [false, true] {
        for (key, expected) in [(Key::Enter, "aBcC"), (Key::Text(" ".into()), "a!Bc!C")] {
            let mut rt = Runtime::new((remove, String::new()), view, (200., 150.), Env::default());
            rt.frame(0.);
            rt.key(Key::Tab.into());
            rt.frame(0.);
            rt.key(key.clone().into());
            rt.repeat_key(key.clone().into());
            rt.repeat_key(Key::Right.into());
            rt.key(key.clone().into());
            rt.repeat_key(key.into());
            rt.frame(0.);
            assert_eq!(rt.state.1, expected);
        }
    }
}

#[test]
fn releasing_over_a_child_keeps_the_parent_press_and_focus() {
    let view = |_: &String, _: &mut Cx<String>| {
        let parent = col()
            .key("parent")
            .size(120., 120.)
            .focusable(true)
            .on_press(|s: &mut String| s.push('p'))
            .child(
                el().key("child")
                    .size(120., 40.)
                    .focusable(true)
                    .on_press(|s: &mut String| s.push('c')),
            )
            .child(el().key("bare").size(120., 40.).focusable(true));
        col().size(120., 160.).child(parent)
    };
    let mut rt = Runtime::new(String::new(), view, (120., 160.), Env::new(false, 2.));
    rt.frame(0.);
    for (down, up, pressed, space) in [
        (100., 20., "p", "p"),
        (100., 60., "p", "p"),
        (20., 100., "", "c"),
        (60., 100., "", ""),
        (100., 140., "", "p"),
    ] {
        rt.state.clear();
        rt.pointer_down(60., down);
        rt.frame(0.);
        rt.pointer_up(60., up);
        rt.frame(0.);
        assert_eq!(rt.state, pressed, "release {down} -> {up}");
        rt.state.clear();
        rt.key(Key::Text(" ".into()).into());
        rt.frame(0.);
        assert_eq!(rt.state, space, "focus {down} -> {up}");
    }
}

#[test]
fn bare_target_consumes_space_without_pressing_its_parent_or_invoking_its_peer() {
    type State = (bool, String);
    let view = |(first, _): &State, _: &mut Cx<State>| {
        let item = || el().size(100., 40.).key("shared").focusable(true);
        let peer = item().on_key(|s: &mut State, _, _| {
            s.1.push('k');
            false
        });
        let parent = col()
            .size(100., 80.)
            .on_press(|s: &mut State| s.1.push('!'))
            .on_key(|s: &mut State, _, tx| {
                assert!(!tx.key_on_focused());
                s.1.push('p');
                false
            });
        if *first {
            parent.child(item()).child(peer)
        } else {
            parent.child(peer).child(item())
        }
    };
    for first in [true, false] {
        let mut rt = Runtime::new((first, String::new()), view, (100., 80.), Env::default());
        rt.on_key = Some(|s, event, _| {
            if event.key != Key::Text(" ".into()) {
                return false;
            }
            s.1.push('g');
            true
        });
        rt.frame(0.);
        let space = || Key::Text(" ".into());
        for key in [space(), Key::Tab, space(), Key::Tab, space()] {
            rt.key(key.into());
            rt.frame(0.);
        }
        assert_eq!(rt.state.1, if first { "gppkp" } else { "gkpkpp" });
        for (y, expected) in [(20., first), (60., !first)] {
            rt.state.1.clear();
            rt.pointer_down(10., y);
            rt.pointer_up(10., y);
            rt.frame(0.);
            rt.key(space().into());
            rt.frame(0.);
            assert_eq!(rt.state.1, if expected { "p" } else { "kp" });
        }
    }
}

#[test]
fn only_unhandled_plain_space_presses_the_focused_target_once() {
    type State = (char, String);
    let view = |(mode, _): &State, _: &mut Cx<State>| {
        let mut target = el().size(100., 40.).key("target").focusable(true);
        if *mode != 'o' {
            target = target.on_press(|s: &mut State| s.1.push('!'));
        }
        if *mode != 'b' {
            target = target.on_key(|s: &mut State, _, tx| {
                assert!(tx.key_on_focused());
                s.1.push('t');
                s.0 == 't'
            });
        }
        col()
            .size(200., 100.)
            .on_key(|s: &mut State, _, tx| {
                assert!(!tx.key_on_focused());
                s.1.push(if tx.key_repeat() { 'P' } else { 'p' });
                s.0 == 'p'
            })
            .child(target)
    };
    for (mode, expected) in [
        ('b', "pgpgp!P"),     // press only
        ('o', "tpgtpgtptP"),  // key only
        ('t', "tttt"),        // target handles
        ('p', "tptptptP"),    // parent handles
        ('u', "tpgtpgtp!tP"), // both decline
    ] {
        let mut rt = Runtime::new((mode, String::new()), view, (200., 100.), Env::default());
        rt.frame(0.);
        rt.key(Key::Tab.into());
        rt.frame(0.);
        rt.on_key = Some(|s, _, _| {
            s.1.push('g');
            false
        });
        let space = Key::Text(" ".into());
        for event in [
            Key::Enter.into(),
            KeyEvent {
                key: space.clone(),
                mods: Mods::SHIFT,
            },
            space.clone().into(),
        ] {
            rt.key(event);
            rt.frame(0.);
        }
        rt.repeat_key(space.into());
        rt.frame(0.);
        assert_eq!(rt.state.1, expected, "mode {mode}");
    }
}

#[test]
fn removed_tab_stop_prefers_another_independent_stop_over_group_members() {
    type State = (bool, Vec<&'static str>);
    let view = |(save, pressed): &State, _: &mut Cx<State>| {
        let button = |id: &'static str| {
            el().key(id)
                .size(100., 30.)
                .focusable(true)
                .on_press(move |s: &mut State| s.1.push(id))
        };
        let mut panel = col().size(100., 90.);
        if pressed.is_empty() {
            panel = panel.child(button("dismiss"));
        }
        let colors = col()
            .key("colors")
            .size(100., 60.)
            .focus_group()
            .children([button("blue"), button("red")]);
        let mut root = col().size(100., 120.).child(panel.child(colors));
        if *save {
            root = root.child(button("save"));
        }
        root
    };
    for (save, expected) in [(false, "blue"), (true, "save")] {
        let mut rt = Runtime::new((save, vec![]), view, (100., 120.), Env::default());
        rt.frame(0.);
        rt.key(Key::Tab.into());
        rt.key(Key::Text(" ".into()).into());
        rt.key(Key::Text(" ".into()).into());
        rt.frame(0.);
        assert_eq!(rt.state.1, ["dismiss", expected]);
    }
}

#[test]
fn removal_searches_the_wrapper_before_later_group_members() {
    type State = (bool, String);
    let view = |(focusable, log): &State, _: &mut Cx<State>| {
        let item = |id: &'static str| {
            el().size(100., 30.)
                .key(id)
                .focusable(true)
                .on_key(move |s: &mut State, _, _| {
                    s.1.push_str(id);
                    true
                })
        };
        let mut wrapper = col()
            .size(120., 60.)
            .key("wrap")
            .focusable(*focusable)
            .on_key(|s: &mut State, _, tx| {
                assert!(tx.key_on_focused());
                s.1.push('w');
                true
            })
            .child(item("b"));
        if log.is_empty() {
            wrapper = wrapper.child(item("t"));
        }
        col()
            .size(200., 200.)
            .focus_group()
            .child(wrapper)
            .child(item("f"))
    };
    for (focusable, expected) in [(false, "tb"), (true, "tw")] {
        let mut rt = Runtime::new(
            (focusable, String::new()),
            view,
            (200., 200.),
            Env::default(),
        );
        rt.frame(0.);
        rt.pointer_down(10., 45.);
        rt.pointer_up(10., 45.);
        rt.frame(0.);
        for _ in 0..2 {
            rt.key(Key::Enter.into());
            rt.frame(0.);
        }
        assert_eq!(rt.state.1, expected);
    }
}

#[test]
fn reparenting_and_removal_prefer_surviving_group_peers() {
    let view = |log: &String, _: &mut Cx<String>| {
        let item = |id: &'static str| {
            el().key(id).size(120., 30.).focusable(true).on_key(
                move |log: &mut String, event, _| {
                    if event.key != Key::Enter {
                        return false;
                    }
                    log.push_str(id);
                    true
                },
            )
        };
        let mut outer = col()
            .key("outer")
            .size(200., 200.)
            .focus_group()
            .child(item("a"));
        if log.len() < 3 {
            let ids: &[&str] = match log.len() {
                0 => &["b", "c", "d"],
                1 => &["d", "b", "c"],
                _ => &["d", "b"],
            };
            let inner = col()
                .key("inner")
                .size(160., 100.)
                .focus_group()
                .children(ids.iter().copied().map(item));
            outer = outer.child(inner).child(item("f"));
        }
        let mut side = col().size(200., 80.).key("side").child(item("y"));
        if log.len() >= 2 {
            side = side.child(item("c"));
        }
        col().size(300., 300.).child(outer).child(side)
    };
    let mut rt = Runtime::new(String::new(), view, (300., 300.), Env::default());
    rt.frame(0.);
    for key in [
        Key::Tab,
        Key::Tab,
        Key::Right,
        Key::Enter,
        Key::Enter,
        Key::Enter,
        Key::Enter,
    ] {
        rt.key(key.into());
        rt.frame(0.);
    }
    // Reorder c, move it to another parent, then remove b and its group.
    assert_eq!(rt.state, "ccba");
}

#[test]
fn nested_groups_roam_separately_and_tab_from_the_focused_member() {
    let view = |_: &String, _: &mut Cx<String>| {
        let item = |id: &'static str| {
            el().key(id)
                .size(120., 40.)
                .focusable(true)
                .on_key(move |log: &mut String, _, _| {
                    log.push_str(id);
                    false
                })
        };
        let inner = col()
            .size(140., 80.)
            .focus_group()
            .children([item("b"), item("c")]);
        let outer = col()
            .size(160., 160.)
            .focus_group()
            .children([item("a"), inner, item("f")]);
        col()
            .size(300., 300.)
            .children([item("x"), outer, item("y")])
    };
    let mut rt = Runtime::new(String::new(), view, (300., 300.), Env::default());
    rt.frame(0.);
    rt.key(Key::Tab.into());
    rt.frame(0.);
    for (from, key, mods) in [
        ("x", Key::Tab, Mods::NONE),
        ("a", Key::Right, Mods::NONE),
        ("f", Key::Tab, Mods::NONE),
        ("y", Key::Tab, Mods::SHIFT),
        ("b", Key::Left, Mods::NONE),
        ("c", Key::Tab, Mods::SHIFT),
        ("a", Key::Tab, Mods::NONE),
        ("b", Key::Tab, Mods::NONE),
        ("y", Key::Tab, Mods::NONE),
        ("x", Key::Tab, Mods::NONE),
    ] {
        rt.state.clear();
        rt.key(KeyEvent { key, mods });
        rt.frame(0.);
        assert_eq!(rt.state, from);
    }
}

#[test]
fn tab_skips_peers_and_plain_arrows_wrap_after_bubbling() {
    let view = |_: &String, _: &mut Cx<String>| {
        let item = |id: &'static str| {
            el().key(id)
                .size(120., 40.)
                .focusable(true)
                .on_key(move |log: &mut String, _, _| {
                    log.push_str(id);
                    false
                })
        };
        let group = col()
            .size(150., 120.)
            .focus_group()
            .on_key(|log: &mut String, e, _| {
                log.push('p');
                e.key == Key::Up
            })
            .children([item("a"), item("b"), item("c")]);
        col()
            .size(300., 300.)
            .children([item("x"), group, item("y")])
    };
    let mut rt = Runtime::new(String::new(), view, (300., 300.), Env::default());
    rt.on_key = Some(|log, _, _| {
        log.push('g');
        false
    });
    rt.frame(0.);
    for (key, mods, expected) in [
        (Key::Tab, Mods::NONE, "g"),
        (Key::Tab, Mods::NONE, "x"),
        (Key::Left, Mods::NONE, "ap"),
        (Key::Down, Mods::NONE, "cp"),
        (Key::End, Mods::NONE, "ap"),
        (Key::Home, Mods::NONE, "cp"),
        (Key::Right, Mods::NONE, "ap"),
        (Key::Up, Mods::NONE, "bp"),
        (Key::Right, Mods::SHIFT, "bpg"),
        (Key::Tab, Mods::NONE, "bp"),
        (Key::Tab, Mods::SHIFT, "y"),
        (Key::Tab, Mods::SHIFT, "ap"),
        (Key::Right, Mods::NONE, "xg"),
    ] {
        rt.state.clear();
        rt.key(KeyEvent { key, mods });
        rt.frame(0.);
        assert_eq!(rt.state, expected);
    }
}

#[test]
fn nested_handlers_run_before_navigation_and_app_fallback() {
    let view = |_: &String, _: &mut Cx<String>| {
        let target = |id: &'static str| {
            el().key(id).size(200., 80.).focusable(true).on_key(
                move |log: &mut String, event, tx| {
                    assert!(tx.key_on_focused());
                    log.push_str(id);
                    event.key == Key::Down
                },
            )
        };
        let parent = col()
            .size(200., 80.)
            .on_key(|log: &mut String, event, tx| {
                assert!(!tx.key_on_focused());
                log.push(if tx.key_repeat() { 'P' } else { 'p' });
                event.key == Key::Up || (event.key == Key::Tab && tx.key_repeat())
            })
            .child(el().size(200., 80.).child(target("a")));
        col()
            .size(300., 300.)
            .on_key(|log: &mut String, event, tx| {
                assert!(!tx.key_on_focused());
                log.push(if tx.key_repeat() { 'R' } else { 'r' });
                event.key == Key::Right
            })
            .child(parent)
            .child(target("b"))
    };
    let mut rt = Runtime::new(String::new(), view, (300., 300.), Env::default());
    rt.on_key = Some(|log, _, tx| {
        assert!(!tx.key_on_focused());
        log.push(if tx.key_repeat() { 'G' } else { 'g' });
        true
    });
    rt.frame(0.);
    rt.key(Key::Down.into());
    rt.frame(0.);
    assert_eq!(rt.state, "g");
    rt.pointer_down(40., 30.);
    rt.pointer_up(40., 30.);
    for (key, repeat, expected) in [
        (Key::Down, false, "a"),
        (Key::Up, true, "aP"),
        (Key::Right, false, "apr"),
        (Key::Text("x".into()), true, "aPRG"),
        (Key::Tab, true, "aP"),
        (Key::Tab, false, "apr"),
        (Key::Up, false, "brg"),
    ] {
        rt.state.clear();
        if repeat {
            rt.repeat_key(key.into());
        } else {
            rt.key(key.into());
        }
        rt.frame(0.);
        assert_eq!(rt.state, expected);
    }
}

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
