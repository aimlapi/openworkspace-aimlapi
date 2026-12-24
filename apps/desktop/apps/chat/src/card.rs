//! Files in messages and lists: pictures as they are, everything else as a card, and what can be done with them.

use crate::{marks, resource, viewer, wire::Attachment};
use gpui::{
    AnyElement, App, ClickEvent, Div, Img, IntoElement, ParentElement, SharedString, Stateful,
    Styled, Window, div, prelude::*, px,
};
use gpui_component::tooltip::Tooltip;
use ows_api::chat;
use ows_client::transfer;
use ows_ui::{
    Named, Paints, Route, Words, Workspace, files, open,
    parts::{column, lifted, quiet, row, tiny_icon_button, toast, toast_problem},
    picture::picture,
    when, work,
};
use std::path::Path;

/// Where a file opens: in the app that shows it.
pub fn route_of(file: &str, kind: &str) -> Route {
    if kind == "folder" {
        Route::of(["drive", "folder", file])
    } else {
        Route::of(["file", file])
    }
}
fn has(file: &chat::message_get::File) -> bool {
    file.state == "ok"
}
pub fn name_of(file: &chat::message_get::File, cx: &App) -> SharedString {
    let name = file.name.clone().map(SharedString::from);
    name.unwrap_or_else(|| cx.text("chat.file.unavailable"))
}
fn is_upload(file: &chat::message_get::File) -> bool {
    file.kind.as_deref() == Some("upload")
}
/// The path of a file's picture, where it is one.
pub fn picture_of(file: &chat::message_get::File) -> Option<String> {
    let kind = file.media_type.as_deref().unwrap_or_default();
    let is_picture = has(file) && is_upload(file) && kind.starts_with("image/");
    is_picture.then(|| {
        file.preview
            .clone()
            .unwrap_or_else(|| transfer::content_of(&file.id))
    })
}
/// Whether a file is sound that was attached, which is played where it stands.
pub fn is_sound(file: &chat::message_get::File) -> bool {
    let kind = file.media_type.as_deref().unwrap_or_default();
    has(file) && is_upload(file) && kind.starts_with("audio/")
}
/// What kind of file it is, and how large.
pub fn about(file: &chat::message_get::File, cx: &App) -> SharedString {
    if !has(file) {
        return cx.text("chat.file.noAccess");
    }
    let kind = format!("chat.kind.{}", file.kind.as_deref().unwrap_or("upload"));
    let kind = cx
        .language()
        .text_if(&kind)
        .unwrap_or_else(|| cx.text("chat.kind.upload"));
    match file.size {
        Some(size) if is_upload(file) => {
            format!("{kind} \u{b7} {}", when::size(size as i64)).into()
        }
        _ => kind,
    }
}

/// Saves a file on this computer, where the person says.
pub fn save(id: &str, name: &str, window: &mut Window, cx: &mut App) {
    let id = id.to_owned();
    let api = Workspace::of(cx).api.clone();
    // The question where to save belongs to a view of its own: a card has none. The answer holds on to it, for
    // nobody else does.
    let keeper = cx.new(|_| Keeper);
    let kept = keeper.clone();
    keeper.update(cx, |_, cx| {
        files::place(name, window, cx, move |_, to, window, cx| {
            let saved = work::aside(move || {
                let route = transfer::content_of(&id);
                transfer::download(&api, &route, Path::new(&to), |_, _| true)
            });
            cx.spawn_in(window, async move |_, cx| {
                let Ok(answer) = saved.await else { return };
                let _ = cx.update(|window, cx| match answer {
                    Ok(_) => toast(cx.text("chat.file.saved"), window, cx),
                    Err(error) => toast_problem(&error, window, cx),
                });
                drop(kept);
            })
            .detach();
        });
    });
}
struct Keeper;

/// What a click on a file does: a picture or a text is shown here, everything else opens in the app it belongs to.
fn open_file(file: &chat::message_get::File, window: &mut Window, cx: &mut App) {
    let name = name_of(file, cx);
    let kind = file.media_type.as_deref();
    if has(file) && is_upload(file) && viewer::shows(&name, kind) {
        viewer::show(&file.id, name, kind, window, cx);
    } else if has(file) {
        open(
            route_of(&file.id, file.kind.as_deref().unwrap_or_default()),
            window,
            cx,
        );
    }
}

/// A file as a line: its icon, its name and what is known of it. A click opens it.
pub fn line(file: &chat::message_get::File, lead: SharedString, cx: &App) -> Stateful<Div> {
    let name = name_of(file, cx);
    let opened = file.clone();
    let there = has(file);
    let icon = resource::icon(&card_of(file), 20., cx);
    let saves = (there && is_upload(file)).then(|| save_button(file, cx));
    row()
        .id(SharedString::from(format!("file {} {lead}", file.id)))
        .relative()
        .w_full()
        .gap(px(12.))
        .px(px(16.))
        .py(px(6.))
        .when(there, |line| {
            line.cursor_pointer()
                .hover(|line| line.bg(cx.paint().state_hover))
                .on_click(move |_: &ClickEvent, window, cx| open_file(&opened, window, cx))
        })
        .child(icon)
        .child(
            column()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(ows_ui::cut::cut(name.clone())))
                .child(quiet(lead, cx).truncate()),
        )
        .children(saves)
}
fn save_button(file: &chat::message_get::File, cx: &App) -> AnyElement {
    let (saved, name) = (file.id.clone(), name_of(file, cx));
    let named = format!("save {name}");
    tiny_icon_button(
        SharedString::from(format!("save {}", file.id)),
        "download",
        cx.text("chat.media.download"),
    )
    .on_click(move |_, window, cx| {
        cx.stop_propagation();
        save(&saved, &name, window, cx);
    })
    .named(named)
    .into_any_element()
}

/// Says of a file that a model made something in it.
fn machine_mark(file: &Attachment, cx: &App) -> Option<AnyElement> {
    let means = cx.text("chat.aiDisclosure.fileMeans");
    file.machine_made().then(|| {
        let mark = marks::note(cx.text("chat.aiDisclosure.containsAi"), cx)
            .bg(cx.paint().secondary_container)
            .text_color(cx.paint().on_secondary_container)
            .id("machine-made")
            .relative()
            .tooltip(move |window, cx| Tooltip::new(means.clone()).build(window, cx))
            .named("machine-made");
        row().child(mark).into_any_element()
    })
}

/// A picture in its own proportions, as large as it is and no larger than `most`.
fn fitted(path: &str, most: (f32, f32), window: &mut Window, cx: &mut App) -> Option<Img> {
    let (wide, high) = resource::size_of(path, window, cx)?;
    let share = (most.0 / wide).min(most.1 / high).min(1.);
    let shown = picture(path, window, cx)?;
    Some(shown.w(px(wide * share)).h(px(high * share)))
}

/// What the card says of a file that has none of its own.
fn card_of(file: &chat::message_get::File) -> chat::message_get::Card {
    if let Some(card) = &file.card {
        return card.clone();
    }
    let mut card = chat::message_get::Card::default();
    card.r#ref.r#type = "drive.file".into();
    card.r#ref.id = file.id.clone();
    card.state = file.state.clone();
    card.name = file.name.clone();
    card.kind = file.kind.clone();
    card
}

/// A file as it stands in a message, alone or among others.
pub fn draw(
    file: &Attachment,
    access: Option<AnyElement>,
    among: bool,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let paint = cx.paint();
    let name = name_of(file, cx);
    let opened = file.clone();
    if let Some(path) = picture_of(file) {
        let shown = fitted(&path, (400., 240.), window, cx);
        let shown = match shown {
            Some(picture) => div().child(picture.rounded(px(12.))),
            None => div()
                .w(px(240.))
                .h(px(160.))
                .rounded(px(12.))
                .bg(paint.surface_container),
        };
        // What can be done with it lies on it, and is seen while the pointer is there.
        let tools = row()
            .absolute()
            .top(px(8.))
            .right(px(8.))
            .rounded(px(6.))
            .bg(paint.surface)
            .shadow(lifted())
            .opacity(0.)
            .group_hover("picture", |tools| tools.opacity(1.))
            .child(save_button(file, cx));
        let notes = machine_mark(file, cx);
        return column()
            .id(SharedString::from(format!("picture {}", file.id)))
            .relative()
            .items_start()
            .gap(px(4.))
            .child(
                div()
                    .id("grow")
                    .group("picture")
                    .relative()
                    .cursor_pointer()
                    .child(shown)
                    .child(tools)
                    .tooltip({
                        let name = name.clone();
                        move |window, cx| Tooltip::new(name.clone()).build(window, cx)
                    })
                    .on_click(move |_, window, cx| open_file(&opened, window, cx)),
            )
            .children(notes)
            .children(access)
            .named(format!("picture {name}"))
            .into_any_element();
    }
    let card = card_of(file);
    let id = SharedString::from(format!("file {}", file.id));
    let named = format!("file {name}");
    if !has(file) {
        return div()
            .relative()
            .child(resource::shut(&card, id, None, cx))
            .named(named)
            .into_any_element();
    }
    let size = file.size.filter(|_| is_upload(file));
    let more = resource::Beside {
        among,
        access,
        notes: machine_mark(file, cx).into_iter().collect(),
        tools: is_upload(file)
            .then(|| save_button(file, cx))
            .into_iter()
            .collect(),
        size: size.map(|size| when::size(size as i64).into()),
    };
    resource::draw(
        &card,
        id,
        named,
        more,
        move |_, window, cx| open_file(&opened, window, cx),
        window,
        cx,
    )
}
