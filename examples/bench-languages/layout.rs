use inuit_core::{
    Kind, Screen,
    scratch::Scratch,
    tree::{Align, Axis},
};
use inuit_text::{Face, SingleFace, TextMeasurer};
use std::ffi::c_void;

const NODES: usize = 37;
const TEXT_BYTES: usize = 32 << 10;

struct Measure<'a> {
    screen: &'a Screen<'a>,
    face: &'a Face<'a>,
    memory: &'a mut [u8],
}

// invoke_native2 carries the node and room in one word, and returns two f32s.
unsafe extern "C" fn measure(ctx: *mut c_void, request: u64) -> u64 {
    let ctx = unsafe { &mut *ctx.cast::<Measure<'_>>() };
    let node = &ctx.screen.nodes[(request >> 32) as usize];
    let style = &node.style;
    let room = f32::from_bits(request as u32);
    let mut face = SingleFace(ctx.face);
    let scratch = &mut Scratch::new(ctx.memory);
    let text = if style.line_height.is_some() || style.line_clamp != 0 {
        face.measure_styled(node.text, style, room, scratch)
    } else {
        face.measure(
            node.text,
            style.font_size,
            style.font_weight,
            style.family,
            room,
            scratch,
        )
    }
    .expect("companion text scratch");
    u64::from(text.width.to_bits()) | (u64::from(text.height.to_bits()) << 32)
}

unsafe extern "C" {
    fn zig_layout(
        nodes: *const [u32; 8],
        count: usize,
        ctx: *mut c_void,
        callback: unsafe extern "C" fn(*mut c_void, u64) -> u64,
        out: *mut [u32; 4],
    );
    fn in_layout(
        nodes: *const [u32; 8],
        count: usize,
        ctx: *mut c_void,
        callback: unsafe extern "C" fn(*mut c_void, u64) -> u64,
        out: *mut [u32; 4],
    );
}

pub fn run(lang: usize, screen: &Screen<'_>, face: &Face<'_>, out: &mut [[u32; 4]]) {
    assert_eq!(screen.nodes.len(), NODES);
    assert_eq!(out.len(), NODES);
    assert_eq!(screen.nodes[0].children().len(), 1);
    let nodes: [[u32; 8]; NODES] = std::array::from_fn(|i| {
        let n = &screen.nodes[i];
        let children = n.children();
        assert!(children.end as usize <= NODES);
        let p = n.style.padding;
        let flags = u32::from(n.axis == Axis::Row)
            | (u32::from(n.kind == Kind::Text) << 1)
            | (u32::from(n.kind == Kind::Spacer) << 2)
            | (u32::from(n.align == Align::Stretch) << 3)
            | (u32::from(n.align == Align::Center) << 4);
        [
            children.start,
            children.end,
            flags,
            n.spacing.to_bits(),
            p.left.to_bits(),
            p.top.to_bits(),
            p.right.to_bits(),
            p.bottom.to_bits(),
        ]
    });
    let mut ctx = Measure {
        screen,
        face,
        memory: &mut [0; TEXT_BYTES],
    };
    let solve = match lang {
        1 => zig_layout,
        2 => in_layout,
        _ => unreachable!(),
    };
    // All child ranges are bounded above. The synchronous callback borrows
    // ctx exclusively and the result holds no pointers into its scratch.
    unsafe {
        solve(
            nodes.as_ptr(),
            NODES,
            (&raw mut ctx).cast(),
            measure,
            out.as_mut_ptr(),
        )
    }
}

pub fn reference<'a>(
    screen: &Screen<'_>,
    face: &Face<'_>,
    (width, height): (f32, f32),
    memory: &'a mut [u8],
    frame: &mut [[u32; 4]],
) -> inuit_layout::Layout<'a> {
    let layout = inuit_layout::layout(
        screen,
        width,
        height,
        &mut SingleFace(face),
        &mut Scratch::new(memory),
    )
    .unwrap();
    assert_eq!(layout.nodes.len(), frame.len());
    for (node, dest) in layout.nodes.iter().zip(frame) {
        let r = node.rect;
        *dest = [r.x, r.y, r.w, r.h].map(f32::to_bits);
    }
    layout
}

// Only Rust redistributes a row deficit. Inspect its final line counts before
// timing: even three equal rectangles need not prove single-line text.
fn supported(layout: &inuit_layout::Layout<'_>) -> Result<(), &'static str> {
    if (layout.width, layout.height) != (780., 1688.) {
        return Err("expected the 780 × 1688 viewport");
    }
    if layout
        .nodes
        .iter()
        .any(|n| n.text.is_some_and(|t| t.lines > 1))
    {
        return Err("wrapped text");
    }
    Ok(())
}

// Untimed checks use the same input and output boundary as the timed calls.
pub fn check(screen: &Screen<'_>, face: &Face<'_>, viewport: (f32, f32), memory: &mut [u8]) {
    assert!(
        screen.nodes.len() == NODES && screen.scale == 2.,
        "unsupported layout: expected 37 companion nodes at scale 2"
    );
    let arena = memory.len();
    println!(
        "layout capacities (bytes): Rust arena={arena}, Zig/Inauguration packed nodes={} text scratch={TEXT_BYTES}, output/frame={}",
        size_of::<[[u32; 8]; NODES]>(),
        size_of::<[[u32; 4]; NODES]>()
    );
    let mut baseline = [[u32::MAX; 4]; NODES];
    for case in [
        "fixture",
        "padding+gap",
        "label+font",
        "hut+69",
        "hut+70",
        "640x1200",
    ] {
        let mut nodes = screen.nodes.to_vec();
        let mut rows = nodes
            .iter_mut()
            .filter(|n| n.axis == Axis::Row && n.children().len() == 3);
        if case == "padding+gap" {
            let row = rows.next().unwrap();
            // Otherwise the original gap-3 class overrides spacing in Rust.
            row.classes = &[];
            row.spacing += 3.25;
            let p = &mut row.style.padding;
            p.left += 7.5;
            p.right += 2.25;
            p.top += 1.5;
            p.bottom += 5.75;
        } else if case == "label+font" {
            let label = rows.next_back().unwrap().children().start as usize;
            nodes[label].text = "West ridge";
            nodes[label].style.font_size += 3.;
        } else if matches!(case, "hut+69" | "hut+70") {
            let row = rows
                .find(|n| {
                    screen.nodes[n.children().start as usize].text == "Where is the next hut?"
                })
                .unwrap();
            let extra = if case == "hut+69" { 69. } else { 70. };
            row.style.padding.left += extra;
            row.style.padding.right += extra;
        }
        let variant = Screen {
            nodes: &nodes,
            ..*screen
        };
        let mut expected = [[u32::MAX; 4]; NODES];
        let size = if case == "640x1200" {
            (640., 1200.)
        } else {
            viewport
        };
        let layout = reference(&variant, face, size, memory, &mut expected);
        let status = supported(&layout);
        if case == "hut+70" || case == "640x1200" {
            let reason = status.expect_err("unsupported layout accepted");
            println!("layout {case}: rejected ({reason})");
            continue;
        }
        status.unwrap_or_else(|reason| panic!("unsupported layout {case}: {reason}"));
        assert!(
            expected
                .as_flattened()
                .iter()
                .all(|&n| f32::from_bits(n).is_finite()),
            "unsupported layout: nonfinite coordinates"
        );
        if case == "fixture" {
            baseline = expected;
        }
        let changed = baseline
            .as_flattened()
            .iter()
            .zip(expected.as_flattened())
            .filter(|(a, b)| a != b)
            .count();
        assert!(case == "fixture" || changed > 0);
        for lang in [1, 2] {
            let mut out = [[u32::MAX; 4]; NODES];
            run(lang, &variant, face, &mut out);
            for (i, (actual, want)) in out.iter().zip(&expected).enumerate() {
                assert_eq!(
                    actual,
                    want,
                    "unsupported layout {case}: {} node {i}",
                    crate::LANGS[lang]
                );
            }
        }
        println!("layout {case}: changed_words={changed}/148 differences=0");
    }
}
