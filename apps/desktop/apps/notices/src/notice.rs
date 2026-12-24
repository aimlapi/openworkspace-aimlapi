//! One attention item as it stands in the list, and the parts of it the card and the details show too.

use crate::words::{app, text, title, waits};
use gpui::{AnyElement, App, Div, FontWeight, Hsla, SharedString, div, prelude::*, px};
use ows_api::notifications::attention_list::{Item, PersonalAgent};
use ows_ui::{
    Named, Paints, When, Words,
    parts::{chip, column, quiet, row, symbol},
    people::{self, person},
    pieces::{app_color, soft_tile, tile},
};

/// The picture of an app that tells people something.
fn icon(app: &str) -> &'static str {
    match app {
        "admin" => "admin_panel_settings",
        "approvals" => "approval",
        "automation" => "account_tree",
        "calendar" => "calendar_month",
        "chat" => "chat",
        "copilot" => "smart_toy",
        "drive" | "exchange" => "folder",
        "forms" => "list_alt",
        "knowledge" => "menu_book",
        "mail" => "mail",
        "meet" | "minutes" | "recording" => "videocam",
        "office" => "description",
        "projects" => "assignment",
        "requests" | "identity" => "verified_user",
        "sites" => "web",
        "todos" => "task_alt",
        _ => "notifications",
    }
}

pub fn agent_face(agent: &PersonalAgent, size: f32) -> impl IntoElement + use<> {
    let face = agent.face.as_ref();
    let face = face.and_then(|face| {
        Some(people::Face {
            shape: face.shape.clone()?,
            color: face.color.clone()?,
            eyes: face.eyes.clone()?,
        })
    });
    people::agent(&agent.id, agent.name.clone(), face, &agent.state, size)
}

/// An app's own color. Some apps are told by another name than the one they are opened by.
fn color(app: &str) -> Hsla {
    app_color(match app {
        "automation" => "flows",
        "office" | "exchange" => "drive",
        "minutes" | "recording" => "meet",
        "requests" | "identity" => "security",
        "todos" => "tasks",
        app => app,
    })
}

/// Who or what tells: the person's agent, whoever did it, or the app.
pub fn face(item: &Item, size: f32, cx: &App) -> AnyElement {
    if let Some(agent) = &item.personal_agent {
        return agent_face(agent, size).into_any_element();
    }
    if let Some(actor) = &item.actor {
        let picture = actor.picture.clone();
        return person(&actor.id, actor.name.clone(), picture, size, cx).into_any_element();
    }
    soft_tile(icon(&item.app), color(&item.app), size, cx).into_any_element()
}
/// The same for a row: whoever did it carries the mark of the app it was done in.
fn marked_face(item: &Item, cx: &App) -> AnyElement {
    let face = face(item, 36., cx);
    if item.personal_agent.is_none() && item.actor.is_none() {
        return face;
    }
    let mark = tile(icon(&item.app), color(&item.app), 16.);
    div()
        .relative()
        .flex_none()
        .size(px(36.))
        .child(face)
        .child(
            div()
                .absolute()
                .bottom(px(-4.))
                .right(px(-4.))
                .p(px(1.5))
                .rounded(px(6.))
                .bg(cx.paint().surface)
                .child(mark.rounded(px(4.))),
        )
        .into_any_element()
}
/// A picture on a quiet ground, for what is no person.
pub fn mark(icon: &str, size: f32, cx: &App) -> Div {
    let paint = cx.paint();
    row()
        .flex_none()
        .justify_center()
        .size(px(size))
        .rounded(px(if size < 30. { 6. } else { 8. }))
        .bg(paint.surface_container_high)
        .text_color(paint.on_surface_variant)
        .child(symbol(icon).size(px(size * 0.6)))
}

/// How much it presses: urgent and important are said, and the rest is not.
pub fn level(item: &Item, cx: &App) -> Option<Div> {
    let paint = cx.paint();
    let (label, ground, ink) = match item.level.as_str() {
        "P0" => ("urgent", paint.error_container, paint.on_error_container),
        "P1" => (
            "important",
            paint.warning_container,
            paint.on_warning_container,
        ),
        _ => return None,
    };
    Some(chip(
        cx.text(&format!("notices.attention.{label}")),
        ground,
        ink,
    ))
}
/// A quiet word beside it.
pub fn note(text: impl Into<SharedString>, cx: &App) -> Div {
    let paint = cx.paint();
    chip(text, paint.surface_container, paint.on_surface_variant)
}
pub fn behalf(item: &Item, cx: &App) -> Option<Div> {
    let name = item.on_behalf_of_user_name.as_deref()?;
    let said = cx.text_with("notices.attention.onBehalfOf", &[("name", name.into())]);
    Some(note(said, cx))
}

/// What stands in a row of the list, without what can be done with it. That takes the place of the time while the
/// pointer is over the row, which is what `group` names.
pub fn body(item: &Item, group: &SharedString, cx: &App) -> Div {
    let paint = cx.paint();
    let language = cx.language();
    let new = item.read_at.is_none();
    let from: SharedString = match &item.personal_agent {
        Some(agent) => agent.name.clone().into(),
        None => app(language, &item.app),
    };
    let said = match &item.body {
        Some(body) => format!("{from} \u{b7} {}", text(language, item, body)).into(),
        None => from,
    };
    let ended = !waits(&item.state) && item.state != "dismissed";
    let state = ended.then(|| {
        let state = format!("notices.attention.state.{}", item.state);
        note(cx.text(&state), cx)
            .relative()
            .named(format!("state {}", item.state))
    });
    let title = div()
        .min_w_0()
        // Medium cannot be told from regular in Chinese letters, and what is new has to stand out.
        .when(new, |title| title.font_weight(FontWeight::SEMIBOLD))
        .line_clamp(2)
        .text_ellipsis()
        .child(title(language, item));
    let marks = row()
        .flex_none()
        .gap(px(4.))
        .children(level(item, cx))
        .children(behalf(item, cx))
        .children(state);
    // The mark and the time each have a column of their own, whatever the time says.
    let dot = div().flex_none().size(px(8.)).rounded_full();
    let when = row()
        .flex_none()
        .h(px(20.))
        .gap(px(8.))
        .group_hover(group.clone(), |when| when.invisible())
        .child(dot.when(new, |dot| dot.bg(paint.primary)))
        .child(
            row()
                .min_w(px(56.))
                .justify_end()
                .child(quiet(cx.short(item.at as i64), cx)),
        );
    row()
        .flex_1()
        .min_w_0()
        .items_start()
        .gap(px(12.))
        .child(marked_face(item, cx))
        .child(
            column()
                .flex_1()
                .min_w_0()
                .child(title)
                .child(quiet(said, cx).line_clamp(2).text_ellipsis()),
        )
        // What presses is found in one place on all rows.
        .child(marks.h(px(20.)))
        .child(when)
}
