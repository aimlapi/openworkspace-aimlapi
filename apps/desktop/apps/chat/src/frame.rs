//! What the cards of a conversation are put together from: their frame, their head, the line of actions under them, and
//! an answer with its share. The measures are the page's (`.ch-async-card`, `.ch-todo-reminder` in
//! `modules/chat/client/chat.css`).

use crate::marks;
use gpui::{
    AnyElement, App, Div, FontWeight, Hsla, IntoElement, ParentElement, SharedString, Styled, div,
    px, relative,
};
use gpui_component::button::{Button, ButtonVariants};
use ows_ui::{
    Paints, Words,
    parts::{column, quiet, row, small_button, symbol, tiny_button},
};

/// The frame of a card in a conversation: what it is, a state where it has one, and what stands below.
pub fn card(icon: &str, title: &str, about: String, state: Option<SharedString>, cx: &App) -> Div {
    let about = (!about.is_empty()).then(|| quiet(about, cx).into_any_element());
    let ink = cx.paint().on_surface_variant;
    card_of((icon, ink), title, about, state, cx)
}
/// The same with something else than words under its title.
pub fn card_of(
    (icon, ink): (&str, Hsla),
    title: &str,
    about: Option<AnyElement>,
    state: Option<SharedString>,
    cx: &App,
) -> Div {
    let paint = cx.paint();
    // Chinese letters have no weight of their own between the usual one and this.
    let name = div().font_weight(FontWeight::SEMIBOLD);
    column()
        .relative()
        .w(px(460.))
        .max_w_full()
        .gap(px(10.))
        .p(px(12.))
        .mt(px(4.))
        .border_1()
        .border_color(paint.outline_variant)
        .rounded(px(12.))
        .bg(paint.surface)
        .child(
            row()
                .items_start()
                .gap(px(10.))
                .child(symbol(icon).size(px(20.)).flex_none().text_color(ink))
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.))
                        .child(name.child(title.to_owned()))
                        .children(about),
                )
                .children(state.map(|state| marks::state(state, cx))),
        )
}
/// The last line of a card: what is known of it on the left, what can be done on the right.
pub fn foot(told: impl IntoElement, actions: Div, cx: &App) -> Div {
    row()
        .flex_wrap()
        .justify_between()
        .gap(px(8.))
        .min_h(px(37.))
        .pt(px(8.))
        .border_t_1()
        .border_color(cx.paint().outline_variant)
        .child(told)
        .child(actions.gap(px(6.)))
}
/// An action of a card that is not the one it is there for.
pub fn quiet_action(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    cx: &App,
) -> Button {
    small_button(id.into())
        .ghost()
        .text_color(cx.paint().primary)
        .label(label.into())
}

/// The same among the words of a message.
pub fn inline_action(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    cx: &App,
) -> Button {
    tiny_button(id.into())
        .ghost()
        .text_color(cx.paint().primary)
        .label(label.into())
}
/// The title of a dialog that has no form, as `parts::Ask` draws that of one.
pub fn dialog_title(title: impl Into<SharedString>) -> Div {
    div()
        .pr(px(28.))
        .text_size(px(20.))
        .line_height(px(28.))
        .font_weight(FontWeight::BOLD)
        .child(title.into())
}

/// A card of one line: a thing, whose it is, and what can be done about it.
pub fn line(title: &str, about: impl IntoElement, end: Vec<AnyElement>, cx: &App) -> Div {
    let paint = cx.paint();
    row()
        .relative()
        .w(px(420.))
        .max_w_full()
        .mt(px(4.))
        .gap(px(12.))
        .px(px(12.))
        .py(px(8.))
        .rounded(px(12.))
        .border_1()
        .border_color(paint.outline_variant)
        .bg(paint.surface_container)
        .child(
            column()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title.to_owned()),
                )
                .child(about),
        )
        .child(row().flex_none().gap(px(4.)).children(end))
}

/// An answer with how many gave it, drawn as a bar behind its words, and who gave it.
pub fn share(
    words: AnyElement,
    (count, percent): (i64, i64),
    own: bool,
    people: Option<SharedString>,
    cx: &App,
) -> Div {
    let paint = cx.paint();
    let told = cx.text_with(
        "chat.poll.voteCount",
        &[("count", count.into()), ("pct", percent.into())],
    );
    let part = percent.clamp(0, 100) as f32 / 100.;
    let bar = div()
        .absolute()
        .top_0()
        .left_0()
        .h_full()
        .w(relative(part))
        .bg(paint.primary_container)
        .opacity(0.45);
    let told = quiet(told, cx).flex_none().font_weight(FontWeight::MEDIUM);
    let people = people.map(|people| quiet(people, cx).text_size(px(11.)).line_height(px(16.)));
    div()
        .relative()
        .w_full()
        .rounded(px(8.))
        .overflow_hidden()
        .border_1()
        .border_color(if own {
            paint.primary
        } else {
            paint.outline_variant
        })
        .bg(paint.surface_container)
        .child(bar)
        .child(
            column()
                .relative()
                .px(px(10.))
                .py(px(8.))
                .gap(px(2.))
                .text_size(px(13.))
                .child(
                    row()
                        .min_h(px(22.))
                        .gap(px(8.))
                        .child(div().flex_1().min_w_0().child(words))
                        .child(told),
                )
                .children(people),
        )
}
pub fn percent(part: i64, of: i64) -> i64 {
    if of <= 0 {
        0
    } else {
        (part as f64 * 100. / of as f64).round() as i64
    }
}

#[cfg(test)]
mod tests {
    use super::percent;

    #[test]
    fn a_share_of_nothing_is_nothing() {
        assert_eq!((percent(1, 3), percent(2, 3), percent(0, 0)), (33, 67, 0));
    }
}
