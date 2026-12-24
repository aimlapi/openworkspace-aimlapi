//! Small parts several of the app's screens share.

use crate::{chart::state_colors, words};
use gpui::{
    AnyElement, App, ClickEvent, Div, Entity, Hsla, IntoElement, SharedString, Stateful, Window,
    div, prelude::*, px,
};
use gpui_component::{
    button::Button,
    input::InputState,
    menu::{DropdownMenu, PopupMenuItem},
};
use ows_ui::{
    CallError, Named, Paints, Words,
    cut::cut,
    parts::{
        column, empty, failed, glyph, heading, main_head, row, small_button, small_input, symbol,
    },
    pieces::{app_color, filter, finder, ground, page, soft_tile},
};
use serde_json::Value;
use std::rc::Rc;

/// How high a field of the editor's panel is: one line of a text that may grow.
const FIELD: f32 = 38.;

/// What could not be read. That something is not there, or not for this person, is said in the client's own words: the
/// server has them in English alone.
pub fn unread(
    error: &CallError,
    gone: &str,
    again: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    if error.code() != "not_found" {
        return failed(error, again, cx);
    }
    empty("link_off", cx.text(gone), None, cx).child(
        small_button("retry")
            .icon(glyph("refresh"))
            .label(cx.text("ui.retry"))
            .on_click(again)
            .named("retry"),
    )
}

/// A field to type in, with a name for the tour.
pub fn typed(name: &str, input: &Entity<InputState>, cx: &App) -> Div {
    div()
        .relative()
        .w_full()
        .child(ows_ui::parts::input(input, cx))
        .named(name)
}
/// The same in the editor's panel and where a flow asks for values, as high as the other fields there.
pub fn entered(name: &str, state: &Entity<InputState>, cx: &App) -> Div {
    let field = Styled::h(ows_ui::parts::input(state, cx), px(FIELD));
    div().relative().w_full().child(field).named(name)
}

/// A field that holds one of several values: its line, its height and where its words begin are those of the fields
/// that are typed in, and it is as wide as its room.
pub fn holds(name: impl Into<SharedString>, value: SharedString, cx: &App) -> Button {
    Button::new(name.into())
        .border_color(cx.paint().line())
        .h(px(FIELD))
        .px(px(12.))
        .accessibility_label(value.clone())
        .child(
            row()
                .w_full()
                .gap(px(8.))
                .child(div().flex_auto().min_w_0().child(cut(value)))
                .child(
                    symbol("keyboard_arrow_down")
                        .size(px(18.))
                        .mr(px(-3.))
                        .flex_none(),
                ),
        )
}
/// The same with the values in a menu, and the one that holds marked there.
pub fn offered(
    name: impl Into<SharedString>,
    value: SharedString,
    offers: Vec<(bool, SharedString)>,
    cx: &App,
    chosen: impl Fn(usize, &mut Window, &mut App) + 'static,
) -> Div {
    let (name, chosen) = (name.into(), Rc::new(chosen));
    let field = holds(name.clone(), value, cx).dropdown_menu(move |menu, _, _| {
        let menu = menu.scrollable(true).max_h(px(320.));
        let offers = offers.iter().enumerate();
        offers.fold(menu, |menu, (at, (holds, label))| {
            let (chosen, shown) = (chosen.clone(), label.clone());
            let name = format!("choose {label}");
            menu.item(
                PopupMenuItem::element(move |_, _| {
                    div().relative().child(shown.clone()).named(name.clone())
                })
                .accessibility_label(label.clone())
                .checked(*holds)
                .on_click(move |_, window, cx| chosen(at, window, cx)),
            )
        })
    });
    div().relative().min_w_0().child(field).named(name)
}
/// The field of a head that looks through what is under it.
pub fn searched(name: &str, input: &Entity<InputState>, cx: &App) -> Div {
    div()
        .relative()
        .flex_none()
        .child(finder(input, cx).cleanable(true))
        .named(name)
}

/// The same as wide as the panel or the dialog it stands in.
pub fn sought(name: &str, input: &Entity<InputState>, cx: &App) -> Div {
    let icon = symbol("search").size(px(16.));
    let field = small_input(input, cx).prefix(icon).cleanable(true);
    div().relative().w_full().child(field).named(name)
}
/// One of the choices that narrow what is shown.
pub fn pill(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    on: bool,
    cx: &App,
) -> Stateful<Div> {
    let id = id.into();
    filter(id.clone(), label, on, cx).named(id)
}

/// How a run or a step stands, in its color.
pub fn state(kind: &str, cx: &App) -> Div {
    let (ground, ink) = state_colors(kind, &cx.paint());
    div()
        .flex_none()
        .px(px(8.))
        .rounded_full()
        .text_size(px(12.))
        .line_height(px(20.))
        .bg(ground)
        .text_color(ink)
        .child(cx.text(&format!("flows.state.{kind}")))
}

/// The color of the app a step is of, by its icon. What a flow does by itself has the color of flows.
pub fn color_of(icon: &str) -> Hsla {
    app_color(match icon {
        "chat" => "chat",
        "mail" => "mail",
        "calendar_month" => "calendar",
        "contacts" => "contacts",
        "folder" | "description" => "drive",
        "table" | "task_alt" => "tasks",
        "slideshow" | "assignment" | "approval" | "back_hand" => "approvals",
        "videocam" | "hub" | "database" => "meet",
        "smart_toy" | "wand_stars" | "play_arrow" | "schedule" | "notifications" | "webhook" => {
            "flows"
        }
        _ => "",
    })
}
/// An icon of a step or of an app, on a tint of its color.
pub fn mark(icon: &str, size: f32, cx: &App) -> Div {
    soft_tile(icon, color_of(icon), size, cx)
}

/// The icons of what starts a flow and of its first steps.
pub fn marks(definition: &Value, most: usize, size: f32, cx: &App) -> Div {
    let paint = cx.paint();
    let marks = words::marks(definition);
    let more = marks.len().saturating_sub(most);
    let shown = marks.into_iter().take(most).enumerate().map(|(at, icon)| {
        row()
            .gap(px(4.))
            .when(at == 1, |shown| {
                let then = symbol("chevron_right").size(px(16.));
                shown.child(then.text_color(paint.on_surface_muted))
            })
            .child(mark(icon, size, cx))
    });
    row()
        .gap(px(4.))
        .flex_none()
        .children(shown)
        .when(more > 0, |marks| {
            marks.child(
                div()
                    .text_size(px(12.))
                    .text_color(paint.on_surface_variant)
                    .child(SharedString::from(format!("+{more}"))),
            )
        })
}

/// Text as it was written, such as JSON or an address.
pub fn code(text: impl Into<SharedString>, cx: &App) -> Div {
    let paint = cx.paint();
    div()
        .w_full()
        .min_w_0()
        .px(px(12.))
        .py(px(8.))
        .rounded(px(6.))
        .bg(paint.surface_container_low)
        .font_family("Menlo")
        .text_size(px(12.))
        .child(text.into())
}

/// The head of a screen: what it is, and at the right what can be done there.
pub fn head(title: impl Into<SharedString>, actions: Vec<AnyElement>, cx: &App) -> Div {
    main_head(cx)
        .child(heading(title).flex_1())
        .children(actions)
}
/// A list under its head, from edge to edge.
pub fn listed(head: Div, narrows: Option<Div>, body: impl IntoElement) -> Div {
    column()
        .size_full()
        .child(head)
        .children(narrows.map(|narrows| {
            narrows
                .flex_none()
                .flex_wrap()
                .px(px(16.))
                .py(px(10.))
                .gap(px(8.))
        }))
        .child(
            div()
                .id("page")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(body),
        )
}
/// Cards under their head, on the ground and in the middle of it.
pub fn cards(head: Div, width: f32, content: impl IntoElement, cx: &App) -> Div {
    column().size_full().child(head).child(
        ground(cx).child(
            div()
                .id("page")
                .size_full()
                .overflow_y_scroll()
                .child(page(width).child(content)),
        ),
    )
}
