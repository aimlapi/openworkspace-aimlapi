//! What a file is, by its icon and its color: the same in every app that shows one, and the same as on the page. What
//! an app of the workspace made has the mark of that app; what was uploaded has the picture of its format
//! (`platform/client-core/src/attachment-marks.svg`), so that a spreadsheet of Excel is told from one of Sheets.

use crate::{
    look::{Paints, hsla},
    marks,
};
use gpui::{AnyElement, App, Hsla};

/// The formats of uploaded files by what a name ends in: `families` of `platform/client-core/src/uploads.ts`. The mark
/// comes first, and then the kind of the workspace the format is most like.
const UPLOADS: [(&str, &str, &[&str]); 16] = [
    ("file-sheet", "sheet", &["xlsx", "xls", "ods", "csv", "tsv"]),
    ("file-doc", "doc", &["docx", "doc", "odt", "rtf"]),
    ("file-slide", "slide", &["pptx", "ppt", "odp", "key"]),
    ("file-md", "doc", &["md", "markdown", "mdx"]),
    ("file-pdf", "pdf", &["pdf"]),
    ("file-txt", "doc", &["txt", "log"]),
    (
        "file-image",
        "image",
        &[
            "png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "ico", "heic",
        ],
    ),
    ("file-svg", "image", &["svg"]),
    (
        "file-video",
        "video",
        &["mp4", "webm", "mov", "m4v", "ogv", "mkv", "avi"],
    ),
    (
        "file-audio",
        "audio",
        &["mp3", "wav", "ogg", "oga", "m4a", "aac", "flac", "opus"],
    ),
    (
        "file-code",
        "file",
        &[
            "html", "htm", "css", "js", "mjs", "cjs", "ts", "tsx", "jsx", "py", "rb", "go", "rs",
            "java", "kt", "swift", "c", "h", "cpp", "cs", "php", "sh", "sql",
        ],
    ),
    (
        "file-data",
        "file",
        &["json", "jsonl", "xml", "yaml", "yml", "toml", "ini", "env"],
    ),
    (
        "file-archive",
        "archive",
        &["zip", "gz", "tgz", "tar", "rar", "7z"],
    ),
    ("file-email", "file", &["eml", "msg"]),
    ("file-calendar", "file", &["ics"]),
    ("file-contact", "file", &["vcf"]),
];
/// What was uploaded, and is of no format the page knows.
const UNKNOWN: &str = "file-unknown";

/// The kind of a file: the workspace's own, and for one that was uploaded the mark of its format.
pub fn of<'a>(kind: &'a str, name: &str) -> &'a str {
    if !matches!(kind, "" | "upload" | "file") {
        return kind;
    }
    let end = name.rsplit_once('.').map(|(_, end)| end.to_lowercase());
    let end = end.unwrap_or_default();
    let known = UPLOADS
        .iter()
        .find(|(_, _, ends)| ends.contains(&end.as_str()));
    known.map_or(UNKNOWN, |(mark, _, _)| mark)
}
/// The same for a file that has a media type beside its name.
pub fn of_media(media: &str, name: &str) -> &'static str {
    match (of("", name), media.split('/').next()) {
        (UNKNOWN, _) if media == "application/pdf" => "file-pdf",
        (UNKNOWN, Some("image")) => "file-image",
        (UNKNOWN, Some("video")) => "file-video",
        (UNKNOWN, Some("audio")) => "file-audio",
        (UNKNOWN, Some("text")) => "file-txt",
        (kind, _) => kind,
    }
}
/// The kind of the workspace an uploaded file is most like, for its name in words and for how it is shown.
pub fn like(kind: &str) -> &str {
    if kind == UNKNOWN {
        return "file";
    }
    let known = UPLOADS.iter().find(|(mark, _, _)| *mark == kind);
    known.map_or(kind, |(_, like, _)| like)
}

/// The mark of a kind and its color. The colors of what the apps make are those of their manifests.
pub fn look(kind: &str, cx: &App) -> (&'static str, Hsla) {
    let paint = cx.paint();
    if let Some((mark, like, _)) = UPLOADS.iter().find(|(mark, _, _)| *mark == kind) {
        return (mark, look(like, cx).1);
    }
    let of = |app: &str| (marks::app_symbol(app), marks::app_color(app));
    match kind {
        "folder" | "project" => ("folder-fill", hsla(0x69799cff)),
        "drive" => ("folder_shared-fill", marks::app_color("drive")),
        "doc" => ("description-fill", hsla(0x5c99ffff)),
        "smartdoc" => ("app-smartdoc", hsla(0x02b6caff)),
        "sheet" => ("app-sheets", hsla(0x33ba70ff)),
        "slide" => ("app-slides", hsla(0xf0b211ff)),
        "base" => ("app-tables", hsla(0xb37af6ff)),
        "board" => ("app-whiteboard", hsla(0xfd8b3fff)),
        "pdf" => ("picture_as_pdf-fill", hsla(0xf56858ff)),
        "form" => of("forms"),
        "site" => of("sites"),
        "flow" => of("flows"),
        "image" => ("image-fill", paint.file_icon_media),
        "video" => ("movie-fill", paint.file_icon_media),
        "recording" => ("video_file-fill", hsla(0xd93025ff)),
        "audio" => ("music_note", paint.file_icon_media),
        "archive" => ("folder_zip-fill", paint.file_icon_archive),
        _ => (UNKNOWN, hsla(0x69799cff)),
    }
}
/// The mark where it stands by itself, in a color that can be told from the ground in light and dark.
pub fn mark(kind: &str, size: f32, cx: &App) -> AnyElement {
    let (name, color) = look(kind, cx);
    marks::mark(name, color, size, cx)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::Assets;
    use gpui::AssetSource;

    #[test]
    fn an_upload_is_what_its_name_says() {
        assert_eq!(of("upload", "Budget 2026.XLSX"), "file-sheet");
        assert_eq!(of("", "campus.jpeg"), "file-image");
        assert_eq!(of("upload", "notes"), UNKNOWN);
        assert_eq!(of("smartdoc", "Plan.pdf"), "smartdoc");
        assert_eq!(like(of("upload", "Budget 2026.XLSX")), "sheet");
        assert_eq!(like(of("upload", "notes")), "file");
        assert_eq!(like("board"), "board");
    }
    #[test]
    fn a_media_type_helps_where_the_name_does_not() {
        assert_eq!(of_media("application/pdf", "invoice"), "file-pdf");
        assert_eq!(of_media("audio/mpeg", "memo"), "file-audio");
        assert_eq!(
            of_media("application/octet-stream", "plan.docx"),
            "file-doc"
        );
        assert_eq!(of_media("application/octet-stream", "plan"), UNKNOWN);
    }
    #[test]
    fn every_format_has_its_mark() {
        for mark in UPLOADS.iter().map(|(mark, _, _)| *mark).chain([UNKNOWN]) {
            let path = format!("symbols/{mark}.svg");
            assert!(Assets.load(&path).unwrap().is_some(), "{mark}");
        }
    }
}
