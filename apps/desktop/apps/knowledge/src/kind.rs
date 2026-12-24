//! What a file that was found is, by its icon, its color and its name.

use gpui::{App, Hsla, SharedString};
use ows_ui::{Words, pieces::ink_of};

const NAMED: [&str; 15] = [
    "archive", "audio", "base", "board", "doc", "flow", "folder", "form", "image", "pdf", "sheet",
    "site", "slide", "smartdoc", "video",
];

/// The icon, and its color where it stands by itself.
pub fn look(kind: &str, cx: &App) -> (&'static str, Hsla) {
    let (icon, color) = ows_ui::kind::look(kind, cx);
    (icon, ink_of(color, cx))
}

pub fn name(kind: &str, cx: &App) -> SharedString {
    if NAMED.contains(&kind) {
        cx.text(&format!("knowledge.kind.{kind}"))
    } else {
        cx.text("knowledge.kind.file")
    }
}
