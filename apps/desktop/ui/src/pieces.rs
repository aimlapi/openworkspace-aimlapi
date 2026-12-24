//! What a page of an app is put together from, beside its [`parts`](crate::parts): tabs, faces of a list, filters,
//! tiles, and the ground, the head and the rows of its content. They have the measures of the interface packs, so that
//! an app that takes them looks like the others without counting pixels.

use crate::{
    look::{Look, Paints, hsla, over},
    palette::AVATARS,
    parts::{card, column, lifted, quiet, resting, row, small_input, symbol},
};
use gpui::{
    AnyElement, App, Background, Div, ElementId, Entity, FontWeight, Hsla, Role, SharedString,
    Stateful, div, linear_color_stop, linear_gradient, prelude::*, px,
};
use gpui_component::input::{Input, InputState};

/// The places of one thing, such as what is written about it and who is in it: a line of [`tab`]s under its head.
pub fn tabs(cx: &App) -> Stateful<Div> {
    row()
        .id("tabs")
        .role(Role::TabList)
        .flex_none()
        .h(px(39.))
        .px(px(16.))
        .gap(px(20.))
        .border_b_1()
        .border_color(cx.paint().outline_variant)
}
/// One of them. The open one is underlined.
pub fn tab(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    open: bool,
    cx: &App,
) -> Stateful<Div> {
    let paint = cx.paint();
    row()
        .id(id)
        .role(Role::Tab)
        .aria_selected(open)
        .relative()
        .flex_none()
        .tab_index(0)
        .h(px(39.))
        .px(px(2.))
        .gap(px(6.))
        .cursor_pointer()
        .border_b_2()
        .font_weight(FontWeight::MEDIUM)
        .focus_visible(|tab| tab.bg(paint.state_hover))
        .map(|tab| {
            if open {
                tab.border_color(paint.primary).text_color(paint.primary)
            } else {
                tab.border_color(gpui::transparent_black())
                    .text_color(paint.on_surface_variant)
                    .hover(|tab| {
                        tab.border_color(paint.outline_variant)
                            .text_color(paint.on_surface)
                    })
            }
        })
        .child(label.into())
}

/// The faces of one list, such as today, this week and this month: [`segment`]s in one track.
pub fn segments(cx: &App) -> Div {
    row()
        .flex_none()
        .h(px(28.))
        .p(px(2.))
        .gap(px(2.))
        .rounded(px(6.))
        .bg(cx.paint().surface_container)
}
/// One of them. The shown one lies on the track.
pub fn segment(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    shown: bool,
    cx: &App,
) -> Stateful<Div> {
    let paint = cx.paint();
    row()
        .id(id)
        .role(Role::Tab)
        .aria_selected(shown)
        .relative()
        .flex_none()
        .tab_index(0)
        .h(px(24.))
        .px(px(10.))
        .gap(px(6.))
        .rounded(px(4.))
        .cursor_pointer()
        .text_size(px(13.))
        .border_1()
        .border_color(gpui::transparent_black())
        .focus_visible(|segment| segment.border_color(paint.focus_ring))
        .map(|segment| {
            if shown {
                segment
                    .bg(shown_ground(cx))
                    .shadow(resting())
                    .text_color(paint.on_surface)
                    .font_weight(FontWeight::MEDIUM)
            } else {
                segment
                    .text_color(paint.on_surface_variant)
                    .hover(|segment| segment.text_color(paint.on_surface))
            }
        })
        .child(label.into())
}
/// On a dark track the shown one is lighter than the track, as it is on a light one.
fn shown_ground(cx: &App) -> Hsla {
    let paint = cx.paint();
    if is_dark(cx) {
        over(gpui::white(), 0.16, paint.surface_container)
    } else {
        paint.surface
    }
}

/// One of the choices that narrow a list, beside others: a pill that fills when it is chosen.
pub fn filter(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    chosen: bool,
    cx: &App,
) -> Stateful<Div> {
    let paint = cx.paint();
    row()
        .id(id)
        .role(Role::Button)
        .aria_selected(chosen)
        .relative()
        .flex_none()
        .tab_index(0)
        .h(px(28.))
        .px(px(12.))
        .gap(px(6.))
        .rounded_full()
        .cursor_pointer()
        .text_size(px(13.))
        .border_1()
        .map(|filter| {
            if chosen {
                filter
                    .border_color(gpui::transparent_black())
                    .bg(paint.primary_container)
                    .text_color(paint.on_primary_container)
                    .font_weight(FontWeight::MEDIUM)
            } else {
                filter
                    .border_color(paint.soft_line())
                    .hover(|filter| filter.bg(paint.state_hover))
            }
        })
        .focus_visible(|filter| filter.border_color(paint.focus_ring))
        .child(label.into())
}

/// An app's own color, out of the pack's set for faces: apps are told apart at a glance.
pub fn app_color(app: &str) -> Hsla {
    let at = match app {
        "chat" | "company" | "groups" => 2,
        "mail" | "security" | "my-learning" => 1,
        "calendar" | "drive" | "workbench" | "contacts" => 0,
        "meet" | "sync" | "files" | "connect" => 5,
        "flows" | "forms" | "copilot" | "agent" => 4,
        "approvals" | "projects" | "knowledge" => 3,
        "sites" | "notifications" | "tasks" => 6,
        _ => 7,
    };
    hsla(AVATARS[at])
}
/// A color as ink on the content or on a tint of itself. The set is made for a light ground, and is lifted on a dark.
pub fn ink_of(color: Hsla, cx: &App) -> Hsla {
    if is_dark(cx) {
        over(gpui::white(), 0.5, color)
    } else {
        color
    }
}
/// A color as a quiet ground.
pub fn tint_of(color: Hsla, cx: &App) -> Hsla {
    over(
        color,
        if is_dark(cx) { 0.32 } else { 0.12 },
        cx.paint().surface,
    )
}
/// A white icon on a full color: what stands for an app or a thing of its own.
pub fn tile(icon: &str, color: Hsla, size: f32) -> Div {
    square(size)
        .bg(color)
        .text_color(gpui::white())
        .child(symbol(icon).size(px(size * 0.55)))
}
/// An icon on a tint of its color: what stands at the head of a row or of a card.
pub fn soft_tile(icon: &str, color: Hsla, size: f32, cx: &App) -> Div {
    square(size)
        .bg(tint_of(color, cx))
        .text_color(ink_of(color, cx))
        .child(symbol(icon).size(px(size * 0.55)))
}
fn square(size: f32) -> Div {
    row()
        .flex_none()
        .justify_center()
        .size(px(size))
        .rounded(px(if size < 30. { 6. } else { 8. }))
}
fn is_dark(cx: &App) -> bool {
    cx.global::<Look>().dark
}

/// The ground under a page of cards. A list, a conversation and a document lie on the plain surface instead.
pub fn ground(cx: &App) -> Div {
    column().flex_1().min_h_0().bg(cx.paint().content)
}
/// What stands on it, under the title in the head: both begin at the same edge. It grows no wider than `width`.
pub fn page(width: f32) -> Div {
    column()
        .w_full()
        .max_w(px(width))
        .px(px(16.))
        .pt(px(16.))
        .pb(px(32.))
        .gap(px(16.))
}
/// The same in the middle, for a place that has no title in a head, such as a search or a page that greets.
pub fn middle(width: f32) -> Div {
    page(width).mx_auto().px(px(24.)).pt(px(20.))
}
/// The title of a page that has one in its content: what it is, and what it is for.
pub fn page_title(title: impl Into<SharedString>, lead: Option<SharedString>, cx: &App) -> Div {
    let paint = cx.paint();
    column()
        .min_w_0()
        .gap(px(4.))
        .child(
            div()
                .text_size(px(24.))
                .line_height(px(32.))
                .font_weight(FontWeight::BOLD)
                .child(title.into()),
        )
        .children(lead.map(|lead| div().text_color(paint.on_surface_variant).child(lead)))
}
/// A soft wash of a color that runs out into the ground: behind the title of a page that welcomes.
pub fn wash(color: Hsla, ground: Hsla) -> Background {
    linear_gradient(
        180.,
        linear_color_stop(over(color, 0.75, ground), 0.),
        linear_color_stop(ground, 1.),
    )
}

/// The field that searches in the content, at the right of its head. A light ground says that it is one: the line of the
/// other fields would be the strongest thing in a head, over a list that matters more.
pub fn finder(state: &Entity<InputState>, cx: &App) -> Input {
    let paint = cx.paint();
    let icon = symbol("search").size(px(16.));
    small_input(state, cx)
        .w(px(260.))
        .bg(paint.surface_container)
        .border_color(paint.surface_container)
        .prefix(icon.text_color(paint.on_surface_variant))
}

/// The names over the columns of a list.
pub fn list_head(cx: &App) -> Div {
    let paint = cx.paint();
    row()
        .flex_none()
        .h(px(36.))
        .px(px(16.))
        .gap(px(12.))
        .border_b_1()
        .border_color(paint.outline_variant)
        .text_size(px(12.))
        .line_height(px(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(paint.on_surface_variant)
}
/// One line of a list, which opens something. A hairline is between two of them.
pub fn list_row(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    let paint = cx.paint();
    row()
        .id(id)
        .role(Role::Button)
        .relative()
        .flex_none()
        .min_h(px(44.))
        .px(px(16.))
        .py(px(6.))
        .gap(px(12.))
        .border_b_1()
        .border_color(paint.divider_soft)
        .cursor_pointer()
        .hover(|row| row.bg(paint.state_hover))
}
/// A card that opens something. It is lifted under the pointer.
pub fn open_card(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    let paint = cx.paint();
    column()
        .id(id)
        .role(Role::Button)
        .relative()
        .bg(paint.card)
        .border_1()
        .border_color(paint.card_outline)
        .rounded(px(8.))
        .cursor_pointer()
        .hover(|card| card.bg(paint.card_hover).shadow(lifted()))
}

/// Decisions that belong together: one card, a line for each, and over it what they are about.
pub fn group(title: Option<SharedString>, lines: Vec<AnyElement>, cx: &App) -> Div {
    let paint = cx.paint();
    let lines = lines.into_iter().enumerate().map(|(at, line)| {
        div()
            .px(px(16.))
            .when(at > 0, |line| {
                line.border_t_1().border_color(paint.divider_soft)
            })
            .child(line)
    });
    let title = title.map(|title| {
        div()
            .px(px(2.))
            .text_size(px(13.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(paint.on_surface_variant)
            .child(title)
    });
    column()
        .gap(px(8.))
        .children(title)
        .child(card(cx).children(lines.collect::<Vec<_>>()))
}
/// One of them: what it is, what it means, and at the right its control or what holds.
pub fn choice(
    label: impl Into<SharedString>,
    lead: Option<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    row()
        .min_h(px(if lead.is_some() { 60. } else { 48. }))
        .py(px(8.))
        .gap(px(16.))
        .child(
            column()
                .flex_1()
                .min_w_0()
                .gap(px(1.))
                .child(div().font_weight(FontWeight::MEDIUM).child(label.into()))
                .children(lead.map(|lead| quiet(lead, cx))),
        )
        .child(div().flex_none().child(control))
}
