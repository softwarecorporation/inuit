use inuit_core::{
    Kind, Screen,
    scratch::Scratch,
    tree::{Align, Axis},
};
use inuit_text::{Face, SingleFace, TextMeasurer};
use std::ffi::c_void;

const NODES: usize = 37;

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
    fn in_layout(
        nodes: *const [u32; 8],
        count: usize,
        ctx: *mut c_void,
        callback: unsafe extern "C" fn(*mut c_void, u64) -> u64,
        out: *mut [u32; 4],
    );
}

pub fn run(screen: &Screen<'_>, face: &Face<'_>, out: &mut [[u32; 4]]) {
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
        memory: &mut [0; 32 << 10],
    };
    // All child ranges are bounded above. The synchronous callback borrows
    // ctx exclusively and the result holds no pointers into its scratch.
    unsafe {
        in_layout(
            nodes.as_ptr(),
            NODES,
            (&raw mut ctx).cast(),
            measure,
            out.as_mut_ptr(),
        )
    }
}
