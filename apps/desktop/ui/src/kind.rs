//! What a file is, by its icon and its color: the same in every app that shows one.

use crate::{
    look::{Paints, hsla, over},
    palette::AVATARS,
    parts::symbol,
    pieces::{app_color, ink_of},
};
use gpui::{App, Hsla, Styled, px};
use gpui_component::Icon;

/// What an uploaded file is, by the end of its name.
const UPLOADS: [(&str, &[&str]); 8] = [
    ("doc", &["doc", "docx", "odt", "rtf", "md", "txt", "log"]),
    ("sheet", &["xls", "xlsx", "ods", "csv", "tsv"]),
    ("slide", &["ppt", "pptx", "odp", "key"]),
    ("pdf", &["pdf"]),
    (
        "image",
        &[
            "png", "jpg", "jpeg", "gif", "webp", "svg", "heic", "avif", "bmp",
        ],
    ),
    ("video", &["mp4", "m4v", "mov", "webm", "mkv", "avi"]),
    (
        "audio",
        &["mp3", "m4a", "wav", "ogg", "opus", "aac", "flac"],
    ),
    ("archive", &["zip", "tar", "gz", "tgz", "7z", "rar"]),
];

/// The kind of a file: the workspace's own, and for one that was uploaded what its name ends in.
pub fn of<'a>(kind: &'a str, name: &str) -> &'a str {
    if !matches!(kind, "" | "upload" | "file") {
        return kind;
    }
    let end = name.rsplit_once('.').map(|(_, end)| end.to_lowercase());
    let end = end.unwrap_or_default();
    let known = UPLOADS
        .iter()
        .find(|(_, ends)| ends.contains(&end.as_str()));
    known.map_or("file", |(kind, _)| kind)
}
/// The same for a file that has a media type beside its name.
pub fn of_media(media: &str, name: &str) -> &'static str {
    match (of("", name), media.split('/').next()) {
        ("file", _) if media == "application/pdf" => "pdf",
        ("file", Some("image")) => "image",
        ("file", Some("video")) => "video",
        ("file", Some("audio")) => "audio",
        ("file", Some("text")) => "doc",
        (kind, _) => kind,
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_upload_is_what_its_name_says() {
        assert_eq!(of("upload", "Budget 2026.XLSX"), "sheet");
        assert_eq!(of("", "campus.jpeg"), "image");
        assert_eq!(of("upload", "notes"), "file");
        assert_eq!(of("smartdoc", "Plan.pdf"), "smartdoc");
    }
    #[test]
    fn a_media_type_helps_where_the_name_does_not() {
        assert_eq!(of_media("application/pdf", "invoice"), "pdf");
        assert_eq!(of_media("audio/mpeg", "memo"), "audio");
        assert_eq!(of_media("application/octet-stream", "plan.docx"), "doc");
        assert_eq!(of_media("application/octet-stream", "plan"), "file");
    }
}
