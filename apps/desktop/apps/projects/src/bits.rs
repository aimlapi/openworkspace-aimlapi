//! Small parts several sections draw alike.

use gpui::{
    AnyElement, App, Div, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled,
    Window, div, prelude::*, px,
};
use gpui_component::{Sizable, button::ButtonVariants};
use ows_api::projects::project_get::Project;
use ows_ui::{
    Named, Paints, Route, Words,
    look::hsla,
    open,
    palette::AVATARS,
    parts::{Pressed, chip, column, empty, glyph, icon_button, row, small_button},
    pieces::soft_tile,
};
use serde_json::json;

use crate::{
    goal::Goal,
    sources::{self, Item},
};

/// A section of a project.
pub fn place(id: &str, section: &str) -> Route {
    Route::of(["projects", "p", id]).with("section", section)
}

/// The workspace's assistant with a new conversation that begins with these words, for a person to change and send.
pub fn assistant(words: impl Into<String>) -> Route {
    Route::of(["copilot"])
        .with("new", "1")
        .with("prompt", words)
}

/// What a project is known by at a glance: one and the same color wherever it is shown.
pub fn project_tile(id: &str, size: f32, cx: &App) -> Div {
    let sum = id
        .bytes()
        .fold(7_u32, |sum, byte| sum.wrapping_mul(31) ^ u32::from(byte));
    let color = AVATARS[sum as usize % (AVATARS.len() - 1)];
    soft_tile("folder_special", hsla(color), size, cx)
}

/// The title of a part with what leads on from it.
pub fn head(title: impl Into<SharedString>, end: impl IntoElement) -> Div {
    // Where there is no room for both, what leads on goes below the title.
    row()
        .flex_wrap()
        .justify_between()
        .gap(px(8.))
        .child(
            div()
                .max_w_full()
                .truncate()
                .text_size(px(15.))
                .line_height(px(22.))
                .font_weight(FontWeight::BOLD)
                .child(ows_ui::cut::cut(title.into())),
        )
        .child(row().flex_none().gap(px(8.)).child(end))
}
/// Nothing is here. The first sentence says so, and what follows it says what comes here, below and quieter.
pub fn nothing(icon: &str, words: SharedString, cx: &App) -> Div {
    let whole = words.trim();
    let ends = ["\u{3002}", ". "];
    let cut = ends.iter().find_map(|end| whole.split_once(end));
    let (title, lead) = match cut {
        Some((title, lead)) if !lead.trim().is_empty() => (title, Some(lead.trim().to_owned())),
        _ => (whole.trim_end_matches(['.', '\u{3002}']), None),
    };
    empty(icon, title.to_owned(), lead.map(SharedString::from), cx)
}
/// Leads to another section of the project.
pub fn leads(id: &str, section: &'static str, label: &str, cx: &App) -> impl IntoElement + use<> {
    let to = place(id, section);
    small_button(SharedString::from(format!("to {section} {label}")))
        .ghost()
        .text_color(cx.paint().primary)
        .label(cx.text(label))
        .child(glyph("chevron_right"))
        .on_click(move |_, window, cx| open(to.clone(), window, cx))
        .named(format!("to {section}"))
}
/// The way from an event to what it is connected with. One that only its calendar brings along has no such place.
pub fn event_ties(goal: &Project, event: &Item, cx: &App) -> Option<AnyElement> {
    let bound = goal.bindings.iter().any(|binding| {
        binding.resource.r#type == sources::EVENT && binding.resource.id == event.id
    });
    if !bound {
        return None;
    }
    let focus = json!([sources::EVENT, event.id]).to_string();
    let to = place(&goal.id, "graph").with("focus", focus);
    let button = icon_button(
        SharedString::from(format!("ties {}", event.id)),
        "hub",
        cx.text("projects.plan.relations"),
    );
    Some(
        button
            .xsmall()
            .on_click(move |_, window, cx| {
                cx.stop_propagation();
                open(to.clone(), window, cx);
            })
            .named(format!("ties {}", event.title))
            .into_any_element(),
    )
}
/// One line of a list: an icon or a face, what it is with something under it, and what stands at its end. With a
/// route it opens that.
pub fn line(
    name: String,
    start: impl IntoElement,
    title: impl Into<SharedString>,
    under: Option<AnyElement>,
    end: Option<AnyElement>,
    to: Option<Route>,
    cx: &App,
) -> AnyElement {
    let paint = cx.paint();
    let line = row()
        .id(SharedString::from(name.clone()))
        .relative()
        .min_h(px(44.))
        .gap(px(12.))
        // The line's ground reaches over the card's padding, so that its words begin where the title does.
        .mx(px(-8.))
        .px(px(8.))
        .py(px(4.))
        .rounded(px(6.))
        .child(
            row()
                .flex_none()
                .w(px(24.))
                .justify_center()
                .text_color(paint.on_surface_variant)
                .child(start),
        )
        .child(
            column()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(ows_ui::cut::cut(title.into())))
                .children(under),
        )
        .children(end.map(|end| row().flex_none().gap(px(6.)).child(end)));
    let line = match to {
        Some(to) => line
            .pressed(paint.focus_ring)
            .hover(|line| line.bg(paint.state_hover))
            .on_click(move |_, window: &mut Window, cx: &mut App| open(to.clone(), window, cx)),
        None => line,
    };
    line.named(name).into_any_element()
}
/// Words in the small type, in a color that says how it stands.
pub fn small(text: impl Into<SharedString>, urgent: bool, cx: &App) -> Div {
    let paint = cx.paint();
    div()
        .text_size(px(12.))
        .line_height(px(18.))
        .truncate()
        .text_color(if urgent {
            paint.error
        } else {
            paint.on_surface_variant
        })
        .child(ows_ui::cut::cut(text.into()))
}
pub fn plain_chip(text: impl Into<SharedString>, cx: &App) -> Div {
    let paint = cx.paint();
    chip(text, paint.surface_container_high, paint.on_surface_variant)
}
/// How a request stands, in the color that says it at a glance.
pub fn request_chip(status: &str, cx: &App) -> Div {
    let paint = cx.paint();
    let (ground, ink) = match status {
        "approved" => (paint.success_container, paint.on_success_container),
        "declined" => (paint.error_container, paint.on_error_container),
        "returned" => (paint.warning_container, paint.on_warning_container),
        "pending" => (paint.primary_container, paint.on_primary_container),
        _ => (paint.surface_container_high, paint.on_surface_variant),
    };
    chip(
        cx.text(&format!("projects.approval.state.{status}")),
        ground,
        ink,
    )
}

/// Gives the schedule or the graph the whole window, and takes it back.
pub fn wide_button(
    goal: &Entity<Goal>,
    expand: &str,
    collapse: &str,
    cx: &App,
) -> impl IntoElement + use<> {
    let (goal, wide) = (goal.clone(), goal.read(cx).wide);
    let (icon, label) = if wide {
        ("fullscreen_exit", collapse)
    } else {
        ("fullscreen", expand)
    };
    icon_button("wide", icon, cx.text(label))
        .on_click(move |_, _, cx| goal.update(cx, |goal, cx| goal.widen(!wide, cx)))
        .named("wide")
}
