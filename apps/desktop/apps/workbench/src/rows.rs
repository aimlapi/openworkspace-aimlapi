//! What the cards of the workbench are put together from.

use crate::activity::Kind;
use gpui::{
    App, Div, ElementId, FontWeight, Hsla, Role, SharedString, Stateful, div, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants};
use ows_ui::{
    Named, Paints,
    look::{hsla, over},
    open_link,
    palette::AVATARS,
    parts::{self, chip, column, quiet, row, small_button, symbol},
    pieces::{ink_of, tint_of},
};

/// The color an app's things have here, wherever they stand. Six of them lie in one chart, so none has another's.
pub fn tone(kind: Kind) -> Hsla {
    hsla(
        AVATARS[match kind {
            Kind::Tasks => 2,
            Kind::Calendar => 4,
            Kind::Drive => 0,
            Kind::Mail => 3,
            Kind::Chat => 5,
            Kind::Approvals => 6,
        }],
    )
}
/// The colors of what is no app of the history.
pub fn of_projects() -> Hsla {
    hsla(AVATARS[3])
}
pub fn of_flows() -> Hsla {
    hsla(AVATARS[4])
}
pub fn of_groups() -> Hsla {
    hsla(AVATARS[2])
}

/// A card of the board: its head, with what may be done there, and what it holds.
pub fn card(name: &'static str, cx: &App) -> Stateful<Div> {
    parts::card(cx)
        .id(name)
        .relative()
        .min_w_0()
        .p(px(16.))
        .gap(px(8.))
        .named(name)
}
pub fn head(title: impl Into<SharedString>, count: Option<String>, cx: &App) -> Div {
    let paint = cx.paint();
    row().flex_none().h(px(28.)).gap(px(4.)).child(
        row()
            .flex_1()
            .min_w_0()
            .gap(px(8.))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(px(15.))
                    .line_height(px(22.))
                    .font_weight(FontWeight::BOLD)
                    .child(ows_ui::cut::cut(title.into())),
            )
            .children(count.map(|count| {
                row()
                    .flex_none()
                    .h(px(20.))
                    .px(px(8.))
                    .rounded_full()
                    .bg(paint.surface_container)
                    .text_size(px(12.))
                    .text_color(paint.on_surface_variant)
                    .child(count)
            })),
    )
}

/// A row that leads somewhere. Its content begins under the card's title, and what shows that the pointer is over it
/// reaches out on both sides.
pub fn line(id: impl Into<ElementId>, link: &str, cx: &App) -> Stateful<Div> {
    let paint = cx.paint();
    let link = link.to_owned();
    row()
        .id(id)
        .role(Role::Link)
        .relative()
        .flex_none()
        .tab_index(0)
        .min_h(px(44.))
        .mx(px(-8.))
        .px(px(7.))
        .py(px(2.))
        .gap(px(12.))
        .rounded(px(6.))
        .border_1()
        .border_color(gpui::transparent_black())
        .cursor_pointer()
        .hover(|line| line.bg(paint.state_hover))
        .focus_visible(|line| line.border_color(paint.focus_ring))
        .on_click(move |_, window, cx| open_link(&link, window, cx))
}
/// What it is called, and a quieter line under it.
pub fn copy(title: impl Into<SharedString>, under: Option<SharedString>, cx: &App) -> Div {
    column()
        .flex_1()
        .min_w_0()
        .child(div().truncate().child(ows_ui::cut::cut(title.into())))
        .children(
            under
                .filter(|under| !under.is_empty())
                .map(|under| quiet(under, cx).truncate()),
        )
}
/// A few quiet words at the end of a row.
pub fn aside(text: impl Into<SharedString>, late: bool, cx: &App) -> Div {
    quiet(text, cx)
        .flex_none()
        .max_w(px(190.))
        .truncate()
        .when(late, |aside| aside.text_color(cx.paint().error))
}
/// A word on a quiet ground of its color.
pub fn tag(text: impl Into<SharedString>, tone: Hsla, cx: &App) -> Div {
    // On its own tint the pure color is a little too light for small letters.
    let ink = over(cx.paint().on_surface, 0.2, ink_of(tone, cx));
    chip(text, tint_of(tone, cx), ink)
}
/// The arrow at the end of what opens something larger.
pub fn arrow(cx: &App) -> impl IntoElement {
    symbol("chevron_right")
        .size(px(16.))
        .flex_none()
        .text_color(cx.paint().on_surface_variant)
}

/// A button that leads somewhere, with words.
pub fn link(name: &'static str, label: impl Into<SharedString>, to: &str) -> Button {
    let to = to.to_owned();
    small_button(name)
        .ghost()
        .label(label)
        .on_click(move |_, window, cx| open_link(&to, window, cx))
}
/// The quiet words at the foot of a card that lead to where there is more.
pub fn way(
    name: &'static str,
    label: impl Into<SharedString>,
    to: &str,
    cx: &App,
) -> Stateful<Div> {
    let paint = cx.paint();
    let to = to.to_owned();
    row()
        .id(name)
        .role(Role::Link)
        .relative()
        .flex_none()
        .tab_index(0)
        .h(px(28.))
        .pl(px(8.))
        .pr(px(4.))
        .gap(px(2.))
        .rounded(px(6.))
        .border_1()
        .border_color(gpui::transparent_black())
        .cursor_pointer()
        .text_size(px(13.))
        .text_color(paint.on_surface_variant)
        .hover(|way| way.bg(paint.state_hover).text_color(paint.on_surface))
        .focus_visible(|way| way.border_color(paint.focus_ring))
        .on_click(move |_, window, cx| open_link(&to, window, cx))
        .child(label.into())
        .child(symbol("chevron_right").size(px(16.)))
        .named(name)
}
/// The last line of a card, at its foot however high the card beside it is.
pub fn foot() -> Div {
    row()
        .flex_none()
        .mt_auto()
        .justify_end()
        .gap(px(4.))
        .mr(px(-4.))
}
/// Why a list is empty, or what else is to be said about it.
pub fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .w_full()
        .py(px(4.))
        .text_color(cx.paint().on_surface_variant)
        .child(text.into())
}
