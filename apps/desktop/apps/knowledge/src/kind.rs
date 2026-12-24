//! What a file that was found is, by its icon, its color and its name.

use gpui::{App, Hsla, SharedString};
use ows_ui::{
    Paints, Words,
    look::hsla,
    palette::AVATARS,
    pieces::{app_color, ink_of},
};

/// The kinds of files that were uploaded, by how their names end.
const UPLOADS: [(&str, &[&str]); 8] = [
    ("doc", &["doc", "docx", "odt", "rtf", "md", "txt"]),
    ("sheet", &["xls", "xlsx", "ods", "csv", "tsv"]),
    ("slide", &["ppt", "pptx", "odp"]),
    ("pdf", &["pdf"]),
    (
        "image",
        &["png", "jpg", "jpeg", "gif", "webp", "svg", "heic", "avif"],
    ),
    ("video", &["mp4", "mov", "webm", "mkv", "avi"]),
    ("audio", &["mp3", "m4a", "wav", "ogg", "flac"]),
    ("archive", &["zip", "tar", "gz", "7z", "rar"]),
];
const NAMED: [&str; 15] = [
    "archive", "audio", "base", "board", "doc", "flow", "folder", "form", "image", "pdf", "sheet",
    "site", "slide", "smartdoc", "video",
];

/// The kind of a file. One that was uploaded is told by its name.
pub fn of(kind: &str, name: &str) -> String {
    if kind != "upload" {
        return kind.to_owned();
    }
    let end = name.rsplit_once('.').map(|(_, end)| end.to_lowercase());
    let end = end.unwrap_or_default();
    UPLOADS
        .iter()
        .find(|(_, ends)| ends.contains(&end.as_str()))
        .map_or("file", |(kind, _)| kind)
        .to_owned()
}

/// The icon, and its color where it stands by itself.
pub fn look(kind: &str, cx: &App) -> (&'static str, Hsla) {
    let paint = cx.paint();
    let of = |at: usize| hsla(AVATARS[at]);
    let (icon, color) = match kind {
        "folder" | "project" => ("folder-fill", of(7)),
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
        "audio" => ("music_note", paint.file_icon_media),
        "archive" => ("folder_zip-fill", paint.file_icon_archive),
        _ => ("draft-fill", of(7)),
    };
    (icon, ink_of(color, cx))
}

pub fn name(kind: &str, cx: &App) -> SharedString {
    if NAMED.contains(&kind) {
        cx.text(&format!("knowledge.kind.{kind}"))
    } else {
        cx.text("knowledge.kind.file")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_upload_is_what_its_name_says() {
        assert_eq!(of("upload", "Budget 2026.XLSX"), "sheet");
        assert_eq!(of("upload", "notes"), "file");
        assert_eq!(of("smartdoc", "Plan.pdf"), "smartdoc");
    }
}
