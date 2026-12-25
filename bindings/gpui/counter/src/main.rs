use gpui::{
    Application, Bounds, Context, Window, WindowBounds, WindowOptions, div, prelude::*, px, rgb,
    size,
};

struct Counter(i32);

impl Render for Counter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let button = |id: &'static str, label: &'static str, delta: i32| {
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .rounded_lg()
                .w(px(112.))
                .h(px(48.))
                .bg(rgb(0x24544a))
                .text_base()
                .child(label)
                .on_click(cx.listener(move |counter, _, _, cx| {
                    counter.0 += delta;
                    cx.notify();
                }))
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .bg(rgb(0x112721))
            .text_color(gpui::white())
            .text_2xl()
            .child(format!("Count: {}", self.0))
            .child(
                div()
                    .flex()
                    .gap_4()
                    .child(button("subtract", "Subtract", -1))
                    .child(button("add", "Add", 1)),
            )
    }
}

fn main() {
    Application::new().run(|cx| {
        let bounds = Bounds::centered(None, size(px(500.), px(500.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(|_| Counter(0)),
        )
        .unwrap();
        cx.activate(true);
    });
}
