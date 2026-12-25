//! A border shows the fill of its own box under it, as a style sheet draws it,
//! and a border on one side is drawn on that side alone.

use inuit::BorrowedHost;

const GEIST: &[u8] = include_bytes!("../../../examples/fonts/Geist[wght].ttf");

/// A box that fills a square canvas, with the rest of its style, and its pixels.
fn pixels(style: &str, size: u32) -> Vec<u8> {
    let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"column","style":{{"width":{size}.0,"height":{size}.0,{style}}},"children":[]}}]}}"#);
    let mut host = BorrowedHost::from_font(GEIST, 0).unwrap();
    let frame = host.frame(ir.as_bytes(), b"{}", size as f32, size as f32, 1.0).unwrap();
    inuit::software(&frame)
}

/// The colour of a pixel, as red, green and blue.
fn rgb(pixels: &[u8], size: u32, x: u32, y: u32) -> [u8; 3] {
    let at = ((y * size + x) * 4) as usize;
    [pixels[at + 2], pixels[at + 1], pixels[at]]
}

#[test]
fn square_dashes_fit_each_edge_and_leave_the_fill_visible() {
    let style = r##""backgroundColor":"#102238","borderColor":"#fc9640","borderWidth":2,"classes":["border-dashed"]"##;
    let ink = [252, 150, 64];
    let fill = [16, 34, 56];
    let square = pixels(style, 22);
    for i in 0..22 {
        let expected = if i % 6 < 4 { ink } else { fill };
        for (x, y) in [(i, 0), (21, i), (i, 21), (0, i)] {
            assert_eq!(rgb(&square, 22, x, y), expected, "{x},{y}");
        }
    }
    let tiny = pixels(style, 6);
    assert!((0..6).all(|i| rgb(&tiny, 6, i, 0) == ink));
    assert_eq!(rgb(&tiny, 6, 3, 3), fill);
    let solid = pixels(&style.replace("dashed\"", "dashed\",\"border-solid\""), 22);
    assert!((0..22).all(|i| rgb(&solid, 22, i, 0) == ink));
    let reversed = pixels(&style.replace("border-dashed", "border-solid\",\"border-dashed"), 22);
    assert_eq!(reversed, square);
    let translucent = pixels(&style.replace("#fc9640", "#fc964080"), 22);
    assert_eq!(rgb(&translucent, 22, 0, 0), [134, 92, 60]);
    assert_eq!(rgb(&translucent, 22, 4, 0), fill);
    let thin = pixels(&style.replace("Width\":2", "Width\":0.0000001"), 22);
    assert!((0..22).all(|i| rgb(&thin, 22, i, 0) == fill));
}

#[test]
fn rounded_dashes_keep_phase_through_a_clip_at_fractional_scale() {
    use inuit_core::{math::Rect, scratch::Scratch};
    use inuit_scene::{build, record_buffer, ImageSource};
    struct NoImages;
    impl ImageSource for NoImages {
        fn image(&mut self, _: &str) -> Option<(u32, u32, u32)> { None }
    }
    let ir = br##"{"version":7,"root":[{"kind":"stack","axis":"column","style":{"width":80,"height":60,
        "borderColor":"#000000","borderWidth":2,"cornerRadius":8,"classes":["border-dashed"]}}]}"##;
    let mut host = BorrowedHost::from_font(GEIST, 0).unwrap();
    let frame = host.frame(ir, b"{}", 80., 60., 1.25).unwrap();
    let full = inuit::software(&frame);
    assert_eq!(rgb(&full, 100, 0, 0), [255; 3]);
    assert_eq!(rgb(&full, 100, 10, 0), [0; 3]);
    assert_eq!(rgb(&full, 100, 16, 0), [255; 3]);
    assert!((110..145).contains(&rgb(&full, 100, 11, 2)[0]));
    assert!((1..9).any(|x| rgb(&full, 100, x, 3)[0] < 100));

    let mut nodes = frame.layout.nodes.to_vec();
    nodes[1].clip = Some(Rect::new(14., 0., 27., 3.));
    let layout = inuit_layout::Layout { nodes: &nodes, ..frame.layout };
    let face = inuit_text::Face::new(GEIST, 0, 400).unwrap();
    for bytes in [80, 81] {
        let mut buf = vec![0xa5; bytes];
        let mut scratch = Scratch::new(&mut buf);
        let mut storage = [0; 2048];
        let mut arena = Scratch::new(&mut storage);
        let mut masks = inuit_text::ScratchMasks::new(&face, &mut arena).unwrap();
        let out = record_buffer(&frame.screen, &layout, &mut arena).unwrap();
        let result = build(&frame.screen, &layout, &mut masks, &mut NoImages, &mut scratch, out);
        if bytes == 80 {
            assert_eq!(result.unwrap_err().needed, 81);
            continue;
        }
        let records = &out[..result.unwrap()];
        assert_eq!(masks.pages().len(), 1);
        let page = masks.pages()[0];
        assert_eq!((page.width, page.height), (27, 3));
        assert!(records.iter().any(|r| r.rect == [14., 0., 27., 3.]));
        for y in 0..3 {
            for x in 0..27 {
                assert_eq!(page.pixels[y * 27 + x], 255 - rgb(&full, 100, 14 + x as u32, y as u32)[0]);
            }
        }
    }
}

#[test]
fn a_translucent_border_shows_the_fill_of_its_box_under_it() {
    // A translucent white border over #1b1b1f, with white behind the box.
    let pixels = pixels(r##""backgroundColor":"#1b1b1f","borderWidth":1.0,"borderColor":"#ffffff1f""##, 40);
    for (x, y) in [(0, 20), (20, 0), (39, 20), (20, 39)] {
        assert_eq!(rgb(&pixels, 40, x, y), [0x37, 0x37, 0x3a], "the border at ({x}, {y}) is white at an eighth of its strength over the fill of the box");
    }
    assert_eq!(rgb(&pixels, 40, 20, 20), [0x1b, 0x1b, 0x1f], "and the fill fills the rest");
}

#[test]
fn a_border_on_one_side_is_drawn_on_that_side_alone() {
    // A rule under a box, as the title of a section of the settings names it.
    let pixels = pixels(r##""backgroundColor":"#1e1e2e","borderColor":"#313244","classes":["border-b"]"##, 40);
    for x in [0, 20, 39] {
        assert_eq!(rgb(&pixels, 40, x, 39), [0x31, 0x32, 0x44], "the rule runs along the bottom of the box");
        assert_eq!(rgb(&pixels, 40, x, 38), [0x1e, 0x1e, 0x2e], "and is one point wide");
    }
    for (x, y) in [(0, 20), (20, 0), (39, 20)] {
        assert_eq!(rgb(&pixels, 40, x, y), [0x1e, 0x1e, 0x2e], "no border is drawn on the top, the left or the right");
    }
}

#[test]
fn the_title_of_a_section_has_the_rule_its_class_names_under_it() {
    let mut host = BorrowedHost::from_font(GEIST, 0).unwrap();
    let ir = inuit_crepus::lower_for_inuit(include_str!("../../../examples/settings/general.inui")).unwrap();
    let frame = host.frame(ir.as_bytes(), include_bytes!("../../../examples/settings/default.json"), 460.0, 420.0, 2.0).unwrap();
    let pixels = inuit::software(&frame);
    // 24 points of padding, a line of 24 and 12 points under it: the rule is at 60 points.
    for x in [50, 460, 870] {
        assert_eq!((rgb(&pixels, 920, x, 120), rgb(&pixels, 920, x, 121)), ([0x31, 0x32, 0x44], [0x31, 0x32, 0x44]), "the rule of `border-b border-#313244` at x = {x}");
        assert_eq!((rgb(&pixels, 920, x, 119), rgb(&pixels, 920, x, 122)), ([0x1e, 0x1e, 0x2e], [0x1e, 0x1e, 0x2e]), "and it is one point wide");
    }
}
