//! The card of a file or of another thing of the workspace, as a message carries it: what it is called, how it looks,
//! whose it is and what happened in it since the person saw it last. It has the measures of the page's
//! (`platform/client-core/src/resource-card.css`).

use crate::wire::Post;
use gpui::{
    AnyElement, App, AvailableSpace, ClickEvent, Div, FontWeight, Hsla, IntoElement, ObjectFit,
    ParentElement, SharedString, Styled, Window, div, prelude::*, px,
};
use ows_api::chat::message_get::Card;
use ows_ui::{
    Named, Paints, Route, Words, Workspace, beside,
    look::hsla,
    palette::AVATARS,
    parts::{Parts, column, quiet, row, symbol, tiny_icon_button, toast},
    people,
    picture::picture,
    pieces::{app_color, ink_of, soft_tile},
    route,
};

/// How wide a card is that stands alone, and how high the picture in it.
const WIDE: f32 = 440.;
const HIGH: f32 = 280.;
/// Several cards share a line as wide as this, none of them narrower than that.
pub const LINE: f32 = 896.;
const NARROW: f32 = 210.;
const LOW: f32 = 160.;

/// What a person can do on a card, and what they read on it beside what every card says.
#[derive(Default)]
pub struct Beside {
    /// It is one of several, which stand side by side.
    pub among: bool,
    /// Who of the conversation may open it, at the end of the line about its owner.
    pub access: Option<AnyElement>,
    /// Under everything else, such as that a model made something in it.
    pub notes: Parts,
    /// In the head, seen while the pointer is on the card.
    pub tools: Parts,
    /// At the end of the head: how large a file is.
    pub size: Option<SharedString>,
}

/// Whether a card stands for something in Drive.
pub fn is_file(card: &Card) -> bool {
    card.r#ref.r#type.starts_with("drive.")
}

/// The icon of a thing and its color, by what it is and, where it was uploaded, by what its name ends in.
fn look(card: &Card, name: &str, cx: &App) -> (&'static str, Hsla) {
    let paint = cx.paint();
    let module = card.r#ref.r#type.split('.').next().unwrap_or_default();
    let kind = card.kind.as_deref().unwrap_or_default();
    match kind {
        "doc" => ("description-fill", paint.file_icon_document),
        "smartdoc" => ("article-fill", paint.file_icon_media),
        "sheet" => ("table-fill", paint.file_icon_sheet),
        "slide" => ("slideshow-fill", paint.file_icon_slide),
        "base" => ("database-fill", hsla(AVATARS[4])),
        "board" => ("draw-fill", hsla(AVATARS[3])),
        "pdf" => ("picture_as_pdf-fill", paint.file_icon_pdf),
        "form" => ("ballot-fill", app_color("forms")),
        "site" => ("web-fill", app_color("sites")),
        "folder" => ("folder-fill", hsla(AVATARS[7])),
        "meeting" | "call" => ("videocam-fill", app_color("meet")),
        "message" | "conversation" | "thread" => ("chat-fill", app_color("chat")),
        "task" | "todo" => ("task_alt-fill", app_color("tasks")),
        "event" => ("calendar_month-fill", app_color("calendar")),
        _ if is_file(card) => uploaded(name, cx),
        _ => ("link", app_color(module)),
    }
}
fn uploaded(name: &str, cx: &App) -> (&'static str, Hsla) {
    let paint = cx.paint();
    let end = name.rsplit_once('.').map(|(_, end)| end.to_lowercase());
    match end.as_deref().unwrap_or_default() {
        "docx" | "doc" | "odt" | "rtf" | "txt" | "md" | "log" => {
            ("description-fill", paint.file_icon_document)
        }
        "xlsx" | "xls" | "ods" | "csv" | "tsv" => ("table-fill", paint.file_icon_sheet),
        "pptx" | "ppt" | "odp" | "key" => ("slideshow-fill", paint.file_icon_slide),
        "pdf" => ("picture_as_pdf-fill", paint.file_icon_pdf),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "svg" | "heic" | "bmp" => {
            ("image-fill", paint.file_icon_media)
        }
        "mp4" | "mov" | "webm" | "m4v" => ("movie-fill", paint.file_icon_media),
        "zip" | "gz" | "tgz" | "tar" | "rar" | "7z" => ("folder_zip-fill", paint.file_icon_archive),
        _ => ("draft-fill", hsla(AVATARS[7])),
    }
}

/// The frame every card has, and the room it takes among others.
pub fn frame(id: SharedString, among: bool, cx: &App) -> gpui::Stateful<Div> {
    let paint = cx.paint();
    column()
        .id(id)
        .group(CARD)
        .relative()
        .map(|card| match among {
            true => card
                .flex_grow(1.)
                .flex_basis(px(NARROW))
                .min_w(px(NARROW))
                .max_w(px(WIDE)),
            false => card.w(px(WIDE)).max_w_full(),
        })
        .bg(paint.surface)
        .border_1()
        .border_color(paint.outline_variant)
        .rounded(px(12.))
}
/// What the parts of a card that appear under the pointer listen to.
const CARD: &str = "resource";
/// A line of cards.
pub fn side_by_side(cards: Parts) -> Div {
    row()
        .w_full()
        .max_w(px(LINE))
        .flex_wrap()
        .items_start()
        .gap(px(8.))
        .children(cards)
}

/// A card of something the person can open. `named` is what a program finds it by.
pub fn draw(
    card: &Card,
    id: SharedString,
    named: String,
    more: Beside,
    opens: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let paint = cx.paint();
    let name = SharedString::from(card.name.clone().unwrap_or_default());
    let (icon, color) = look(card, &name, cx);
    let well = well(card, (icon, color), more.among, window, cx);
    let bare = well.is_none();
    let title = div()
        .flex_1()
        .min_w_0()
        .truncate()
        .font_weight(FontWeight::SEMIBOLD)
        .group_hover(CARD, |title| title.underline())
        .child(ows_ui::cut::cut(name));
    let copy = card.url.clone().map(|url| copy_link(&url, cx));
    let tools: Parts = more.tools.into_iter().chain(copy).collect();
    // They keep their room, so that the name does not move when they appear.
    let tools = (!tools.is_empty()).then(|| {
        row()
            .gap(px(2.))
            .my(px(-2.))
            .flex_none()
            .opacity(0.)
            .group_hover(CARD, |tools| tools.opacity(1.))
            .children(tools)
    });
    let head = row()
        .gap(px(10.))
        .px(px(12.))
        .py(px(10.))
        .child(
            symbol(icon)
                .size(px(20.))
                .flex_none()
                .text_color(ink_of(color, cx)),
        )
        .child(title)
        // What has a picture shows how much there is by it.
        .children(
            more.size
                .filter(|_| bare)
                .map(|size| quiet(size, cx).flex_none()),
        )
        .children(tools);
    let mut lines: Parts = owner(card, more.access, cx).into_iter().collect();
    lines.extend(activity(card, cx));
    lines.extend(more.notes);
    let about = (!lines.is_empty()).then(|| {
        column()
            .gap(px(6.))
            .px(px(12.))
            .pt(px(if bare { 0. } else { 10. }))
            .pb(px(12.))
            .children(lines)
    });
    frame(id, more.among, cx)
        .cursor_pointer()
        .hover(|card| card.border_color(paint.outline))
        .on_click(opens)
        .child(head)
        .children(well)
        .children(about)
        .children(summarize(card, cx))
        .named(named)
        .into_any_element()
}

/// The first page of a document, or its icon on a quiet ground while there is no picture of it.
fn well(
    card: &Card,
    (icon, color): (&str, Hsla),
    among: bool,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let paint = cx.paint();
    let whole = card.cover.as_ref()?.whole == Some(true);
    let whole = whole || among && card.kind.as_deref() == Some("sheet");
    let shown = drawn_cover(card, whole, window, cx).unwrap_or_else(|| {
        row()
            .size_full()
            .justify_center()
            .child(soft_tile(icon, color, 56., cx))
            .into_any_element()
    });
    let well = div()
        .h(px(if among { LOW } else { HIGH }))
        .mx(px(12.))
        .flex()
        .flex_col()
        .rounded(px(8.))
        .border_1()
        .border_color(paint.outline_variant)
        .bg(paint.surface_container)
        .overflow_hidden()
        .child(shown);
    Some(well.into_any_element())
}

/// The picture of a card, as wide as its place. The top of a page says more than its middle: what does not fit is cut
/// off below.
pub fn cover(card: &Card, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    drawn_cover(card, false, window, cx)
}
fn drawn_cover(card: &Card, whole: bool, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
    let cover = card.cover.as_ref()?;
    let id = route::encode(&card.r#ref.id);
    let saved = cover.saved_at.unwrap_or_default();
    let path = cover
        .image
        .clone()
        .unwrap_or_else(|| format!("/workspace-api/files/{id}/cover?v={saved}"));
    let shown = picture(&path, window, cx)?;
    Some(match whole {
        true => shown
            .size_full()
            .object_fit(ObjectFit::Contain)
            .into_any_element(),
        false => {
            let (wide, high) = size_of(&path, window, cx)?;
            let place = div().w_full().flex_none().aspect_ratio(wide / high);
            // The frame around it cuts its corners off straight.
            let shown = shown.size_full().rounded_t(px(7.));
            place.child(shown).into_any_element()
        }
    })
}
/// How large a picture is by itself. Only the drawn one knows: a frame that is given a largest size alone keeps empty
/// bands beside it.
pub fn size_of(path: &str, window: &mut Window, cx: &mut App) -> Option<(f32, f32)> {
    let mut drawn = picture(path, window, cx)?.into_any_element();
    let size = drawn.layout_as_root(AvailableSpace::min_size(), window, cx);
    let (wide, high) = (f32::from(size.width), f32::from(size.height));
    (wide >= 1. && high >= 1.).then_some((wide, high))
}
/// The icon of what a card stands for, in its color.
pub fn icon(card: &Card, size: f32, cx: &App) -> AnyElement {
    let (icon, color) = look(card, card.name.as_deref().unwrap_or_default(), cx);
    let icon = symbol(icon).size(px(size)).flex_none();
    icon.text_color(ink_of(color, cx)).into_any_element()
}

/// Whose it is, what the person may do with it, and who else can open it.
fn owner(card: &Card, access: Option<AnyElement>, cx: &App) -> Option<AnyElement> {
    let owner = card.owner.as_ref();
    let owner = owner.filter(|owner| owner.is_caller || !owner.name.is_empty());
    if owner.is_none() && access.is_none() {
        return None;
    }
    let words = owner.map(|owner| {
        if owner.is_caller {
            return cx.text("chat.card.ownerYou");
        }
        let name = cx.text_with("chat.card.ownerOther", &[("name", (&owner.name).into())]);
        let role = card.reader.as_ref().map(|reader| &reader.role);
        let role = role.and_then(|role| cx.language().text_if(&format!("chat.card.role.{role}")));
        match role {
            Some(role) => format!("{name} \u{b7} {role}").into(),
            None => name,
        }
    });
    let face = owner.map(|owner| {
        let (name, picture) = (owner.name.clone(), owner.avatar.clone());
        people::person(&owner.id, name, picture, 20., cx)
    });
    // Beside a narrow card's owner there is no room for the control: it goes under it.
    let line = row()
        .min_w_0()
        .flex_wrap()
        .gap_x(px(8.))
        .gap_y(px(6.))
        .children(words.map(|words| {
            row()
                .flex_1()
                .min_w(px(120.))
                .gap(px(8.))
                .children(face)
                .child(quiet(words, cx).min_w_0().truncate())
        }))
        .children(access);
    Some(line.into_any_element())
}

/// What happened in it since the person opened it.
fn activity(card: &Card, cx: &App) -> Option<AnyElement> {
    let activity = card.activity.as_ref().filter(|at| at.saved_at > 0)?;
    let words = match (activity.opened_at, &activity.last_editor_name) {
        (None, _) => cx.text("chat.card.activity.neverOpened"),
        (Some(opened), _) if activity.saved_at <= opened => cx.text("chat.card.activity.noChanges"),
        (Some(_), Some(name)) => {
            cx.text_with("chat.card.activity.editedBy", &[("name", name.into())])
        }
        (Some(_), None) => cx.text("chat.card.activity.edited"),
    };
    let icon = symbol("history")
        .size(px(16.))
        .flex_none()
        .mx(px(2.))
        .text_color(cx.paint().on_surface_variant);
    let line = row().min_w_0().gap(px(8.)).child(icon);
    let line = line.child(quiet(words, cx).min_w_0().truncate());
    Some(line.into_any_element())
}

/// Brings the file to the assistant, with the question what stands in it. The person sends it there.
fn summarize(card: &Card, cx: &App) -> Option<AnyElement> {
    if card.summarize != Some(true) || !Workspace::of(cx).has("copilot") {
        return None;
    }
    let paint = cx.paint();
    let words = cx.text("chat.card.summarizeFile");
    let place = Route::of(["copilot"])
        .with("new", "1")
        .with("file", card.r#ref.id.clone())
        .with("prompt", words.to_string());
    let button = row()
        .id(SharedString::from(format!("summarize {}", card.r#ref.id)))
        .role(gpui::Role::Button)
        .aria_label(words.clone())
        .tab_index(0)
        .relative()
        .h(px(28.))
        .px(px(12.))
        .gap(px(6.))
        .rounded(px(14.))
        .bg(paint.secondary_container)
        .text_color(paint.on_secondary_container)
        .text_size(px(13.))
        .font_weight(FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|button| button.opacity(0.85))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            beside::ask(place.clone(), window, cx);
        })
        .child(symbol("wand_stars").size(px(16.)))
        .child(words)
        .named(format!(
            "summarize {}",
            card.name.as_deref().unwrap_or_default()
        ));
    let foot = row().px(px(12.)).pb(px(12.)).child(button);
    Some(foot.into_any_element())
}

/// Copies where something is.
pub fn copy_link(url: &str, cx: &App) -> AnyElement {
    let link = url.to_owned();
    let label = cx.text("chat.copyLink");
    tiny_icon_button(
        SharedString::from(format!("copy {url}")),
        "content_copy",
        label,
    )
    .on_click(move |_, window, cx| {
        cx.stop_propagation();
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(link.clone()));
        toast(cx.text("chat.linkCopied"), window, cx);
    })
    .into_any_element()
}

/// The card of something the person cannot open, or that is gone: what is so, and what they can do about it.
pub fn shut(card: &Card, id: SharedString, ask: Option<AnyElement>, cx: &App) -> AnyElement {
    let paint = cx.paint();
    let (icon, words) = match (card.state.as_str(), &card.name) {
        ("restricted", _) => ("lock", cx.text("chat.card.restricted")),
        ("trashed", Some(name)) => (
            "delete",
            cx.text_with("chat.card.trashed", &[("name", name.into())]),
        ),
        ("trashed", None) => ("delete", cx.text("chat.card.trashedUnnamed")),
        _ => ("draft", cx.text("chat.card.deleted")),
    };
    let line = row()
        .gap(px(10.))
        .px(px(14.))
        .py(px(10.))
        .min_h(px(44.))
        .text_size(px(13.))
        .text_color(paint.on_surface_variant)
        .child(symbol(icon).size(px(20.)).flex_none())
        .child(div().flex_1().min_w_0().child(words))
        .children(ask);
    frame(id, false, cx)
        .child(line)
        .named("link closed")
        .into_any_element()
}

/// Whether the cards of a message stand side by side: several files do, on one line as long as they fit.
pub fn are_among(post: &Post) -> bool {
    let links = post.links.iter().flatten().filter(|card| is_file(card));
    let files = post.files.iter();
    let files = files.filter(|file| crate::card::picture_of(file).is_none());
    links.count() + files.count() > 1
}
