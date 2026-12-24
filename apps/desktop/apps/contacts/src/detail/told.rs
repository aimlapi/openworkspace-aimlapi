//! What is written about somebody, line by line: each with its name, a link where it leads somewhere, and a way to
//! copy it.

use gpui::{App, ClipboardItem, Div, Window, div, prelude::*, px};
use gpui_component::{
    Sizable,
    button::{Button, ButtonVariants},
};
use ows_ui::{
    Named, Paints, Route, Words, Workspace, open, open_link,
    parts::{column, icon_button, quiet, row, toast},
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
                    let button = Button::new(("call", at)).small().link();
                    let button = button.label(cx.text("contacts.callInMeet"));
                    let button = button.on_click(move |_, window, cx| {
                        // Nothing is dialed by this: the number is looked at first, where calls are made.
                        ows_ui::telephone::dial(dialed.clone(), window, cx);
                    });
                    div()
                        .relative()
                        .child(button.named(format!("call {value}")))
                });
                let label = match label {
                    Label::Text(id) => cx.text(id),
                    Label::Own(label) => label.into(),
                };
                let copied = value.clone();
                row()
                    .group("fact")
                    .items_start()
                    .gap(px(8.))
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .child(quiet(label, cx))
                            .child(match link {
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
                                None => div().child(value.clone()).into_any_element(),
                            }),
                    )
                    .children(call)
                    .child(
                        div()
                            .invisible()
                            .group_hover("fact", |button| button.visible())
                            .child(
                                icon_button(("copy", at), "content_copy", cx.text("contacts.copy"))
                                    .small()
                                    .on_click(move |_, window, cx| {
                                        cx.write_to_clipboard(ClipboardItem::new_string(
                                            copied.clone(),
                                        ));
                                        toast(cx.text("contacts.copied"), window, cx);
                                    }),
                            ),
                    )
            });
        column().gap(px(12.)).children(rows.collect::<Vec<_>>())
    }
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
