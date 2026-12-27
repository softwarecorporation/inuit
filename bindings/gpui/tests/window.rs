use gpui::{
    Application, Bounds, Context, Hsla, Window, WindowBounds, WindowOptions, div, hsla, prelude::*,
    px, rgb, rgba, size,
};
use inuit_gpui as gpui;

#[test]
fn color_conversions() {
    let red = hsla(-0.25, 2., 0.5, 1.5);
    assert_eq!(red.to_rgb(), rgb(0xff0000));
    assert_eq!(hsla(1.25, 1., 0.5, -1.).to_rgb(), rgba(0xff000000));
    assert_eq!(hsla(0.5, -1., 2., 1.).to_rgb(), rgb(0xffffff));
    assert_eq!(red.opacity(0.5).alpha(0.75).a, 0.75);
    assert_eq!(red.alpha(0.75).opacity(0.5).a, 0.375);
    assert_eq!(red.alpha(0.5).opacity(2.).a, 0.5);
    assert_eq!(u32::from(hsla(0., 0., 0.5, 0.5).to_rgb()), 0x7f7f7f7f);
    assert_eq!(Hsla::from(rgba(0xff00ff33)), hsla(5. / 6., 1., 0.5, 0.2));
    assert_eq!(Hsla::from(rgb(0x808080)), hsla(0., 0., 128. / 255., 1.));
}

struct Palette;

impl Render for Palette {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        assert_eq!(window.viewport_size(), size(px(128.), px(96.)));
        if std::env::var("PALETTE_CHILD").as_deref() == Ok("colors") {
            let cyan = hsla(0.5, 1., 0.5, 1.);
            return div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .bg(cyan)
                .bg(rgb(0))
                .border(px(4.))
                .border_color(rgb(0xffffff))
                .border_color(hsla(1. / 12., 1., 0.5, 1.))
                .text_color(rgba(0xff0000ff))
                .text_color(cyan)
                .child("Ink")
                .child(div().w(px(48.)).h(px(12.)).bg(cyan.opacity(0.5)));
        }
        if std::env::var("PALETTE_CHILD").as_deref() == Ok("padding") {
            let rows = [
                div().px_4().py_1().p(px(3.)),
                div().p(px(3.)).px_4().py_1(),
                div().p_1().px(px(8.)).pl(gpui::rems(0.5)).pb(px(0.)),
                div().pt(px(9.)).py_1().pr(px(7.)).id("row").on_click(|_, _, _| {}),
            ];
            window.set_rem_size(px(20.));
            return div().size_full().flex().flex_col().children(rows.into_iter().map(|row| {
                row.flex().h(px(24.)).bg(gpui::blue())
                    .child(div().flex_1().bg(gpui::red()))
            }));
        }
        if std::env::var("PALETTE_CHILD").as_deref() == Ok("margin") {
            let tile = div().flex_1().my(px(9.)).m(px(5.)).mx(gpui::rems(0.5))
                .ml(px(0.)).mb(px(7.)).bg(gpui::red());
            window.set_rem_size(px(20.));
            return div().size_full().flex().bg(gpui::blue()).child(tile);
        }
        if std::env::var("PALETTE_CHILD").as_deref() == Ok("wrap") {
            return div().size_full().flex().flex_col().items_start().text_size(px(17.))
                .child(div().w(px(63.25)).child("red blue green"))
                .child(div().size(px(8.)).bg(gpui::red()));
        }
        if std::env::var("PALETTE_CHILD").as_deref() == Ok("crowded") {
            return div().size_full().flex().flex_col().items_start().children(
                [false, true].map(|fixed| {
                    let wide = div().w(px(110.)).h(px(24.)).bg(gpui::blue());
                    div().flex().w(px(120.)).h(px(24.))
                        .child(if fixed { wide.flex_1().flex_none() } else { wide })
                        .child(div().flex_1().min_w(px(30.)).h(px(24.)).bg(gpui::red()))
                }),
            );
        }
        if std::env::var("PALETTE_CHILD").as_deref() == Ok("basis") {
            return div().size_full().flex().flex_col().items_start().children(
                [None, Some(0.), Some(40.)].map(|minimum| {
                    let cell = |width, color| {
                        let item = div().flex().flex_1().h(px(24.)).bg(color);
                        match minimum {
                            None => item.w(px(width)),
                            Some(min) => item.min_w(px(min)).child(div().w(px(width)).h(px(8.))),
                        }
                    };
                    div().flex().w(px(180.)).h(px(24.))
                        .child(cell(30., gpui::red()))
                        .child(cell(110., gpui::blue()))
                }),
            );
        }
        if let Ok(mode @ ("dashed" | "fractional")) = std::env::var("PALETTE_CHILD").as_deref() {
            return div()
                .size(px(if mode == "fractional" { 21.75 } else { 22. }))
                .bg(gpui::blue())
                .border(px(2.))
                .border_color(gpui::red())
                .border_dashed();
        }
        if std::env::var("PALETTE_CHILD").as_deref() == Ok("column") {
            window.set_rem_size(px(12.));
            return div()
                .size_full()
                .flex()
                .flex_col()
                .items_start()
                .p_2()
                .gap_1()
                .bg(rgb(0x102030))
                .child(div().text_2xl().child("Ink"))
                .child(div().w(gpui::rems(1.)).h(px(8.)).bg(gpui::red()));
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .bg(rgb(0x102030))
            .text_color(gpui::white())
            .gap_2()
            .child("Ink")
            .child(
                div().flex().gap_1().children(
                    [
                        gpui::red(),
                        gpui::green(),
                        gpui::blue(),
                        gpui::yellow(),
                        gpui::black(),
                        gpui::white(),
                    ]
                    .map(|color| div().size_4().bg(color)),
                ),
            )
    }
}

#[test]
fn palette() {
    // Isolate the output path from parallel tests and the caller's environment.
    if std::env::var_os("PALETTE_CHILD").is_none() {
        let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("inuit-palette-{}.png", std::process::id()));
        let render = |layout: &str| {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "palette"])
                .env("PALETTE_CHILD", layout)
                .env("INUIT_GPUI_PNG", &path)
                .env(
                    "INUIT_GPUI_FONT",
                    concat!(
                        env!("CARGO_MANIFEST_DIR"),
                        "/../../examples/fonts/Geist-Regular.ttf"
                    ),
                )
                .status()
                .unwrap();
            assert!(status.success());
            let image = inuit_image::decode(&std::fs::read(&path).unwrap()).unwrap();
            std::fs::remove_file(&path).unwrap();
            assert_eq!((image.width, image.height), (128, 96));
            move |x: usize, y: usize| -> [u8; 3] {
                let start = (128 * y + x) * 4;
                image.pixels[start..start + 3].try_into().unwrap()
            }
        };
        let colors = render("colors");
        assert_eq!(colors(1, 48), [255, 128, 0]);
        assert_eq!(colors(12, 48), [0, 0, 0]);
        assert_eq!(colors(64, 60), [0, 128, 128]);
        assert!((28..54).any(|y| (40..88).any(|x| colors(x, y) == [0, 255, 255])));
        let padding = render("padding");
        let insets = [(3, 3, 3, 3), (20, 5, 20, 5), (10, 5, 8, 0), (0, 5, 7, 5)];
        for (row, (left, top, right, bottom)) in insets.into_iter().enumerate() {
            for y in 0..24 {
                for x in 0..128 {
                    let inside = (left..128 - right).contains(&x) && (top..24 - bottom).contains(&y);
                    let expected = if inside { [255, 0, 0] } else { [0, 0, 255] };
                    assert_eq!(padding(x, row * 24 + y), expected, "row {row}, {x},{y}");
                }
            }
        }
        let margin = render("margin");
        assert_eq!(margin(0, 4), [0, 0, 255]);
        assert_eq!(margin(0, 5), [255, 0, 0]);
        assert_eq!(margin(117, 88), [255, 0, 0]);
        assert_eq!(margin(118, 88), [0, 0, 255]);
        assert_eq!(margin(117, 89), [0, 0, 255]);
        // The marker follows two native lines or three GPUI lines of 17px × phi.
        let wrap = render("wrap");
        assert_eq!(wrap(4, 59) == [255, 0, 0], !cfg!(feature = "gpui-wrap"));
        assert_eq!(wrap(4, 87) == [255, 0, 0], cfg!(feature = "gpui-wrap"));
        let crowded = render("crowded");
        for (y, edge) in [(12, 90), (36, 110)] {
            assert_eq!(crowded(edge - 1, y), [0, 0, 255]);
            assert_eq!(crowded(edge, y), [255, 0, 0]);
        }
        let basis = render("basis");
        for y in [12, 36, 60] {
            assert_eq!(basis(89, y), [255, 0, 0]);
            assert_eq!(basis(90, y), [0, 0, 255]);
        }
        let dashed = render("dashed");
        assert_eq!(dashed(3, 0), [255, 0, 0]);
        assert_eq!(dashed(4, 0), [0, 0, 255]);
        assert_eq!(dashed(6, 0), [255, 0, 0]);
        // Rounding only the fill would leave a different dash phase and mask.
        let fractional = render("fractional");
        for y in 0..23 {
            for x in 0..23 {
                assert_eq!(fractional(x, y), dashed(x, y), "{x},{y}");
            }
        }
        let pixel = render("centered");
        // Swatch centers from GPUI 0.2.2's Hello World, including half-intensity green.
        assert_eq!(pixel(14, 62), [255, 0, 0]);
        assert_eq!(pixel(34, 62), [0, 128, 0]);
        assert_eq!(pixel(54, 62), [0, 0, 255]);
        assert_eq!(pixel(74, 62), [255, 255, 0]);
        assert_eq!(pixel(94, 62), [0, 0, 0]);
        assert_eq!(pixel(114, 62), [255, 255, 255]);
        assert_eq!(pixel(24, 62), [0x10, 0x20, 0x30]);
        // A 16px × phi line centers the row at fractional edges 56.944 and 72.944.
        assert_eq!(pixel(14, 56), [0x10, 0x20, 0x30]);
        assert_eq!(pixel(14, 57), [255, 0, 0]);
        assert_eq!(pixel(14, 72), [255, 0, 0]);
        assert_eq!(pixel(14, 73), [0x10, 0x20, 0x30]);
        assert!((10..45).any(|y| (40..88).any(|x| pixel(x, y).iter().all(|c| *c > 200))));
        // 6px padding + 18px × phi + 3px gap, then a 12 × 8 marker.
        let pixel = render("column");
        assert_eq!(pixel(6, 37), [0x10, 0x20, 0x30]);
        assert_eq!(pixel(6, 39), [255, 0, 0]);
        assert_eq!(pixel(17, 45), [255, 0, 0]);
        assert_eq!(pixel(18, 45), [0x10, 0x20, 0x30]);
        assert_eq!(pixel(6, 47), [0x10, 0x20, 0x30]);
        return;
    }
    Application::new().run(|cx| {
        let bounds = Bounds::centered(None, size(px(128.), px(96.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(|_| Palette),
        )
        .unwrap();
        assert!(
            cx.open_window(Default::default(), |_, cx| cx.new(|_| Palette))
                .is_err()
        );
    });
}
