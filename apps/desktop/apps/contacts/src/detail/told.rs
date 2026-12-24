//! What is written about somebody, line by line: each with its name, a link where it leads somewhere, and a way to
//! copy it.

use gpui::{App, ClipboardItem, Div, FontWeight, SharedString, Window, div, prelude::*, px};
use ows_ui::{
    Named, Paints, Route, Words, Workspace, open, open_link,
    parts::{column, quiet, row, tiny_icon_button, toast},
};

pub struct Facts {
    rows: Vec<(Label, String, Option<String>)>,
    /// Whether the person can call a number from here.
    calls: bool,
}
enum Label {
    Text(&'static str),
    Own(String),
}
impl Facts {
    pub fn new(calls: bool) -> Self {
        Self {
            rows: vec![],
            calls,
        }
    }
    pub fn text(&mut self, label: &'static str, value: Option<String>) {
        if let Some(value) = value.filter(|value| !value.trim().is_empty()) {
            self.rows.push((Label::Text(label), value, None));
        }
    }
    pub fn link(&mut self, label: &'static str, value: &str, link: String) {
        self.rows
            .push((Label::Text(label), value.to_owned(), Some(link)));
    }
    /// A field the person named.
    pub fn named(&mut self, label: &str, value: &str) {
        self.rows
            .push((Label::Own(label.to_owned()), value.to_owned(), None));
    }

    /// The lines under their heading: what each is on the left, in one column, and what is written on the right.
    pub fn draw(self, cx: &App) -> Div {
        let paint = cx.paint();
        let calls = self.calls;
        let rows = self
            .rows
            .into_iter()
            .enumerate()
            .map(|(at, (label, value, link))| {
                let number = calls && matches!(label, Label::Text("contacts.phone"));
                let dialed = value.clone();
                let call = number.then(|| {
                    tiny_icon_button(("call", at), "call", cx.text("contacts.callInMeet"))
                        .on_click(move |_, window, cx| {
                            // Nothing is dialed by this: the number is looked at first, where calls are made.
                            ows_ui::telephone::dial(dialed.clone(), window, cx);
                        })
                        .named(format!("call {value}"))
                });
                let label = match label {
                    Label::Text(id) => cx.text(id),
                    Label::Own(label) => label.into(),
                };
                let copied = value.clone();
                let value = match link {
                    Some(link) => div()
                        .id(("fact", at))
                        .role(gpui::Role::Link)
                        .relative()
                        .cursor_pointer()
                        .text_color(paint.primary)
                        .hover(|text| text.underline())
                        .child(value.clone())
                        .on_click(move |_, window, cx| follow(&link, window, cx))
                        .named(format!("fact {value}"))
                        .into_any_element(),
                    None => div().child(value).into_any_element(),
                };
                let copy = tiny_icon_button(("copy", at), "content_copy", cx.text("contacts.copy"))
                    .on_click(move |_, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                        toast(cx.text("contacts.copied"), window, cx);
                    });
                row()
                    .group("fact")
                    .items_start()
                    .min_h(px(32.))
                    .mx(px(-8.))
                    .px(px(8.))
                    .py(px(4.))
                    .gap(px(12.))
                    .rounded(px(6.))
                    .hover(|row| row.bg(paint.state_hover))
                    .child(
                        quiet(label, cx)
                            .flex_none()
                            .w(px(84.))
                            .py(px(3.))
                            .truncate(),
                    )
                    .child(div().flex_1().min_w_0().py(px(2.)).child(value))
                    .children(call)
                    .child(
                        div()
                            .opacity(0.)
                            .group_hover("fact", |button| button.opacity(1.))
                            .child(copy),
                    )
            });
        column()
            .child(section(cx.text("contacts.details")).pb(px(4.)))
            .children(rows.collect::<Vec<_>>())
    }
}

/// The heading over a part of the details.
pub fn section(text: SharedString) -> Div {
    div()
        .text_size(px(15.))
        .line_height(px(22.))
        .font_weight(FontWeight::BOLD)
        .child(text)
}

/// An address is written to in Mail where the workspace has it.
pub fn follow(link: &str, window: &mut Window, cx: &mut App) {
    match link.strip_prefix("mailto:") {
        Some(to) if Workspace::of(cx).has("mail") => {
            open(Route::of(["mail"]).with("composeTo", to), window, cx);
        }
        _ => open_link(link, window, cx),
    }
}
