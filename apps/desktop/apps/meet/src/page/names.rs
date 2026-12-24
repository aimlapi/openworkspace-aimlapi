//! Who the ids in meetings, transcripts and minutes belong to. They are asked for together, once each.

use gpui::{App, Context, Div, Entity, ParentElement, SharedString, Styled, div, prelude::*, px};
use ows_api::organization::{MemberList, MemberListInput, member_list::Member};
use ows_ui::{
    Calls, Paints, Words, Workspace,
    parts::{quiet, row},
    people::person,
};
use std::{collections::HashMap, time::Duration};

/// How many are asked for in one call.
const TOGETHER: usize = 50;

/// A name as it is said to the person. The server calls an agent by its name and by whose it is, in English, and that
/// part is said in the person's language.
pub fn said(name: &str, cx: &App) -> SharedString {
    let agent = name.strip_suffix("'s agent");
    match agent.and_then(|agent| agent.rsplit_once(" \u{b7} ")) {
        Some((own, owner)) => agent_of(own, owner, cx),
        None => name.to_owned().into(),
    }
}

/// An agent by its name and by whose it is.
pub fn agent_of(name: &str, owner: &str, cx: &App) -> SharedString {
    cx.text_with(
        "meet.agent.of",
        &[("name", name.into()), ("owner", owner.into())],
    )
}

#[derive(Default)]
pub struct Names {
    /// Someone who was asked for and is not there is `None`: they left, or a guest may not see them.
    known: HashMap<String, Option<Member>>,
    wanted: Vec<String>,
}

impl Names {
    /// Asks for whoever is not known yet. Those asked for within a moment go in one call.
    pub fn want(&mut self, ids: impl IntoIterator<Item = String>, cx: &mut Context<Self>) {
        let first = self.wanted.is_empty();
        for id in ids {
            if !id.is_empty() && !self.known.contains_key(&id) && !self.wanted.contains(&id) {
                self.wanted.push(id);
            }
        }
        if !first || self.wanted.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(20))
                .await;
            let _ = this.update(cx, |this, cx| this.ask(cx));
        })
        .detach();
    }

    fn ask(&mut self, cx: &mut Context<Self>) {
        let wanted = std::mem::take(&mut self.wanted);
        for ids in wanted.chunks(TOGETHER).map(<[String]>::to_vec) {
            let input = MemberListInput {
                ids: Some(ids.clone()),
                ..Default::default()
            };
            cx.call::<MemberList>(input, move |this, answer, cx| {
                let mut found = answer.unwrap_or_default();
                for id in ids {
                    let at = found.iter().position(|member| member.user_id == id);
                    this.known.insert(id, at.map(|at| found.swap_remove(at)));
                }
                cx.notify();
            });
        }
    }

    pub fn member(&self, id: &str) -> Option<&Member> {
        self.known.get(id)?.as_ref()
    }

    /// Their name; "Someone" for who is not there, and nothing while it is being asked.
    pub fn name(&self, id: &str, cx: &App) -> SharedString {
        let me = &Workspace::of(cx).me.user;
        match self.known.get(id) {
            _ if me.id == id => me.name.clone().into(),
            Some(Some(member)) => member.name.clone().into(),
            Some(None) => cx.text("meet.someone"),
            None => "".into(),
        }
    }
}

/// The faces of a few people, one laid over the next, and how many more there are.
pub fn faces(names: &Entity<Names>, ids: &[String], most: usize, cx: &App) -> Div {
    let names = names.read(cx);
    let shown = ids.iter().take(most).enumerate().map(|(at, id)| {
        let picture = names.member(id).and_then(|member| member.picture.clone());
        div()
            .flex_none()
            .p(px(2.))
            .when(at > 0, |face| face.ml(px(-8.)))
            .rounded(px(6.))
            .bg(cx.paint().surface)
            .child(person(id, names.name(id, cx), picture, 24., cx))
    });
    let more = ids.len().saturating_sub(most);
    row()
        .flex_none()
        .children(shown.collect::<Vec<_>>())
        .children((more > 0).then(|| quiet(format!("+{more}"), cx).pl(px(4.))))
}

/// A person in a line of text: their picture and their name.
pub fn chip(names: &Entity<Names>, id: &str, cx: &App) -> Div {
    line(names, id, 20., cx)
}
/// The same with a picture of this size, as a list of people has it.
pub fn line(names: &Entity<Names>, id: &str, size: f32, cx: &App) -> Div {
    let names = names.read(cx);
    let name = names.name(id, cx);
    let picture = names.member(id).and_then(|member| member.picture.clone());
    row()
        .gap(px(if size < 24. { 6. } else { 8. }))
        .min_w_0()
        .child(person(id, name.clone(), picture, size, cx))
        .child(div().min_w_0().truncate().child(ows_ui::cut::cut(name)))
}
