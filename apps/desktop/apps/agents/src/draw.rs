//! What the pages about agents are drawn with: a heading on the ground with its card under it, and a place where there
//! is nothing yet.

use gpui::{App, Div, IntoElement, SharedString, prelude::*, px};
use ows_ui::parts::{Parts, card, column, empty, heading, quiet, row};

/// What some decisions are about, over the card that holds them.
pub fn section(
    title: impl Into<SharedString>,
    lead: Option<SharedString>,
    actions: Parts,
    content: impl IntoElement,
    cx: &App,
) -> Div {
    let words = column()
        .flex_1()
        .min_w_0()
        .gap(px(2.))
        .child(heading(title))
        .children(lead.map(|lead| quiet(lead, cx)));
    let head = row()
        .w_full()
        .items_end()
        .gap(px(16.))
        .child(words)
        .children(actions);
    // More room over a heading than under it: it belongs to what follows.
    column()
        .w_full()
        .pt(px(12.))
        .gap(px(10.))
        .child(head)
        .child(content)
}

/// Nothing yet, on a card of its own.
pub fn nothing(icon: &str, title: SharedString, cx: &App) -> Div {
    card(cx)
        .w_full()
        .py(px(24.))
        .child(empty(icon, title, None, cx))
}
