//! Which file to present, whether the others may only look at it, and whether an agent is to speak about it.

use super::Presented;
use crate::{
    call::{Room, panels::Hosting},
    page::parts::{note, switch_line},
};
use gpui::{
    App, AppContext, Context, Div, Entity, IntoElement, ParentElement, Render, SharedString,
    Styled, Window, px,
};
use gpui_component::{Selectable, button::Button};
use ows_api::meet::{
    AgentAppoint, AgentAppointInput, ListeningSet, ListeningSetInput, PresentNarrate,
    PresentNarrateInput, PresentStart, PresentStartInput,
};
use ows_client::api::Answer;
use ows_ui::{
    Calls, Named, Words,
    drive::Shelf,
    parts::{Ask, column, quiet, row, toast},
};

/// What the page's editors can be led through (`platform/core/src/call-presentation.ts`, `presentableKinds`).
const KINDS: &[&str] = &["slide", "sheet", "doc", "smartdoc", "pdf"];

struct Pick {
    room: Entity<Room>,
    hosting: Entity<Hosting>,
    shelf: Entity<Shelf>,
    /// Who presents now, and would no longer.
    instead: Option<String>,
    looks: bool,
    /// The organization has everyone only look.
    fixed: bool,
    lecture: bool,
    hears: bool,
    resumes: bool,
    speaks: bool,
}

/// Asks for a file, and presents it. Somebody who asked an agent for a lecture has said what to look for.
pub fn ask(
    presented: &Entity<Presented>,
    wished: Option<String>,
    window: &mut Window,
    cx: &mut App,
) {
    let of = presented.read(cx);
    let (room, hosting) = (of.room.clone(), of.hosting.clone());
    let instead = of.now().map(|it| it.presenter.name.clone());
    let fixed = of.known.follower_rights_policy.as_deref() == Some("view_only");
    let pick = cx.new(|cx| {
        cx.observe(&hosting, |_, _, cx| cx.notify()).detach();
        cx.usable(
            <PresentNarrate as ows_api::Capability>::ID,
            |pick: &mut Pick, can, _| {
                pick.speaks = can;
            },
        );
        let shelf = cx.new(|cx| Shelf::new(false, KINDS, vec![], window, cx));
        if let Some(words) = &wished {
            shelf.update(cx, |shelf, cx| shelf.search(words, window, cx));
        }
        Pick {
            room,
            hosting,
            shelf,
            instead,
            looks: fixed,
            fixed,
            lecture: wished.is_some(),
            hears: false,
            resumes: true,
            speaks: true,
        }
    });
    let (shown, asked, after) = (pick.clone(), pick, presented.clone());
    let title = cx.text("meet.present.pickTitle");
    Ask::new(title, cx.text("meet.present.startPresenting"))
        .width(600.)
        .open(
            move |_, _| shown.clone().into_any_element(),
            move |window, cx| {
                if asked.read(cx).shelf.read(cx).chosen().is_empty() {
                    toast(cx.text("meet.present.choose"), window, cx);
                    return false;
                }
                after.update(cx, |after, cx| after.start(&asked, cx));
                true
            },
            window,
            cx,
        );
}

impl Presented {
    /// Presents what was picked. The lecture comes after it: where the agent cannot come, the file is presented all
    /// the same.
    fn start(&mut self, pick: &Entity<Pick>, cx: &mut Context<Self>) {
        let pick = pick.read(cx);
        let Some(file) = pick.shelf.read(cx).chosen().first().map(|it| it.id.clone()) else {
            return;
        };
        let call = self.call(cx);
        let input = PresentStartInput {
            call: call.clone(),
            file: file.clone(),
            takeover: pick.instead.is_some().then_some(true),
            view_only: pick.looks.then_some(true),
            ..Default::default()
        };
        let lecture = pick.lecture && pick.refuses(cx).is_none();
        let hears = pick.hears || pick.listens(cx);
        let begins = pick.hears && !pick.listens(cx);
        let appoints = pick.hosting.read(cx).delegation().is_none();
        let resumes = pick.resumes && hears;
        self.busy = true;
        cx.work(
            move |api| -> Answer<()> {
                api.call::<PresentStart>(&input)?;
                if !lecture {
                    return Ok(());
                }
                if appoints {
                    api.call::<AgentAppoint>(&AgentAppointInput {
                        call: Some(call.clone()),
                        hear: Some(begins),
                        ..Default::default()
                    })?;
                } else if begins {
                    api.call::<ListeningSet>(&ListeningSetInput {
                        call: call.clone(),
                        on: true,
                    })?;
                }
                api.call::<PresentNarrate>(&PresentNarrateInput {
                    call,
                    action: Some("lecture".into()),
                    file: Some(file),
                    resume_after_questions: Some(resumes),
                    ..Default::default()
                })?;
                Ok(())
            },
            |this, answer, cx| {
                this.busy = false;
                if let Err(error) = answer {
                    let problem = cx.problem(&error);
                    this.room.update(cx, |room, cx| room.say(problem, cx));
                }
                this.read(cx);
            },
        );
        cx.notify();
    }
}

impl Pick {
    /// Whether the agent that hosts hears the room already.
    fn listens(&self, cx: &App) -> bool {
        self.hosting.read(cx).listens()
    }

    /// Why no agent can give a lecture, where the person could have one at all.
    fn refuses(&self, cx: &App) -> Option<SharedString> {
        let hosting = self.hosting.read(cx);
        if hosting.is_held() {
            return Some(cx.text("meet.present.narrateHeld"));
        }
        if let Some(why) = hosting.refuses(cx) {
            return Some(why);
        }
        (!self.speaks).then(|| cx.text("meet.present.narrateUnavailable"))
    }

    fn kinds(&self, cx: &mut Context<Self>) -> Div {
        let only = self.shelf.read(cx).only();
        let kinds = KINDS.iter().map(|kind| Some(*kind));
        let chips = std::iter::once(None).chain(kinds).map(|kind| {
            let (id, text) = match kind {
                Some(kind) => (
                    format!("kind {kind}"),
                    cx.text(&format!("meet.present.kind.{kind}")),
                ),
                None => ("kind any".to_owned(), cx.text("meet.present.anyKind")),
            };
            let chip = Button::new(SharedString::from(id.clone()))
                .outline()
                .h(px(30.))
                .rounded(px(8.))
                .selected(only == kind)
                .label(text)
                .on_click(cx.listener(move |pick, _, _, cx| {
                    pick.shelf.update(cx, |shelf, cx| shelf.narrow(kind, cx));
                    cx.notify();
                }));
            gpui::div().relative().child(chip.named(id))
        });
        let chips: Vec<_> = chips.collect();
        row().flex_wrap().gap(px(6.)).children(chips)
    }

    fn lecture(&self, cx: &mut Context<Self>) -> Option<Div> {
        // Only a host has an agent speak, and of the hosts the one who appointed it.
        let hosting = self.hosting.read(cx);
        let appointed = hosting.delegation().is_some();
        if !self.room.read(cx).hosts() || (appointed && !hosting.is_mine(cx)) {
            return None;
        }
        let refuses = self.refuses(cx);
        let on = self.lecture && refuses.is_none();
        let hint = refuses.clone().or(on.then(|| {
            cx.text(if appointed {
                "meet.present.lectureNotice"
            } else {
                "meet.present.lectureAppoint"
            })
        }));
        let hears = self.hears || self.listens(cx);
        let first = switch_line(
            "lecture",
            cx.text("meet.present.lectureChoice"),
            hint,
            on,
            cx.listener(move |pick, on: &bool, _, cx| {
                pick.lecture = *on && refuses.is_none();
                cx.notify();
            }),
            cx,
        );
        let voice = (on && !self.listens(cx)).then(|| {
            switch_line(
                "lecture-hears",
                cx.text("meet.present.voiceChoice"),
                Some(cx.text("meet.present.voiceHere")),
                self.hears,
                cx.listener(|pick, on: &bool, _, cx| {
                    pick.hears = *on;
                    cx.notify();
                }),
                cx,
            )
        });
        let resumes = (on && hears).then(|| {
            switch_line(
                "lecture-resumes",
                cx.text("meet.present.resumeAfterQuestions"),
                None,
                self.resumes,
                cx.listener(|pick, on: &bool, _, cx| {
                    pick.resumes = *on;
                    cx.notify();
                }),
                cx,
            )
        });
        Some(
            column()
                .gap(px(10.))
                .child(first)
                .children(voice)
                .children(resumes),
        )
    }
}

impl Render for Pick {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let instead = self.instead.as_ref().map(|name| {
            let text = cx.text_with("meet.present.takeoverNote", &[("name", name.into())]);
            note("info", text, cx).named("takes-over")
        });
        let fixed = self.fixed;
        let hint = fixed.then(|| cx.text("meet.present.viewOnlyByOrg"));
        let looks = switch_line(
            "view-only",
            cx.text("meet.present.viewOnlyChoice"),
            hint,
            self.looks,
            cx.listener(move |pick, on: &bool, _, cx| {
                pick.looks = fixed || *on;
                cx.notify();
            }),
            cx,
        );
        column()
            .gap(px(14.))
            .children(instead)
            .child(self.kinds(cx))
            .child(self.shelf.clone())
            .children(self.lecture(cx))
            .child(looks)
            .child(quiet(cx.text("meet.present.pickNote"), cx))
    }
}
