//! Who wrote last, in conversations and by mail: what names the person first, then what they have not read.

use crate::{
    activity::{Kind, Record},
    overview::Overview,
    rows::{card, copy, head, line, note},
};
use gpui::{Context, Div, FontWeight, SharedString, Stateful, div, prelude::*, px};
use gpui_component::menu::DropdownMenu;
use ows_ui::{
    Loaded, Named, Paints, When, Words, open_link,
    parts::{column, icon_button, menu_item, quiet, row, waiting_rows},
    people::person,
    pieces::{segment, segments},
    route::encode,
};

/// How many are shown. The apps have the rest.
const MOST: usize = 5;

impl Overview {
    pub(crate) fn draw_inbox(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let (chat, mail) = (self.has("chat", cx), self.has("mail", cx));
        let shows = |kind: Kind, on: bool| on && self.channel.is_none_or(|channel| channel == kind);
        let (rooms, letters) = (shows(Kind::Chat, chat), shows(Kind::Mail, mail));
        let mut shown: Vec<&Record> = vec![];
        if rooms {
            let all = self.data.chat.ready().into_iter().flatten();
            shown.extend(all.filter(|room| self.range.has(room.at)));
        }
        if letters {
            let all = self.worked.records.iter();
            shown.extend(all.filter(|record| record.is(Kind::Mail)));
        }
        shown.sort_by_key(|one| {
            let first = if one.mentions > 0 {
                0
            } else if one.unread {
                1
            } else {
                2
            };
            (first, std::cmp::Reverse(one.at))
        });
        let is_out = rooms && matches!(self.data.chat, Loaded::Failed(_))
            || letters && matches!(self.data.mail, Loaded::Failed(_));
        let waits = rooms && matches!(self.data.chat, Loaded::Waiting)
            || letters && matches!(self.data.mail, Loaded::Waiting);
        let tabs: Vec<_> = [None, Some(Kind::Chat), Some(Kind::Mail)]
            .into_iter()
            .filter(|_| chat && mail)
            .map(|channel| {
                let id = channel.map_or("all", Kind::id);
                let label = cx.text(&format!("workbench.inbox.{id}"));
                segment(id, label, self.channel == channel, cx)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.channel = channel;
                        cx.notify();
                    }))
                    .named(format!("inbox {id}"))
            })
            .collect();
        let empty = shown.is_empty();
        let rows: Vec<_> = shown
            .into_iter()
            .take(MOST)
            .enumerate()
            .map(|(at, one)| self.draw_message(at, one, cx))
            .collect();
        card("inbox", cx)
            .child(
                head(cx.text("workbench.contact"), None, cx)
                    .child(self.draw_contact(chat, mail, cx)),
            )
            .children((!tabs.is_empty()).then(|| row().child(segments(cx).children(tabs))))
            .children(is_out.then(|| note(cx.text("workbench.unavailable"), cx)))
            .children((empty && !is_out && waits).then(|| waiting_rows(3)))
            .children(
                (empty && !is_out && !waits).then(|| note(cx.text("workbench.contactEmpty"), cx)),
            )
            .child(column().children(rows))
    }

    fn draw_message(&self, at: usize, one: &Record, cx: &Context<Self>) -> Stateful<Div> {
        let paint = cx.paint();
        let who = one.who.as_ref().filter(|who| !who.name.is_empty());
        let sender: SharedString = who.map_or_else(
            || cx.text(&format!("workbench.action.{}", one.action)),
            |who| who.name.clone().into(),
        );
        let title: SharedString = if one.title.is_empty() {
            cx.text("workbench.untitled")
        } else {
            one.title.clone().into()
        };
        let name = format!("message {title}");
        let (first, second) = if one.is(Kind::Mail) {
            (sender.clone(), title)
        } else {
            (title, sender.clone())
        };
        let state = one.unread.then(|| {
            if one.mentions > 0 {
                cx.text_with("workbench.mention", &[("count", one.mentions.into())])
            } else {
                cx.text("workbench.unread")
            }
        });
        let id = who.map_or("", |who| &who.id);
        line(("message", at), &one.link, cx)
            .min_h(px(48.))
            .child(person(id, sender, None, 32., cx))
            .child(copy(first, Some(second), cx))
            .child(
                column()
                    .flex_none()
                    .items_end()
                    .child(quiet(cx.short(one.at), cx))
                    .children(state.map(|state| {
                        quiet(state, cx)
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(paint.primary)
                    })),
            )
            .named(name)
    }

    /// The ways to write to someone.
    fn draw_contact(&self, chat: bool, mail: bool, cx: &mut Context<Self>) -> Div {
        let mailbox = self.data.mail.ready();
        let from = mailbox.and_then(|mail| mail.send_from.clone());
        let connects = mailbox.is_some_and(|mail| mail.may_connect);
        let mut ways: Vec<(&'static str, &'static str, &str, String)> = vec![];
        if chat {
            let to = "#/chat?create=conversation".to_owned();
            ways.push(("start-chat", "forum", "workbench.startChat", to));
        }
        if let Some(from) = from.filter(|_| mail) {
            let to = format!("#/mail/{}/inbox?compose=1", encode(&from));
            ways.push(("compose", "mail", "workbench.compose", to));
        }
        if mail && connects {
            let to = "#/mail?setup=1".to_owned();
            ways.push(("set-up-mail", "mail", "workbench.connect", to));
        }
        if chat {
            ways.push(("to-chat", "", "workbench.title.chat", "#/chat".to_owned()));
        }
        if mail {
            ways.push(("to-mail", "", "workbench.title.mail", "#/mail".to_owned()));
        }
        let ways: Vec<_> = ways
            .into_iter()
            .map(|(name, icon, label, to)| (name, icon, cx.text(label), to))
            .collect();
        div().relative().named("new-contact").child(
            icon_button("new-contact", "add", cx.text("workbench.newContact")).dropdown_menu(
                move |menu, _, _| {
                    ways.iter().fold(menu, |menu, (name, icon, label, to)| {
                        let to = to.clone();
                        menu.item(
                            menu_item(*name, icon, label.clone())
                                .on_click(move |_, window, cx| open_link(&to, window, cx)),
                        )
                    })
                },
            ),
        )
    }
}
