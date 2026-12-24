//! What a file that was found is, by its icon, its color and its name.

use gpui::{App, SharedString};
use ows_ui::{Words, kind::like};

const NAMED: [&str; 15] = [
    "archive", "audio", "base", "board", "doc", "flow", "folder", "form", "image", "pdf", "sheet",
    "site", "slide", "smartdoc", "video",
];

pub fn name(kind: &str, cx: &App) -> SharedString {
    let kind = like(kind);
    if NAMED.contains(&kind) {
        cx.text(&format!("knowledge.kind.{kind}"))
    } else {
        cx.text("knowledge.kind.file")
    }
}
