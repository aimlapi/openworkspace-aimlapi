//! A paragraph of a mail for a project: the project keeps what it says and where it was said. The page offers it in
//! `modules/mail/client/WebMail.tsx`.

use super::{Reading, paragraphs::Paragraph};
use crate::known::Message;
use gpui::{AnyElement, App, Context, FontWeight, IntoElement, Window, div, prelude::*, px};
use gpui_component::menu::{DropdownMenu, PopupMenu, PopupMenuItem};
use ows_ui::{
    Paints, Words, Workspace,
    collect::collect,
    parts::{Named, column, icon_button},
};
use std::rc::Rc;

/// So many paragraphs are offered, with so many letters of each.
const OFFERED: usize = 20;
const LETTERS: usize = 90;

impl Reading {
    /// Offers a message's paragraphs to those who have a project that takes one. What was thrown away is not offered:
    /// the workspace no longer reads it.
    pub(super) fn draw_offer(
        &self,
        at: usize,
        message: &Message,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let gone = |folder: &String| ["trash", "spam", "junk"].contains(&folder.as_str());
        if !self.mail.upgrade()?.read(cx).collects || message.folders.iter().any(gone) {
            return None;
        }
        let paragraphs = self.letters.get(&message.id)?.0.read(cx).paragraphs.clone();
        let (mailbox, id) = (self.mailbox.clone(), message.id.clone());
        let add = Rc::new(
            move |paragraph: &Paragraph, window: &mut Window, cx: &mut App| {
                let here = Workspace::of(cx).me.workspace.clone().unwrap_or_default();
                collect(paragraph.passage(&here.id, &mailbox, &id), window, cx);
            },
        );
        let name = format!("evidence {at}");
        let title = cx.text("mail.evidence.useAsEvidence");
        let button = icon_button("evidence", "bookmark", title.clone());
        if paragraphs.len() < 2 {
            let only = paragraphs.first()?.clone();
            let button = button.on_click(move |_, window, cx| add(&only, window, cx));
            return Some(button.named(name).into_any_element());
        }
        let menu = move |menu: PopupMenu, _: &mut Window, cx: &mut Context<PopupMenu>| {
            let menu = menu.min_w(px(260.)).max_w(px(360.)).max_h(px(280.));
            let menu = menu.scrollable(true).accessibility_label(title.clone());
            let menu = menu.label(cx.text("mail.evidence.pickParagraph"));
            let offered = paragraphs.iter().take(OFFERED).enumerate();
            offered.fold(menu, |menu, (at, paragraph)| {
                let number = [("index", (at + 1).into())];
                let number = cx.text_with("mail.evidence.paragraphNumber", &number);
                let words = paragraph.text.split_whitespace().collect::<Vec<_>>();
                let words: String = words.join(" ").chars().take(LETTERS).collect();
                let read = format!("{number}: {words}");
                let (add, paragraph) = (add.clone(), paragraph.clone());
                let item = PopupMenuItem::element(move |_, cx| {
                    column()
                        .relative()
                        .w(px(320.))
                        .py(px(6.))
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(cx.paint().primary)
                                .child(number.clone()),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(13.))
                                .child(ows_ui::cut::cut(words.clone())),
                        )
                        .named(format!("paragraph {at}"))
                });
                menu.item(
                    item.accessibility_label(read)
                        .on_click(move |_, window, cx| add(&paragraph, window, cx)),
                )
            })
        };
        let offer = div().relative().named(name);
        Some(offer.child(button.dropdown_menu(menu)).into_any_element())
    }
}
