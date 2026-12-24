//! What a site looks like while the workspace has no picture of it: its name on the head of a page, in a color of its
//! own, with a little of what stands under one.

use gpui::{Div, FontWeight, SharedString, div, prelude::*, px};
use ows_ui::{
    look::{hsla, over},
    palette::AVATARS,
    parts::{column, row},
};

/// Drawn as wide as `width`. A site is a light page in every look, so the colors are its own.
pub fn drawn(id: &str, name: &str, width: f32) -> Div {
    let at = |size: f32| px(size * width / 320.);
    let sum = id.bytes().fold(0usize, |sum, byte| sum + byte as usize);
    let color = hsla(AVATARS[sum % AVATARS.len()]);
    let bar = |wide: f32| {
        div()
            .h(at(5.))
            .w(gpui::relative(wide))
            .rounded_full()
            .bg(gpui::black().opacity(0.12))
    };
    let parts = [0.8, 0.6, 0.7].map(|wide| {
        column()
            .flex_1()
            .min_w_0()
            .gap(at(7.))
            .p(at(10.))
            .rounded(at(6.))
            .border_1()
            .border_color(gpui::black().opacity(0.08))
            .border_t_2()
            .child(bar(wide))
            .child(bar(wide * 0.6))
    });
    column()
        .size_full()
        .bg(gpui::white())
        .child(
            column()
                .flex_none()
                .h(at(110.))
                .rounded_t(px(7.))
                .justify_center()
                .px(at(26.))
                .gap(at(8.))
                .bg(over(color, 0.16, gpui::white()))
                .text_color(over(gpui::black(), 0.35, color))
                .child(
                    div()
                        .truncate()
                        .text_size(at(22.))
                        .line_height(at(30.))
                        .font_weight(FontWeight::BOLD)
                        .child(ows_ui::cut::cut(SharedString::from(name.to_owned()))),
                )
                .child(bar(0.55)),
        )
        .child(row().items_start().p(at(20.)).gap(at(12.)).children(parts))
}
