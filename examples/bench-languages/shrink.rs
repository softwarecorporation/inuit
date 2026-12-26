use inuit_core::{Kind, Screen, read_view_ir, scratch::Scratch, tree::Size};
use inuit_text::{Face, SingleFace};
use std::hint::black_box;

// A toolbar: two capped panes, a flexible strip, a fixed action and a
// collapsed pane. At 232 points the first two freeze on successive passes.
const IR: &[u8] = include_bytes!("shrink.ir");
const CHILDREN: usize = 5;
const BOXES: usize = CHILDREN + 2;
type Frame = [[u32; 4]; BOXES];
type View = [f32; 3 + CHILDREN];
type Shares = [[usize; 3]; CHILDREN];

unsafe extern "C" {
    fn zig_shrink(
        view: &View,
        shares: &mut Shares,
        count: usize,
        out: &mut Frame,
        remainder: &mut usize,
    );
    fn in_shrink(
        view: &View,
        shares: &mut Shares,
        count: usize,
        out: &mut Frame,
        remainder: &mut usize,
    );
}

fn supported(screen: &Screen<'_>, arena: &mut [u8]) -> Result<(), &'static str> {
    let [_, row, children @ ..] = screen.nodes else {
        return Err("missing row");
    };
    if row.style.wrap
        || children
            .iter()
            .any(|n| n.kind != Kind::Stack || !n.children().is_empty())
    {
        return Err("text, wrapping and nested reflow are unsupported");
    }
    // run.sh pins the file. Also reject changes to the bound nodes before
    // packing discards styles that these two ports do not implement.
    let frozen = read_view_ir(IR, None, screen.scale, &mut Scratch::new(arena)).unwrap();
    if screen.nodes != frozen.nodes {
        return Err("expected the frozen shrink.ir toolbar");
    }
    Ok(())
}

fn place(
    lang: usize,
    screen: &Screen<'_>,
    width: f32,
    face: &Face<'_>,
    arena: &mut [u8],
    out: &mut Frame,
) -> usize {
    let height = 36. * screen.scale;
    if lang == 0 {
        let mut scratch = Scratch::new(arena);
        let placed =
            inuit_layout::layout(screen, width, height, &mut SingleFace(face), &mut scratch)
                .unwrap();
        assert_eq!(placed.nodes.len(), BOXES);
        for (node, dst) in placed.nodes.iter().zip(out) {
            let r = node.rect;
            *dst = [r.x, r.y, r.w, r.h].map(f32::to_bits);
        }
        return scratch.used();
    }
    let mut view = [0.; 3 + CHILDREN];
    view[..3].copy_from_slice(&[width, height, screen.nodes[1].spacing]);
    let mut shares: Shares = std::array::from_fn(|i| {
        let s = &screen.nodes[i + 2].style;
        let (Size::Points(w), Size::Points(h)) = (s.width, s.height) else {
            unreachable!()
        };
        view[3 + i] = h;
        let w = w.min(s.max_width).max(s.min_width);
        let factor = if s.min_width < w { s.flex_shrink } else { 0. };
        [w, s.min_width, factor].map(|v| v.to_bits() as usize)
    });
    let solve = if lang == 1 { zig_shrink } else { in_shrink };
    // Both ports mutate CHILDREN triples and write the screen, row and every child.
    unsafe { solve(&view, &mut shares, CHILDREN, out, &mut 0) };
    0
}

pub fn measure(rounds: usize, cycles: usize) -> String {
    let face = Face::new(include_bytes!("../fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let mut memory = vec![0; 64 << 10];
    let mut binding = Scratch::new(&mut memory);
    let screens = [1., 1.25, 1.5].map(|scale| read_view_ir(IR, None, scale, &mut binding).unwrap());
    let mut arena = vec![0; 32 << 10];
    for screen in &screens {
        assert!(screen.warnings.is_empty(), "{:?}", screen.warnings);
        supported(screen, &mut arena).expect("unsupported shrinking layout");
    }
    for wrap in [false, true] {
        let mut nodes = screens[0].nodes.to_vec();
        if wrap {
            nodes[1].style.wrap = true;
        } else {
            nodes[2].kind = Kind::Text;
            nodes[2].text = "two words";
        }
        let reason = supported(
            &Screen {
                nodes: &nodes,
                ..screens[0]
            },
            &mut arena,
        )
        .expect_err("accepted reflow");
        println!(
            "shrink {}: rejected ({reason})",
            if wrap { "wrap" } else { "label" }
        );
    }
    // Exact fit, proportional shrink, one and two freezes, all floors, gaps only, zero.
    let widths = [272., 267.5, 246.25, 232., 160., 20., 0.];
    let mut used = 0;
    for screen in &screens {
        for width in widths {
            let mut expected = [[u32::MAX; 4]; BOXES];
            let pixels = width * screen.scale;
            used = used.max(place(0, screen, pixels, &face, &mut arena, &mut expected));
            assert!(
                expected
                    .iter()
                    .flatten()
                    .all(|&v| f32::from_bits(v).is_finite())
            );
            let sizes = expected[2..]
                .iter()
                .map(|r| f32::from_bits(r[2]))
                .collect::<Vec<_>>();
            if width == 232. {
                assert_eq!(sizes, [95., 40., 65., 12., 0.].map(|v| v * screen.scale));
            }
            for lang in 1..3 {
                let mut actual = [[u32::MAX; 4]; BOXES];
                place(lang, screen, pixels, &face, &mut arena, &mut actual);
                for i in 0..BOXES {
                    assert_eq!(
                        actual[i],
                        expected[i],
                        "shrink {} scale={} width={width} box={i}",
                        super::LANGS[lang],
                        screen.scale
                    );
                }
            }
            println!(
                "shrink scale={} width={width} widths={sizes:?} differences=0",
                screen.scale
            );
        }
    }
    let frames = screens.len() * widths.len() * cycles;
    println!(
        "shrink scratch bytes: Rust max end-of-layout={used}, binding used={} (untimed)",
        binding.used()
    );
    println!(
        "shrink capacities bytes: Rust arena={}, binding={}, Zig/Inauguration view={} shares={} remainder={}, output/frame={} frames={frames}",
        arena.len(),
        binding.used() + binding.remaining(),
        size_of::<View>(),
        size_of::<Shares>(),
        size_of::<usize>(),
        size_of::<Frame>()
    );
    super::checked(
        rounds,
        &format!("Shrinking row × {frames}"),
        frames * BOXES * 4,
        u32::MAX,
        |lang, out| {
            let mut frames = out
                .as_chunks_mut::<4>()
                .0
                .as_chunks_mut::<BOXES>()
                .0
                .iter_mut();
            for _ in 0..cycles {
                for screen in &screens {
                    for width in widths {
                        place(
                            lang,
                            black_box(screen),
                            width * screen.scale,
                            &face,
                            &mut arena,
                            frames.next().unwrap(),
                        );
                    }
                }
            }
        },
    )
}
