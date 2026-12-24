//! Before files are shared, whoever could not open them is named, and the person decides what to do about it.

use crate::wire::Room;
use gpui::{
    AppContext, Context, IntoElement, ParentElement, Render, Styled, Window, div, prelude::*, px,
};
use gpui_component::radio::{Radio, RadioGroup};
use ows_api::chat;
use ows_ui::{
    Calls, Named, Words,
    parts::{Ask, column, quiet, row, toast_problem},
    pick::choice_button,
};

const ROLES: [&str; 3] = ["viewer", "commenter", "editor"];

/// Goes on at once where nobody is left out, and otherwise once the person decided about those who are.
pub fn settle<V: 'static>(
    found: chat::FileCheckOutput,
    room: &Room,
    goes: impl Fn(&mut V, &mut Window, &mut Context<V>) + Clone + 'static,
    view: &mut V,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    let access = Access::new(found, room.external == Some(true));
    if !access.found.external && access.shut().next().is_none() {
        return goes(view, window, cx);
    }
    let title = if access.found.external {
        "chat.externalWarningTitle"
    } else {
        "chat.shareFilesTitle"
    };
    let ask = Ask::new(cx.text(title), cx.text("chat.send")).width(520.);
    let access = cx.new(|_| access);
    let (shown, view, room) = (access.clone(), cx.entity(), room.id.clone());
    ask.open(
        move |_, _| shown.clone().into_any_element(),
        move |window, cx| {
            let grant = access.read(cx).grant(&room);
            let goes = goes.clone();
            view.update(cx, |this, cx| {
                let Some(input) = grant else {
                    return goes(this, window, cx);
                };
                cx.call_in::<chat::FileGrant>(window, input, move |this, answer, window, cx| {
                    match answer {
                        Ok(_) => goes(this, window, cx),
                        Err(error) => toast_problem(&error, window, cx),
                    }
                });
            });
            true
        },
        window,
        cx,
    );
}

/// Who cannot open the files of a message, and what to do about it.
struct Access {
    found: chat::FileCheckOutput,
    guests: bool,
    /// `conversation`, `members`, or nothing for sending without sharing.
    to: Option<&'static str>,
    role: &'static str,
}
impl Access {
    fn new(found: chat::FileCheckOutput, guests: bool) -> Self {
        let mut this = Self {
            found,
            guests,
            to: None,
            role: "viewer",
        };
        this.to = (!this.shareable().is_empty()).then_some("conversation");
        this
    }
    fn shut(
        &self,
    ) -> impl Iterator<
        Item = (
            &chat::file_check::File,
            &[chat::conversation_get::AvatarPeopleItem],
        ),
    > {
        self.found.files.iter().filter_map(|file| {
            let people = file
                .cannot_open
                .as_deref()
                .filter(|people| !people.is_empty())?;
            Some((file, people))
        })
    }
    fn shareable(&self) -> Vec<String> {
        let can = self.shut().filter(|(file, _)| file.can_share == Some(true));
        can.filter_map(|(file, _)| Some(file.file.as_ref()?.id.clone()))
            .collect()
    }
    fn grant(&self, room: &str) -> Option<chat::FileGrantInput> {
        Some(chat::FileGrantInput {
            conversation: room.to_owned(),
            files: Some(self.shareable()),
            to: Some(self.to?.to_owned()),
            role: Some(self.role.to_owned()),
            ..Default::default()
        })
    }
}
impl Render for Access {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shut = self.shut().map(|(file, people)| {
            let names: Vec<_> = people.iter().map(|person| person.name.as_str()).collect();
            let name = file
                .file
                .as_ref()
                .and_then(|file| file.name.clone())
                .unwrap_or_default();
            cx.text_with(
                "chat.cannotOpenFile",
                &[
                    ("count", (people.len() as i64).into()),
                    ("name", (&name).into()),
                    ("people", (&names.join(", ")).into()),
                ],
            )
        });
        let shut: Vec<_> = shut.collect();
        let can = !self.shareable().is_empty();
        let ways = [
            (
                Some("conversation"),
                "access-room",
                "chat.shareWithConversation",
            ),
            (Some("members"), "access-people", "chat.shareWithPeople"),
            (None, "access-none", "chat.sendAnyway"),
        ];
        let at = ways.iter().position(|way| way.0 == self.to);
        let choices = RadioGroup::vertical("access")
            .selected_index(at)
            .children(ways.map(|(_, name, label)| Radio::new(name).label(cx.text(label))))
            .on_click(cx.listener(move |this, at: &usize, _, cx| {
                this.to = ways[*at].0;
                cx.notify();
            }));
        let roles = ROLES.map(|role| (role, cx.text(&format!("chat.role.{role}"))));
        let view = cx.entity();
        let role = choice_button(
            "access-role",
            &self.role,
            roles.into(),
            move |role, _, cx| {
                view.update(cx, |this, cx| {
                    this.role = role;
                    cx.notify();
                });
            },
        );
        let role = row()
            .gap(px(8.))
            .child(cx.text("chat.accessRole"))
            .child(role);
        column()
            .relative()
            .gap(px(12.))
            .children(self.found.external.then(|| cx.text("chat.externalWarning")))
            .children(self.guests.then(|| quiet(cx.text("chat.guestPolicy"), cx)))
            .children(shut.into_iter().map(|words| div().child(words)))
            .when(can, |form| form.child(choices).child(role))
            .when(!can && self.shut().next().is_some(), |form| {
                form.child(quiet(cx.text("chat.cannotShare"), cx))
            })
            .named("access")
    }
}
