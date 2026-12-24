//! The private agent on the screen: what it would hear, before it hears anything, and over the stage what it does.

use super::{super::CallView, Phase, Private};
use gpui::{
    AnyElement, App, Context, Div, Entity, FontWeight, IntoElement, ParentElement, SharedString,
    Styled, Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable,
    button::{Button, ButtonVariants},
};
use ows_ui::{
    Named, Paints, Route, Words, open,
    parts::{column, icon_button, row, symbol},
    people,
};

impl Private {
    fn name(&self) -> String {
        let agent = self.agent.as_ref();
        agent.map(|it| it.name.clone()).unwrap_or_default()
    }

    pub(in crate::call) fn title(&self, cx: &App) -> SharedString {
        cx.text_with("meet.agent.tools", &[("name", self.name().into())])
    }

    fn face(&self, size: f32) -> Option<AnyElement> {
        let agent = self.agent.as_ref()?;
        let state = match self.phase {
            _ if self.problem.is_some() => "blocked",
            _ if self.waits.is_some() => "waiting",
            Phase::Transcribing => "thinking",
            _ => "idle",
        };
        let face = people::Face {
            shape: agent.face.shape.clone(),
            color: agent.face.color.clone(),
            eyes: agent.face.eyes.clone(),
        };
        let face = people::agent(&agent.id, agent.name.clone(), Some(face), state, size);
        Some(face.into_any_element())
    }

    fn does(&self, cx: &App) -> SharedString {
        let name = [("name", self.name().into())];
        if self.sends {
            return cx.text("meet.agent.working");
        }
        if self.waits.is_some() {
            return cx.text_with("meet.agent.awaiting", &name);
        }
        match self.phase {
            Phase::Transcribing => cx.text("meet.agent.transcribing"),
            Phase::Listening => cx.text_with("meet.agent.listening", &name),
            Phase::Off | Phase::Starting => cx.text("meet.agent.starting"),
        }
    }
}

impl CallView {
    /// The person's agent, where they have one that may be asked here.
    pub(in crate::call) fn own_agent(&self, cx: &App) -> Option<Entity<Private>> {
        let private = self.private.clone()?;
        private.read(cx).is_offered(cx).then_some(private)
    }

    /// The card over the bar: the agent hears nothing before the person read what it will hear.
    pub(in crate::call) fn private_card(&self, cx: &mut Context<Self>) -> Option<Div> {
        let entity = self.own_agent(cx)?;
        let private = entity.read(cx);
        let paint = cx.paint();
        let on = private.phase != Phase::Off;
        let ready = private.microphone(cx).is_some();
        let name = [("name", private.name().into())];
        let title = private.title(cx);
        let label = cx.text_with(
            if on {
                "meet.agent.stop"
            } else {
                "meet.agent.start"
            },
            &name,
        );
        let note = cx.text(if on || ready {
            "meet.agent.disclosure"
        } else {
            "meet.agent.micNeeded"
        });
        // The call goes on beside it, and its page is told which call it is asked from.
        let route = Route::of(["copilot", "search"]);
        let route = route.with("call", self.room.read(cx).id().unwrap_or_default());
        let search = Button::new("private-search")
            .label(cx.text_with("meet.agent.search", &name))
            .on_click(cx.listener(move |view, _, window, cx| {
                view.close_card(cx);
                open(route.clone(), window, cx);
            }));
        let press = Button::new("private-listen")
            .map(|button| if on { button } else { button.primary() })
            .label(label)
            .disabled(!on && !ready)
            .on_click(cx.listener(move |view, _, _, cx| {
                entity.update(cx, |private, cx| {
                    if on {
                        private.stop();
                    } else {
                        private.start(cx);
                    }
                    cx.notify();
                });
                view.close_card(cx);
            }));
        Some(
            column()
                .relative()
                .w(px(420.))
                .max_w_full()
                .p(px(16.))
                .gap(px(12.))
                .rounded(px(20.))
                .border_1()
                .border_color(paint.outline_variant)
                .bg(paint.surface)
                .text_color(paint.on_surface)
                .child(
                    row()
                        .gap(px(10.))
                        .children(private.face(32.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .font_weight(FontWeight::MEDIUM)
                                .child(title),
                        )
                        .child(
                            div().relative().child(
                                icon_button("close-private", "close", cx.text("meet.close"))
                                    .on_click(cx.listener(|view, _, _, cx| view.close_card(cx)))
                                    .named("close-private"),
                            ),
                        ),
                )
                .child(
                    div()
                        .text_size(px(13.))
                        .text_color(paint.on_surface_variant)
                        .child(note),
                )
                .child(
                    row()
                        .flex_wrap()
                        .gap(px(8.))
                        .child(div().relative().child(press.named(if on {
                            "private stops"
                        } else {
                            "private listens"
                        })))
                        .child(div().relative().child(search.named("private-search"))),
                )
                .named("private agent"),
        )
    }

    /// What the agent does now, and what it answered.
    pub(in crate::call) fn private_strips(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let Some(entity) = self.own_agent(cx) else {
            return vec![];
        };
        let private = entity.read(cx);
        let on = private.phase != Phase::Off;
        let asked = private.asked.as_ref();
        if !on && private.problem.is_none() && asked.is_none() {
            return vec![];
        }
        let face = private.face(24.).unwrap_or_else(|| {
            let icon = symbol("wand_stars").size(px(18.));
            icon.into_any_element()
        });
        let text = match &private.problem {
            Some(problem) => problem.clone(),
            None if on => private.does(cx),
            None => cx.text("meet.agent.answer"),
        };
        let shown = asked.map(|asked| asked.shown);
        let failed = private.problem.is_some();
        let answer = asked.filter(|asked| asked.shown);
        let answer = answer.map(|asked| self.private_answer(asked, cx));
        let mut actions = vec![];
        if on {
            let entity = entity.clone();
            let stop = self.action("private-stop", "meet.agent.stopNow", cx, move |_, _, cx| {
                entity.update(cx, |private, cx| {
                    private.stop();
                    cx.notify();
                });
            });
            actions.push(stop);
        }
        if let Some(shown) = shown {
            let text = if shown {
                "meet.agent.hideAnswer"
            } else {
                "meet.agent.showAnswer"
            };
            let entity = entity.clone();
            let press = self.action("private-answer", text, cx, move |_, _, cx| {
                entity.update(cx, |private, cx| private.show(!shown, cx));
            });
            actions.push(press);
        }
        if failed && !on {
            let press = self.action("private-problem", "meet.close", cx, move |_, _, cx| {
                entity.update(cx, |private, cx| {
                    private.problem = None;
                    cx.notify();
                });
            });
            actions.push(press);
        }
        let strip = self.strip_of(face, text, actions, cx);
        let mut strips = vec![strip.relative().named("private agent does")];
        strips.extend(answer);
        strips
    }

    fn private_answer(&self, asked: &super::Asked, cx: &Context<Self>) -> Div {
        let paint = cx.paint();
        let run = asked.answer.as_ref();
        let state = run.map(|run| run.state.as_str());
        let quiet = |text: &str| {
            div()
                .text_color(paint.on_surface_variant)
                .child(cx.text(text))
        };
        let answer = run.map(|run| &run.answer).filter(|it| !it.is_empty());
        let note = match state {
            _ if asked.failed => None,
            None | Some("running") => Some(quiet("meet.agent.working")),
            Some("waiting") => Some(quiet("meet.agent.needsReview")),
            Some("cancelled") => Some(quiet("meet.agent.cancelled")),
            Some("failed") => {
                let why = run.and_then(|run| run.error.clone());
                let why = why.map_or_else(|| cx.text("meet.agent.runFailed"), Into::into);
                Some(div().text_color(paint.error).child(why))
            }
            _ => answer.is_none().then(|| quiet("meet.agent.finished")),
        };
        let link = |id: &'static str, text: &str, route: Route| {
            let label = cx.text(text);
            let press = Button::new(id).link().label(label);
            let press = press.on_click(move |_, window: &mut Window, cx: &mut App| {
                open(route.clone(), window, cx);
            });
            div().relative().child(press.named(id))
        };
        let review = run.and_then(|run| run.ask.as_ref()).map(|ask| {
            let route = Route::of(["requests", &ask.id]);
            link("private-review", "meet.agent.review", route)
        });
        let flow = run.and_then(|run| run.flow_draft.as_ref()).map(|flow| {
            let route = Route::of(["flows", "f", flow]);
            link("private-flow", "meet.agent.previewFlow", route)
        });
        let retry = asked.failed.then(|| {
            let press = Button::new("private-retry").label(cx.text("ui.retry"));
            let press = press.on_click(cx.listener(|view, _, _, cx| {
                if let Some(private) = &view.private {
                    private.update(cx, Private::verify);
                }
            }));
            div().relative().child(press.named("private-retry"))
        });
        let chat = link(
            "private-chat",
            "meet.agent.privateReply",
            Route::of(["chat", "agent"]),
        );
        column()
            .relative()
            .w(px(560.))
            .max_w_full()
            .p(px(14.))
            .gap(px(8.))
            .rounded(px(16.))
            .border_1()
            .border_color(paint.outline_variant)
            .bg(paint.surface)
            .text_color(paint.on_surface)
            .children(answer.map(|text| div().child(text.clone())))
            .children(note)
            .children(retry)
            .child(
                row()
                    .flex_wrap()
                    .gap(px(12.))
                    .children(review)
                    .children(flow)
                    .child(chat),
            )
            .named("private reply")
    }
}
