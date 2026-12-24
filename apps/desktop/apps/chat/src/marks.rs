//! The small marks that say what is new in a conversation. They are all as high and as round as the client's own
//! count, so that they stand in one line and in one column. A number says that something was written; only being named
//! is in the color of what must not be missed.

use gpui::{
    AnyElement, App, Div, FontWeight, Hsla, ParentElement, SharedString, Styled, prelude::*, px,
};
use gpui_component::tooltip::Tooltip;
use ows_ui::{
    Paints, Words,
    parts::{chip, row},
};

fn pill(words: impl Into<SharedString>, ground: Hsla, ink: Hsla) -> Div {
    row()
        .flex_none()
        .justify_center()
        .h(px(16.))
        .min_w(px(16.))
        .px(px(4.))
        .rounded_full()
        .bg(ground)
        .text_color(ink)
        .text_size(px(10.))
        .line_height(px(16.))
        .font_weight(FontWeight::BOLD)
        .child(words.into())
}
fn number(count: i64) -> SharedString {
    if count > 99 {
        "99+".into()
    } else {
        count.to_string().into()
    }
}

/// How many messages are new, in the content.
pub fn new(count: i64, cx: &App) -> Option<Div> {
    let paint = cx.paint();
    (count > 0).then(|| pill(number(count), paint.primary, paint.on_primary))
}
/// The one count of a conversation where someone named the person: in a conversation that is quiet otherwise it says how
/// often. `id` tells it from others, for its tooltip.
pub fn named(id: &str, count: i64, mentions: i64, cx: &App) -> Option<AnyElement> {
    let paint = cx.paint();
    let why = cx.text("chat.mentions");
    (mentions > 0).then(|| {
        pill(number(count.max(mentions)), paint.error, paint.on_error)
            .id(SharedString::from(format!("named {id}")))
            .tooltip(move |window, cx| Tooltip::new(why.clone()).build(window, cx))
            .into_any_element()
    })
}
/// The same in the list on the left, whose rows say by their weight already that something is new.
pub fn new_in_side(count: i64, open: bool, cx: &App) -> Option<Div> {
    let paint = cx.paint();
    let on = if open {
        paint.on_chrome_selected
    } else {
        paint.on_chrome_container
    };
    (count > 0).then(|| pill(number(count), on.opacity(0.2), on))
}

/// A quiet word beside a name: what a conversation or whoever is in it has become.
pub fn note(words: impl Into<SharedString>, cx: &App) -> Div {
    let paint = cx.paint();
    chip(words, paint.surface_container, paint.on_surface_variant)
        .h(px(18.))
        .px(px(6.))
        .text_size(px(11.))
        .font_weight(FontWeight::NORMAL)
}
/// Someone or something from outside the organization.
pub fn outside(words: impl Into<SharedString>, cx: &App) -> Div {
    let paint = cx.paint();
    chip(words, paint.warning_container, paint.on_warning_container)
        .h(px(18.))
        .px(px(6.))
        .text_size(px(11.))
}
/// How something stands: a poll that runs, a task that is done.
pub fn state(words: impl Into<SharedString>, cx: &App) -> Div {
    let paint = cx.paint();
    chip(words, paint.surface_container, paint.on_surface_variant)
}
