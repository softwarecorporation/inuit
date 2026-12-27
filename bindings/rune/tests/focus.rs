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
            .chain_on_key_preview(record("outer target preview"))
            .on_key(record("target"))
            .chain_on_key(record("outer target"));
        let parent = col()
            .size(120., 40.)
            .chain_on_key_preview(record("parent preview"))
            .chain_on_key(record("parent"))
            .child(target);
        col()
            .size(120., 100.)
            .chain_on_key_preview(record("replaced preview"))
            .chain_on_key(record("replaced"))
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
            ("outer target preview", true, true),
            ("target preview", true, true),
            ("target", true, true),
            ("outer target", true, true),
            ("parent", false, true),
            ("root", false, true),
            ("app", false, true),
        ]
    );
}

#[test]
fn only_the_consuming_key_handler_decides_whether_to_rebuild() {
    let view = |log: &String, cx: &mut Cx<String>| {
        let step = |id| {
            move |log: &mut String, event: &KeyEvent, tx: &mut Tx| {
                assert!(!tx.stays_local());
                log.push(id);
                match (id, &event.key) {
                    ('B', Key::Right) if tx.key_repeat() => tx.live_only(),
                    ('b', Key::Right) => tx.local_only(),
                    ('a', Key::Enter) => tx.live_only(),
                    _ => {
                        tx.live_only();
                        tx.local_only();
                        return false;
                    }
                }
                true
            }
        };
        col()
            .size(140., 100.)
            .child(
                el().key("target")
                    .size(120., 40.)
                    .focusable(true)
                    .on_key_preview(step('A'))
                    .chain_on_key_preview(step('B'))
                    .chain_on_key_preview(step(if cx.system_dark() { 'C' } else { 'L' }))
                    .on_key(step('a'))
                    .chain_on_key(step('b'))
                    .chain_on_key(step('c')),
            )
            .child(el().key(format!("shown:{log}")).size(10., 10.))
    };
    let mut rt = Runtime::new(String::new(), view, (140., 100.), Env::default());
    rt.on_key = Some(|log, event, tx| {
        assert!(!tx.stays_local());
        log.push('g');
        if event.key == Key::Enter {
            tx.live_only();
        }
        event.key != Key::Tab
    });
    // The initial view must exist before the first live-only key runs.
    for (key, repeat, handlers, shown) in [
        (Key::Enter, false, "g", ""),
        (Key::Tab, false, "g", ""),
        (Key::Right, true, "CB", ""),
        (Key::Right, false, "CBAab", "CBAab"),
        (Key::Enter, false, "CBAa", "CBAab"),
        (Key::Escape, false, "CBAabcg", "CBAabcg"),
    ] {
        rt.state.clear();
        if repeat {
            rt.repeat_key(key.into());
        } else {
            rt.key(key.into());
        }
        rt.frame(0.);
        assert_eq!(rt.state, handlers);
        assert!(rt.find(&format!("shown:{shown}")).is_some());
    }

    // Rebuild the pending light view before routing the live-only repeat.
    rt.state.clear();
    rt.set_system_dark(false);
    rt.repeat_key(Key::Right.into());
    rt.frame(0.);
    assert_eq!(rt.state, "LB");
    assert!(rt.find("shown:").is_some());
}

#[test]
fn a_detached_hit_hands_focus_back_from_its_exit_until_it_fades() {
    fn view(_: &String, cx: &mut Cx<String>) -> El {
        let button = |id: &'static str| {
            el().key(id)
                .size(100., 30.)
                .focusable(true)
                .on_press(move |s: &mut String| s.push_str(id))
        };
        let mut row = col().key("row").size(100., 30.);
        if !cx.system_dark() {
            row = row.child(button("old"));
        }
        col()
            .key("root")
            .size(100., 90.)
            .child(row)
            .child(button("peer"))
            .child(button("last"))
    }
    for (reduced, interrupt, idle, expected) in [
        (false, false, 0., "old:last"),
        (false, false, 0.2, "old:last"),
        (false, true, 0.2, "old:-:app"),
        (true, false, 0.171, "old:last"),
        (true, false, 0.172, "old:-:app"),
        (true, true, 0.03, "old:-:app"),
    ] {
        let mut rt = Runtime::new(String::new(), view, (100., 90.), Env::new(false, 1.));
        rt.set_system_reduced_motion(reduced);
        rt.on_key = Some(|s, event, tx| {
            if event.key == Key::Right {
                tx.live_only();
            } else {
                s.push_str(tx.focused().unwrap_or("-"));
                s.push(':');
                if event.key == Key::Text(" ".into()) {
                    s.push_str("app");
                }
            }
            true
        });
        rt.frame(0.);
        if interrupt {
            rt.set_system_dark(true);
            rt.frame(0.15);
            rt.set_system_dark(false);
            rt.frame(0.);
        }
        rt.set_system_dark(true);
        rt.key(Key::Right.into());
        rt.pointer_down(20., 15.);
        rt.frame(0.);
        rt.frame(idle);
        rt.key(Key::Text("z".into()).into());
        rt.key(Key::Text(" ".into()).into());
        rt.frame(0.);
        assert_eq!(rt.state, expected);
    }
}

#[test]
fn queued_presses_follow_the_hit_path_across_a_key_rebuild() {
    type State = (bool, String);
    let view = |(reparent, _): &State, cx: &mut Cx<State>| {
        let dark = cx.system_dark();
        let item = |id: &'static str| {
            el().key(id).size(100., 30.).focusable(true).on_key(
                move |(_, log): &mut State, _, tx| {
                    log.push_str(id);
                    tx.live_only();
                    true
                },
            )
        };
        let lamp =
            item("l").on_press(move |(_, log): &mut State| log.push(if dark { '+' } else { '-' }));
        let group = col()
            .key(if dark && *reparent { "new" } else { "old" })
            .size(100., 30.)
            .child(lamp);
        let peer = item("p").on_press(|(_, log): &mut State| log.push('!'));
        let root = col().size(100., 90.).child(item("w"));
        if dark {
            root.children([peer, group])
        } else {
            root.children([group, peer])
        }
    };
    for (queue, reparent, expected) in [
        ("dpk", false, "-l"),
        ("dkp", false, "l+"),
        ("kdpk", false, "w+l"),
        ("kdpk", true, "w?"),
        ("dkfp", true, "p"),
    ] {
        let mut rt = Runtime::new(
            (reparent, String::new()),
            view,
            (100., 90.),
            Env::new(false, 1.),
        );
        rt.frame(0.);
        rt.key(Key::Tab.into());
        rt.frame(0.);
        rt.on_key = Some(|(_, log), _, _| {
            log.push('?');
            true
        });
        rt.set_system_dark(true);
        for action in queue.chars() {
            match action {
                'd' => rt.pointer_down(50., 45.),
                'p' => rt.pointer_up(50., 45.),
                'k' => rt.key(Key::Right.into()),
                'f' => {
                    rt.frame(0.);
                }
                _ => unreachable!(),
            }
        }
        rt.frame(0.);
        assert_eq!(rt.state.1, expected, "{queue}, reparent={reparent}");
    }
}

#[test]
fn chain_steps_skip_the_view_only_if_both_steps_are_live_only() {
    let view = |count: &usize, _: &mut Cx<usize>| el().key(format!("count:{count}")).size(40., 40.);
    let mut rt = Runtime::new(0, view, (40., 40.), Env::default());
    rt.on_key = Some(|count, event, tx| {
        *count += 1;
        if event.key != Key::Left {
            tx.live_only();
            tx.local_only();
        }
        let local = tx.chain_step(|tx| {
            assert!(!tx.stays_local());
            match event.key {
                Key::Up | Key::Left => tx.live_only(),
                Key::Down => tx.local_only(),
                _ => (),
            }
            tx.stays_local()
        });
        assert_eq!(local, event.key != Key::Enter);
        assert_eq!(tx.stays_local(), matches!(event.key, Key::Up | Key::Down));
        true
    });
    rt.frame(0.);
    for (key, shown) in [
        (Key::Up, 0),
        (Key::Down, 2),
        (Key::Enter, 3),
        (Key::Left, 4),
    ] {
        rt.key(key.into());
        rt.frame(0.);
        assert!(rt.find(&format!("count:{shown}")).is_some());
    }
}

#[test]
fn focus_requests_wait_for_the_new_view_and_keep_the_current_route() {
    let view = |log: &String, _: &mut Cx<String>| {
        let source = el()
            .key("source")
            .size(120., 30.)
            .focusable(true)
            .on_key_preview(|log: &mut String, _, tx| {
                log.push('p');
                tx.focus("source", true);
                false
            })
            .on_key(|log: &mut String, _, tx| {
                log.push('k');
                tx.chain_step(|t| t.focus(String::from("added"), false));
                tx.blur();
                false
            });
        let mut panel = col().size(120., 60.).child(source);
        if !log.is_empty() {
            panel = panel.child(el().key("added").size(120., 30.).focusable(true).on_key(
                |log: &mut String, _, tx| {
                    assert_eq!(tx.focused(), Some("added"));
                    assert!(!tx.focus_visible());
                    log.push('n');
                    true
                },
            ));
        }
        panel
    };
    let mut rt = Runtime::new(String::new(), view, (120., 60.), Env::default());
    rt.on_key = Some(|log, e, tx| {
        if e.key == Key::Tab {
            return false;
        }
        assert_eq!(tx.focused(), Some("source"));
        assert!(tx.focus_visible());
        log.push('a');
        tx.live_only();
        true
    });
    rt.frame(0.);
    for key in [Key::Tab, Key::Enter, Key::Down] {
        rt.key(key.into());
    }
    rt.frame(0.);
    assert_eq!(rt.state, "pkan");
}

#[test]
fn a_missing_last_request_keeps_navigation_and_blur_clears_focus() {
    let view = |_: &String, _: &mut Cx<String>| {
        col()
            .size(120., 90.)
            .on_key_preview(|log: &mut String, e, tx| {
                log.push_str(tx.focused().unwrap());
                log.push(if tx.focus_visible() { '+' } else { '.' });
                match e.key {
                    Key::Tab => {
                        tx.focus("c", false);
                        tx.focus("missing", false);
                        return false;
                    }
                    Key::Enter => {
                        tx.focus("c", true);
                        tx.focus("c", false);
                    }
                    Key::Escape => tx.blur(),
                    _ => unreachable!(),
                }
                true
            })
            .children(["a", "b", "c"].map(|id| el().key(id).size(120., 30.).focusable(true)))
    };
    let mut rt = Runtime::new(String::new(), view, (120., 90.), Env::default());
    rt.on_key = Some(|log, _, tx| {
        assert_eq!(tx.focused(), None);
        log.push('-');
        true
    });
    rt.click("a");
    for key in [Key::Tab, Key::Enter, Key::Escape, Key::Enter] {
        rt.key(key.into());
    }
    rt.frame(0.);
    assert_eq!(rt.state, "a.b+c.-");
}

#[test]
fn scoped_focus_picks_the_first_sized_target_under_the_named_anchor() {
    let view = |_: &String, _: &mut Cx<String>| {
        let bank = |name, id| {
            col()
                .key(name)
                .size(120., 40.)
                .focus_group()
                .on_key(|log: &mut String, e, tx| {
                    if e.key != Key::Right {
                        return false;
                    }
                    log.push_str(tx.focused().unwrap());
                    true
                })
                .child(
                    col()
                        .key("slot")
                        .size(120., 40.)
                        .child(el().key("zero").size(0., 10.).focusable(true))
                        .child(el().key("empty").focusable(true))
                        .child(el().key(id).size(100., 30.).focusable(true)),
                )
        };
        col()
            .size(120., 80.)
            .children([bank("west", "w"), bank("east", "e")])
    };
    let mut rt = Runtime::new(String::new(), view, (120., 80.), Env::default());
    rt.on_key = Some(|_, _, tx| {
        tx.focus_in("east", "slot", true);
        false
    });
    rt.frame(0.);
    for key in [Key::Enter, Key::Right, Key::Tab, Key::Right] {
        rt.key(key.into());
    }
    rt.frame(0.);
    assert_eq!(rt.state, "ew");
}

#[test]
fn queued_focus_requests_and_pointer_hits_keep_their_own_targets() {
    type State = (char, String);
    let view = |(change, _): &State, cx: &mut Cx<State>| {
        let height = if cx.system_dark() && *change == 'z' {
            0.
        } else {
            30.
        };
        let enabled = !cx.system_dark() || *change != 'i';
        let item = |id| el().key(id).size(100., height).focusable(enabled);
        let b = item("b").on_press(|(_, log): &mut State| log.push('!'));
        let rack = col()
            .size(120., 90.)
            .on_key_preview(|(_, log): &mut State, event, _| {
                if matches!(&event.key, Key::Text(k) if k == "x") {
                    log.push(':');
                }
                false
            })
            .child(item("a"));
        let rack = match (cx.system_dark(), change) {
            (true, '0') => rack.child(b.h(0.)),
            (true, 'd') => rack.child(b.focusable(false)),
            (true, '-' | 'r') => rack,
            _ => rack.child(b),
        };
        rack.child(item("c").on_press(|(_, log): &mut State| log.push('?')))
    };
    // A colon marks a live route. A detached hit still reports its key to the app.
    for (change, queue, expected) in [
        ('=', "rdp", "a.!:c+"),
        ('=', "rxdp", "a.:c+!:b."),
        ('=', "bdp", "a.!-."),
        ('=', "drfp", "b.!:c+"),
        ('-', "kdp", "a.b."),
        ('-', "kdxt", "a.b.:a+"),
        ('-', "kdrp", "a.b.:c+"),
        ('-', "kdpod", "a.:c."),
        // The first key after an exit still sees b. Idle frames advance the
        // exit; a disabled b on either side of z can still pass focus to c.
        ('-', "kdmmzw", "a.b.?:c."),
        ('-', "kdmmmzw", "a.b.-.-."),
        ('-', "kdszw", "a.b.-.-."),
        ('d', "kdszw", "a.b.?:c."),
        ('i', "kdszw", "-.b.?:c."),
        ('r', "kdszw", "a.b.?:c."),
        ('-', "dkszw", "c.c+?:c+"),
        ('0', "kdp", "a.!-."),
        ('0', "kdrp", "a.b.!:c+"),
        ('0', "kdt", "a.:c+"),
        ('z', "kdt", "-.b.b+"),
        ('d', "kdp", "a.!:c."),
        ('d', "kdt", "a.:c+"),
    ] {
        let mut rt = Runtime::new(
            (change, String::new()),
            view,
            (120., 90.),
            Env::new(false, 1.),
        );
        rt.frame(0.);
        rt.key(Key::Tab.into());
        rt.frame(0.);
        rt.on_key = Some(|(change, log), event, tx| {
            log.push_str(tx.focused().unwrap_or("-"));
            log.push(if tx.focus_visible() { '+' } else { '.' });
            match event.key {
                Key::Enter => tx.focus("c", true),
                Key::Escape => tx.blur(),
                Key::Text(ref s) if s == "z" => {
                    match *change {
                        'i' => *change = '-', // Re-enable the row without b.
                        'r' => *change = 'd', // Bring b back disabled.
                        _ => (),
                    }
                    return true;
                }
                _ => (),
            }
            tx.live_only();
            true
        });
        rt.set_system_dark(true);
        for event in queue.chars().chain(['x']) {
            match event {
                'r' => rt.key(Key::Enter.into()),
                'b' => rt.key(Key::Escape.into()),
                'k' => rt.key(Key::Right.into()),
                't' => rt.key(Key::Tab.into()),
                'x' => rt.key(Key::Text("x".into()).into()),
                'z' => rt.key(Key::Text("z".into()).into()),
                'w' => rt.key(Key::Text(" ".into()).into()),
                'd' => rt.pointer_down(50., 45.),
                'p' => rt.pointer_up(50., 45.),
                'o' => {
                    rt.pointer_down(110., 45.);
                    rt.pointer_up(110., 45.);
                }
                'f' | 'm' | 's' => {
                    rt.frame(match event {
                        'm' => 0.1,
                        's' => 1.,
                        _ => 0.,
                    });
                }
                _ => unreachable!(),
            }
        }
        rt.frame(0.);
        assert_eq!(rt.state.1, expected, "change={change}, queue={queue}");
    }
}

#[test]
fn unkeyed_focus_stays_at_the_same_slot_under_a_moving_parent() {
    let view = |_: &String, cx: &mut Cx<String>| {
        let button = |name| {
            el().size(100., 30.)
                .focusable(true)
                .on_press(move |s: &mut String| s.push(name))
        };
        let panel = |key, first, second| {
            col()
                .key(key)
                .size(100., 90.)
                .child(el().size(100., 30.))
                .child(button(first))
                .child(button(second))
        };
        let root = col()
            .size(100., 210.)
            .on_key_preview(|s: &mut String, _, tx| {
                s.push_str(tx.focused().unwrap());
                false
            });
        let peer = panel("peer", 'c', 'd');
        if cx.system_dark() {
            root.child(el().size(100., 30.))
                .child(peer)
                .child(panel("tray", 'b', 'a'))
        } else {
            root.child(panel("tray", 'a', 'b')).child(peer)
        }
    };
    let mut rt = Runtime::new(String::new(), view, (100., 210.), Env::new(false, 1.));
    rt.frame(0.);
    rt.pointer_down(40., 45.);
    rt.set_system_dark(true);
    rt.key(Key::Right.into());
    rt.pointer_up(40., 45.);
    rt.key(Key::Text(" ".into()).into());
    rt.key(Key::Tab.into());
    rt.key(Key::Text(" ".into()).into());
    rt.frame(0.);
    assert_eq!(rt.state, "#1b#1b#1#2a");
}

#[test]
fn unkeyed_key_handlers_follow_the_rebuilt_slot_and_cancel_cross_panel_repeats() {
    let view = |log: &String, _: &mut Cx<String>| {
        let panel = |key, name| {
            col()
                .key(key)
                .size(100., 60.)
                .child(el().size(100., 30.))
                .child(el().size(100., 30.).focusable(true).on_key(
                    move |log: &mut String, event, tx| {
                        assert!(tx.key_on_focused());
                        assert_eq!(tx.focused(), Some("#1"));
                        log.push(name);
                        if event.key == Key::Enter {
                            tx.focus("peer", false);
                        }
                        true
                    },
                ))
        };
        let root = col().size(100., 120.);
        let peer = panel("peer", 'c');
        if log.is_empty() {
            root.child(panel("tray", 'a')).child(peer)
        } else {
            root.child(peer).child(panel("tray", 'b'))
        }
    };
    let mut rt = Runtime::new(String::new(), view, (100., 120.), Env::default());
    rt.frame(0.);
    rt.key(Key::Tab.into());
    rt.key(Key::Down.into());
    rt.key(Key::Enter.into());
    rt.repeat_key(Key::Enter.into());
    rt.key(Key::Down.into());
    rt.frame(0.);
    assert_eq!(rt.state, "abc");
}

#[test]
fn lost_positional_focus_can_pass_to_a_newly_focusable_sibling_or_parent() {
    type State = (bool, String);
    let view = |(sibling, _): &State, cx: &mut Cx<State>| {
        let changed = cx.system_dark();
        let button = |name, active| {
            el().size(100., 30.)
                .focusable(active)
                .on_press(move |s: &mut State| s.1.push(name))
        };
        let panel = col()
            .key("panel")
            .size(100., 60.)
            .focusable(changed)
            .on_press(|s: &mut State| s.1.push('p'))
            .child(button('a', !changed))
            .child(button('b', changed && *sibling));
        col()
            .size(100., 90.)
            .child(panel)
            .child(button('c', true).key("tail"))
    };
    for (sibling, expected) in [(true, "b"), (false, "p")] {
        let mut rt = Runtime::new(
            (sibling, String::new()),
            view,
            (100., 90.),
            Env::new(false, 1.),
        );
        rt.frame(0.);
        rt.key(Key::Tab.into());
        rt.frame(0.);
        rt.set_system_dark(true);
        rt.key(Key::Text(" ".into()).into());
        rt.frame(0.);
        assert_eq!(rt.state.1, expected);
    }
}

#[test]
fn keyboard_rescue_uses_returning_paths_not_a_saved_selection() {
    for (reduced, idle, panel, expected) in [
        (false, 0.194, "a", "r0r1"),
        (false, 0.195, "a", ""),
        (true, 0.071, "a", "r0r1"),
        (true, 0.072, "a", ""),
        (false, 0., "other", ""),
    ] {
        let mut rt = Runtime::new(
            ('a', String::new(), panel),
            |&(page, _, back), _| {
                let group = match page {
                    'r' => back,
                    'a' => "a",
                    'b' => "b",
                    _ => "c",
                };
                col().size(100., 100.).child(
                    col()
                        .key(group)
                        .size(100., 100.)
                        .focus_group()
                        .children((0..2).map(|i| {
                            el().key(format!("row{i}"))
                                .size(80., 40.)
                                .focusable(true)
                                .on_press(move |s: &mut (char, String, &str)| {
                                    s.1.push_str(&format!("{page}{i}"));
                                })
                        })),
                )
            },
            (100., 100.),
            Env::default(),
        );
        rt.on_key = Some(|s, e, _| {
            let Key::Text(k) = &e.key else { return false };
            if k == " " {
                return false;
            }
            s.0 = k.chars().next().unwrap();
            true
        });
        rt.set_system_reduced_motion(reduced);
        rt.frame(0.);
        for key in [Key::Tab, Key::Down] {
            rt.key(key.into());
            rt.frame(0.);
        }
        for page in ["b", "c"] {
            rt.key(Key::Text(page.into()).into());
            rt.frame(0.05);
            rt.key(Key::Tab.into());
            rt.frame(0.);
        }
        rt.frame(idle);
        let space = Key::Text(" ".into());
        for key in [Key::Text("r".into()), space.clone(), Key::Down, space] {
            rt.key(key.into());
            rt.frame(0.);
        }
        assert_eq!(rt.state.1, expected);
    }
}

#[test]
fn returning_panels_do_not_redirect_space_to_a_replacement_or_sibling() {
    type State = (usize, String, [&'static str; 6]);
    for (pages, initial_press, expected) in [
        (["Bc", "Cb", "Ac", "Ba", "Bc", "Ba"], true, "Ba"),
        (["Aa", "Cb", "Ba", "Bc/Ac", "Aa", "Ac/Bc"], true, "BcAc"),
        // Two panels return together. Tab must not skip B for E.
        (["E0/B0", "D0", "B0", "E0", "A0", "B0/E0"], false, "B0"),
    ] {
        let mut rt = Runtime::new(
            (0usize, String::new(), pages),
            |s, _| {
                col()
                    .key("root")
                    .size(160., 200.)
                    .children(s.2[s.0].split('/').map(|id| {
                        col().key(&id[..1]).size(130., 75.).focus_group().child(
                            el().key(id)
                                .size(110., 18.)
                                .focusable(true)
                                .on_press(move |s: &mut State| s.1.push_str(id)),
                        )
                    }))
            },
            (160., 200.),
            Env::default(),
        );
        rt.on_key = Some(|s, e, _| {
            if matches!(&e.key, Key::Text(k) if k == "n") {
                s.0 += 1;
                return true;
            }
            false
        });
        rt.set_system_reduced_motion(true);
        rt.frame(0.);
        for i in 1..pages.len() {
            rt.key(Key::Text("n".into()).into());
            rt.frame(0.005);
            if i + 1 < pages.len() {
                rt.key(Key::Tab.into());
                rt.frame(0.);
            }
        }
        if initial_press {
            rt.key(Key::Text(" ".into()).into());
            rt.frame(0.);
        }
        for k in [Key::Tab, Key::Text(" ".into())] {
            rt.key(k.into());
            rt.frame(0.);
        }
        assert_eq!(rt.state.1, expected);
    }
}

#[test]
fn keyboard_focus_can_pass_to_a_returning_row_until_its_exit_finishes() {
    for (reduced, delay, expected) in [
        (false, 0.121, "a0a1"),
        (false, 1.2, "-a0"),
        (true, 0.171, "a0a1"),
        (true, 0.172, "-a0"),
    ] {
        let mut rt = Runtime::new(
            String::new(),
            |_, cx| {
                let page = if cx.system_dark() { 'b' } else { 'a' };
                col().size(80., 100.).children((0..2).map(|i| {
                    el().key(format!("{page}{i}"))
                        .size(80., 40.)
                        .focusable(true)
                }))
            },
            (80., 100.),
            Env::new(false, 1.),
        );
        rt.on_key = Some(|log, event, tx| {
            if event.key == Key::Tab {
                return false;
            }
            log.push_str(tx.focused().unwrap_or("-"));
            true
        });
        rt.set_system_reduced_motion(reduced);
        rt.frame(0.);
        rt.set_system_dark(true);
        rt.frame(0.);
        rt.key(Key::Tab.into());
        rt.frame(delay);
        rt.set_system_dark(false);
        rt.frame(0.);
        rt.key(Key::Text("x".into()).into());
        rt.key(Key::Tab.into());
        rt.key(Key::Text("x".into()).into());
        rt.frame(0.);
        assert_eq!(rt.state, expected);
    }
}

#[test]
fn lost_keyed_focus_can_pass_to_an_enabled_sibling_but_not_a_new_one() {
    type State = (bool, Vec<&'static str>);
    let view = |(present, pressed): &State, _: &mut Cx<State>| {
        let button = |id: &'static str, enabled| {
            let item = el().key(id).size(100., 30.);
            if enabled {
                item.focusable(true)
                    .on_press(move |s: &mut State| s.1.push(id))
            } else {
                item
            }
        };
        let ready = !pressed.is_empty();
        let mut panel = col()
            .key("panel")
            .size(100., 60.)
            .child(button("current", !ready));
        if *present || ready {
            panel = panel.child(button("next", ready));
        }
        col()
            .size(100., 90.)
            .child(panel)
            .child(button("tail", true))
    };
    for (present, expected) in [(false, "tail"), (true, "next")] {
        let mut rt = Runtime::new((present, vec![]), view, (100., 90.), Env::default());
        rt.frame(0.);
        rt.key(Key::Tab.into());
        rt.key(Key::Text(" ".into()).into());
        rt.key(Key::Text(" ".into()).into());
        rt.frame(0.);
        assert_eq!(rt.state.1, ["current", expected]);
    }
}

#[test]
fn positional_focus_and_literal_keys_do_not_share_activation_repeats() {
    let view = |_: &String, _: &mut Cx<String>| {
        let item = |name: char| {
            el().size(100., 30.)
                .focusable(true)
                .on_key_preview(move |s: &mut String, _, tx| {
                    assert_eq!(tx.focused(), Some("#1"));
                    assert!(tx.key_on_focused());
                    s.push(if tx.key_repeat() {
                        name.to_ascii_uppercase()
                    } else {
                        name
                    });
                    false
                })
        };
        col()
            .size(100., 120.)
            .child(el().size(100., 30.))
            .child(item('a'))
            .child(item('b').key("#1"))
    };
    let mut rt = Runtime::new(String::new(), view, (100., 120.), Env::default());
    rt.on_key = Some(|_, event, tx| {
        if event.key == Key::Enter && !tx.key_repeat() {
            tx.focus("#1", true);
        }
        false
    });
    rt.frame(0.);
    rt.key(Key::Tab.into());
    rt.key(Key::Enter.into());
    rt.repeat_key(Key::Enter.into());
    rt.key(Key::Enter.into());
    rt.repeat_key(Key::Enter.into());
    rt.frame(0.);
    assert_eq!(rt.state, "abB");
    assert_eq!(rt.find("#1"), Some((50., 75.)));
    rt.click("#1");
    rt.key(Key::Right.into());
    rt.frame(0.);
    assert_eq!(rt.state, "abBb");
}

#[test]
fn a_missing_literal_parent_does_not_anchor_tab_at_an_unkeyed_peer() {
    let view = |_: &String, cx: &mut Cx<String>| {
        let panel = |name| {
            col().size(100., 30.).child(
                el().size(100., 30.)
                    .focusable(true)
                    .on_press(move |s: &mut String| s.push(name)),
            )
        };
        col()
            .size(100., 90.)
            .child(panel('a').key(if cx.system_dark() { "new" } else { "#1" }))
            .child(panel('b'))
            .child(panel('c'))
    };
    let mut rt = Runtime::new(String::new(), view, (100., 90.), Env::new(false, 1.));
    rt.frame(0.);
    rt.set_system_dark(true);
    rt.key(Key::Right.into());
    rt.pointer_down(40., 15.);
    rt.key(Key::Tab.into());
    rt.key(Key::Text(" ".into()).into());
    rt.frame(0.);
    assert_eq!(rt.state, "a");
    assert_eq!(rt.find("#1"), None);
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
fn a_press_only_child_skips_plain_focusable_ancestors() {
    type State = (bool, String);
    let view = |(listen, _): &State, _: &mut Cx<State>| {
        let mut parent = col()
            .key("parent")
            .size(100., 40.)
            .focusable(true)
            .on_press(|s: &mut State| s.1.push('P'));
        if *listen {
            parent = parent.on_key(|_: &mut State, _, _| false);
        }
        col().size(100., 120.).children([
            el().key("header").size(100., 40.).focusable(true),
            parent.child(el().size(100., 40.).on_press(|s: &mut State| s.1.push('C'))),
            el().key("tail").size(100., 40.).focusable(true),
        ])
    };
    for (listen, expected) in [(false, "-Cheader"), (true, "parentCtail")] {
        for prior in [false, true] {
            let mut rt = Runtime::new((listen, String::new()), view, (100., 120.), Env::default());
            rt.on_key = Some(|s, e, tx| {
                if matches!(e.key, Key::Text(_)) {
                    s.1.push_str(tx.focused().unwrap_or("-"));
                }
                false
            });
            rt.frame(0.);
            if prior {
                rt.key(Key::Tab.into());
                rt.frame(0.);
            }
            rt.pointer_down(50., 60.);
            rt.key(Key::Text("x".into()).into());
            rt.frame(0.);
            rt.pointer_up(50., 60.);
            rt.key(Key::Tab.into());
            rt.key(Key::Text("x".into()).into());
            rt.frame(0.);
            assert_eq!(rt.state.1, expected, "listen={listen}, prior={prior}");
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
fn navigation_enters_a_focused_group_unless_it_belongs_to_an_outer_group() {
    let view = |(outer, _): &(bool, String), _: &mut Cx<(bool, String)>| {
        let item = |id: &'static str| {
            el().key(id)
                .size(100., 20.)
                .focusable(true)
                .on_press(move |(_, log): &mut (bool, String)| log.push_str(id))
        };
        let group = col()
            .key("panel")
            .size(120., 100.)
            .focusable(true)
            .focus_group()
            .children([
                item("hidden").h(0.),
                col().size(100., 20.).focus_group().child(item("nested")),
                item("first"),
                item("last"),
            ]);
        let root = col().size(120., 140.).children([group, item("peer")]);
        if *outer { root.focus_group() } else { root }
    };
    for (outer, key, expected) in [
        (false, Key::Right, "first"),
        (false, Key::Down, "first"),
        (false, Key::Home, "first"),
        (false, Key::Left, "last"),
        (false, Key::Up, "last"),
        (false, Key::End, "last"),
        (true, Key::Right, "peer"),
    ] {
        let mut rt = Runtime::new((outer, String::new()), view, (120., 140.), Env::default());
        rt.frame(0.);
        rt.key(Key::Tab.into());
        rt.key(key.into());
        rt.key(Key::Text(" ".into()).into());
        rt.frame(0.);
        assert_eq!(rt.state.1, expected);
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
