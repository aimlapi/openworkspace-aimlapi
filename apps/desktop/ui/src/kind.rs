//! What a file is, by its icon and its color: the same in every app that shows one.

use crate::{
    look::{Paints, hsla, over},
    palette::AVATARS,
    parts::symbol,
    pieces::{app_color, ink_of},
};
use gpui::{App, Hsla, Styled, px};
use gpui_component::Icon;

/// The icon of a kind, filled, and its color out of the packs' roles for files.
pub fn look(kind: &str, cx: &App) -> (&'static str, Hsla) {
    let paint = cx.paint();
    let of = |at: usize| hsla(AVATARS[at]);
    match kind {
        "folder" | "project" => ("folder-fill", over(of(7), 0.8, gpui::white())),
        "drive" => ("folder_shared-fill", paint.file_icon_document),
        "doc" => ("description-fill", paint.file_icon_document),
        "smartdoc" => ("article-fill", paint.file_icon_media),
        "sheet" => ("table-fill", paint.file_icon_sheet),
        "slide" => ("slideshow-fill", paint.file_icon_slide),
        "base" => ("database-fill", of(4)),
        "board" => ("draw-fill", of(3)),
        "pdf" => ("picture_as_pdf-fill", paint.file_icon_pdf),
        "form" => ("ballot-fill", app_color("forms")),
        "site" => ("web-fill", app_color("sites")),
        "flow" => ("account_tree-fill", of(5)),
        "image" => ("image-fill", paint.file_icon_media),
        "video" => ("movie-fill", paint.file_icon_media),
        "recording" => ("video_file-fill", paint.error),
        "audio" => ("music_note", paint.file_icon_media),
        "archive" => ("folder_zip-fill", paint.file_icon_archive),
        _ => ("draft-fill", of(7)),
    }
}
/// The same icon where it stands by itself, in a color that can be told from the ground in light and dark.
pub fn mark(kind: &str, size: f32, cx: &App) -> Icon {
    let (icon, color) = look(kind, cx);
    symbol(icon)
        .size(px(size))
        .flex_none()
        .text_color(ink_of(color, cx))
}
