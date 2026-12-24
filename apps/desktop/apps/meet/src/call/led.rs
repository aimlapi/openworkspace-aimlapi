//! What everyone in a meeting sees of how it is led: the item of the agenda it is at, the agent that hosts it, whether an
//! agent hears the room, what the agent did, and what it asks its person first.

use super::{
    CallView,
    look::dark,
    panels::{Panel, told},
};
use crate::page::names::said;
use gpui::{
    AnyElement, App, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, div, prelude::*, px,
};
use ows_ui::{
    Named, Words,
    parts::{column, row, symbol},
    people,
    when::length,
};

/// The most that is left of an item when its time is about to run out.
const SOON: i64 = 60;

/// Says that an agent hears what is said, and whether it is written down.
pub(super) fn who_hears(name: Option<&str>, notes: bool, cx: &App) -> SharedString {
    let given: Vec<_> = name.iter().map(|name| ("name", (*name).into())).collect();
    match (name, notes) {
        (Some(_), true) => cx.text_with("meet.hosting.listeningNotes", &given),
        (Some(_), false) => cx.text_with("meet.hosting.listening", &given),
        (None, true) => cx.text("meet.hosting.listeningNotesDefault"),
        (None, false) => cx.text("meet.hosting.listeningDefault"),
    }
}

impl CallView {
    /// The strips of how the meeting is led, the lasting ones in one row.
    pub(super) fn led(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let lasting: Vec<_> = self
            .item(cx)
            .into_iter()
            .chain(self.hears(cx))
            .chain(self.hosted(cx))
            .collect();
        let lasting = (!lasting.is_empty()).then(|| {
            row()
                .flex_wrap()
                .justify_center()
                .gap(px(6.))
                .children(lasting)
        });
        let did = self.did(cx);
        lasting
            .into_iter()
            .chain(self.asks(cx))
            .chain(did)
            .collect()
    }

    fn pill(&self, cx: &App) -> Div {
        let paint = dark(cx);
        row()
            .min_h(px(32.))
            .max_w_full()
            .px(px(12.))
            .gap(px(8.))
            .rounded(px(8.))
            .bg(paint.surface_container_high)
            .text_color(paint.on_surface)
            .text_size(px(13.))
    }

    fn mark(&self, cx: &App) -> Div {
        let paint = dark(cx);
        super::stage::badge(cx.text("meet.hosting.mark"), &paint)
    }

    /// Where the meeting is in its agenda. A press opens it.
    fn item(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let agenda = self.panels.as_ref()?.agenda.read(cx);
        let now = agenda.pane()?.read(cx).now()?;
        let paint = dark(cx);
        let step = match now.at {
            Some((at, of)) => {
                let given = [("current", at.into()), ("total", of.into())];
                cx.text_with("meet.agenda.progress", &given)
            }
            None => cx.text("meet.agenda.phase.closing"),
        };
        let title: SharedString = match now.title {
            Some(title) => title.into(),
            None => cx.text("meet.agenda.closingTitle"),
        };
        let left = now.left.map(|left| {
            let id = if left < 0 {
                "meet.agenda.timeOver"
            } else {
                "meet.agenda.timeLeft"
            };
            let text = cx.text_with(id, &[("time", length(left.abs()).into())]);
            let ink = match left {
                ..0 => paint.error,
                0..=SOON => paint.warning,
                _ => paint.on_surface_variant,
            };
            div().flex_none().text_color(ink).child(text)
        });
        Some(
            self.pill(cx)
                .id("agenda-now")
                .relative()
                .cursor_pointer()
                .hover(|pill| pill.bg(paint.surface_hover))
                .child(symbol("checklist").size(px(16.)).flex_none())
                .child(
                    div()
                        .flex_none()
                        .text_color(paint.on_surface_variant)
                        .child(step),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(ows_ui::cut::cut(title)),
                )
                .children(left)
                .on_click(cx.listener(|view, _, window, cx| {
                    if view.opened() != Some(Panel::Agenda) {
                        view.show(Panel::Agenda, window, cx);
                    }
                }))
                .named("agenda-now")
                .into_any_element(),
        )
    }

    /// Whoever is heard by an agent knows it, and whether what they say is written down.
    fn hears(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(panels) = &self.panels else {
            return vec![];
        };
        let hosting = panels.hosting.read(cx);
        let agent = hosting.agent.as_ref();
        let all = agent
            .iter()
            .flat_map(|agent| agent.listening.iter().flatten());
        let hosted = agent.and_then(|agent| Some(&agent.participant.as_ref()?.id));
        let pills = all.map(|ear| {
            let own = (hosted == Some(&ear.participant))
                .then(|| hosting.name(cx))
                .flatten();
            let name = self
                .room
                .read(cx)
                .name_of(&ear.participant)
                .or(ear.name.as_deref())
                .map(|name| said(name, cx));
            let name = own.or(name);
            let text = who_hears(name.as_deref(), ear.notes, cx);
            let face = ear.face.as_ref().map(|face| people::Face {
                shape: face.shape.clone(),
                color: face.color.clone(),
                eyes: face.eyes.clone(),
            });
            self.pill(cx)
                .relative()
                .child(people::agent(
                    &ear.participant,
                    name.unwrap_or_default(),
                    face,
                    "working",
                    20.,
                ))
                .child(self.mark(cx))
                .child(div().min_w_0().child(text))
                .named(if ear.notes {
                    "agent-hears notes"
                } else {
                    "agent-hears"
                })
                .into_any_element()
        });
        pills.collect()
    }

    fn hosted(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let hosting = self.panels.as_ref()?.hosting.read(cx);
        if !hosting.is_there() || hosting.is_held() {
            return None;
        }
        let name = hosting.name(cx)?;
        let text = cx.text_with("meet.hosting.pill", &[("name", name.as_ref().into())]);
        Some(
            self.pill(cx)
                .relative()
                .child(self.mark(cx))
                .child(div().min_w_0().child(text))
                .named("agent-hosts")
                .into_any_element(),
        )
    }

    /// What the agent asks its person before it does it.
    fn asks(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let Some(panels) = &self.panels else {
            return vec![];
        };
        let hosting = panels.hosting.read(cx);
        let name = hosting
            .name(cx)
            .unwrap_or_else(|| cx.text("meet.hosting.mark"));
        let title = cx.text_with(
            "meet.hosting.confirmTitle",
            &[("name", name.as_ref().into())],
        );
        let (busy, problem) = (hosting.is_busy(), hosting.problem());
        let pending: Vec<_> = hosting
            .pending()
            .iter()
            .map(|it| (it.id.clone(), it.message.clone()))
            .collect();
        let paint = dark(cx);
        let asked = pending.into_iter().map(|(id, message)| {
            let mut decide = |name: &'static str, text: &str, yes: bool| {
                let id = id.clone();
                self.action(name, text, cx, move |view, window, cx| {
                    let Some(panels) = &view.panels else { return };
                    let id = id.clone();
                    panels
                        .hosting
                        .update(cx, |hosting, cx| hosting.decide(id, yes, window, cx));
                })
            };
            let yes = decide("agent-may", "meet.hosting.confirmApprove", true);
            let no = decide("agent-may-not", "meet.hosting.confirmDecline", false);
            column()
                .relative()
                .max_w(px(520.))
                .p(px(16.))
                .gap(px(8.))
                .rounded(px(8.))
                .bg(paint.surface_container_high)
                .text_color(paint.on_surface)
                .child(
                    row()
                        .gap(px(8.))
                        .child(self.mark(cx))
                        .child(div().font_weight(FontWeight::MEDIUM).child(title.clone())),
                )
                .child(div().child(message))
                .children(
                    problem
                        .clone()
                        .map(|problem| div().text_color(paint.error).child(problem)),
                )
                .child(
                    row()
                        .gap(px(8.))
                        .when(busy, |row| row.opacity(0.5))
                        .child(yes)
                        .child(no),
                )
                .named("agent-asks")
        });
        asked.collect()
    }

    /// What it did last, until the person has read it.
    fn did(&self, cx: &mut Context<Self>) -> Option<Div> {
        let hosting = self.panels.as_ref()?.hosting.read(cx);
        let text = told(hosting.news()?, cx);
        let read = self.action(
            "agent-did-read",
            "meet.hosting.dismiss",
            cx,
            |view, _, cx| {
                if let Some(panels) = &view.panels {
                    panels
                        .hosting
                        .update(cx, |hosting, cx| hosting.put_away(cx));
                }
            },
        );
        Some(
            self.strip_of(self.mark(cx), text, vec![read], cx)
                .named("agent-did"),
        )
    }
}
