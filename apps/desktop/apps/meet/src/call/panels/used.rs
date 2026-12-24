//! What the hosting agent answered in the call and on what each answer rests, with a field to ask it.

use super::{Does, Doing, hosting::Hosting, nothing, who_reads};
use crate::{
    after::Sources,
    page::parts::{link, note, trouble},
};
use gpui::{
    AppContext, Context, Div, Entity, IntoElement, ParentElement, Render, Styled, Subscription,
    Window, div, px,
};
use gpui_component::{
    Disableable,
    button::ButtonVariants,
    input::{InputEvent, InputState},
};
use ows_api::meet::{AgentAsk, AgentAskInput};
use ows_ui::{
    Named, Route, Words, beside,
    parts::{button, column, input, quiet, row},
};

/// The longest question the server takes.
const LONGEST: usize = 4000;

pub struct Used {
    hosting: Entity<Hosting>,
    sources: Entity<Sources>,
    field: Entity<InputState>,
    everyone: bool,
    doing: Doing,
    _subscriptions: Vec<Subscription>,
}

impl Used {
    pub fn new(hosting: Entity<Hosting>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let call = hosting.read(cx).call(cx).unwrap_or_default();
        let sources = cx.new(|cx| Sources::new(call, cx));
        let hint = cx.text("meet.sources.askPlaceholder");
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let subscriptions = vec![
            cx.observe(&hosting, |_, _, cx| cx.notify()),
            cx.observe(&sources, |_, _, cx| cx.notify()),
            cx.subscribe_in(&field, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.ask(window, cx);
                }
                cx.notify();
            }),
        ];
        Self {
            hosting,
            sources,
            field,
            everyone: true,
            doing: Doing::default(),
            _subscriptions: subscriptions,
        }
    }

    fn tell(&mut self, everyone: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.everyone = everyone;
        let hint = cx.text(if everyone {
            "meet.sources.askPlaceholder"
        } else {
            "meet.sources.askPrivatePlaceholder"
        });
        self.field
            .update(cx, |field, cx| field.set_placeholder(hint, window, cx));
        cx.notify();
    }

    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let question = self.field.read(cx).value().trim().to_owned();
        let hosting = self.hosting.read(cx);
        let (held, call) = (hosting.is_held(), hosting.call(cx));
        let Some(call) = call.filter(|_| !question.is_empty() && !held && !self.doing.busy) else {
            return;
        };
        let input = AgentAskInput {
            call,
            question: question.chars().take(LONGEST).collect(),
            private: (!self.everyone).then_some(true),
            reply_in: self.everyone.then(|| "message".into()),
            ..Default::default()
        };
        self.act::<AgentAsk>(input, window, cx, |this, window, cx| {
            this.field
                .update(cx, |field, cx| field.set_value("", window, cx));
        });
    }

    fn asks(&self, cx: &mut Context<Self>) -> Div {
        let hosting = self.hosting.read(cx);
        if !hosting.is_there() {
            return note("info", cx.text("meet.sources.noAgent"), cx);
        }
        let held = hosting.is_held();
        let empty = self.field.read(cx).value().trim().is_empty();
        let this = cx.entity();
        let who = who_reads(
            self.everyone,
            None,
            move |everyone, window, cx| {
                this.update(cx, |this, cx| this.tell(everyone, window, cx));
            },
            cx,
        );
        let private = (!self.everyone).then(|| {
            let own = link(
                "own-agent",
                cx.text("meet.sources.ownAgent"),
                |_, window, cx| beside::ask(Route::of(["copilot"]), window, cx),
                cx,
            );
            column()
                .gap(px(2.))
                .child(quiet(cx.text("meet.sources.privateNote"), cx))
                .child(row().child(own.named("own-agent")))
        });
        let sends = button("ask-agent")
            .primary()
            .label(cx.text("meet.sources.askSend"))
            .loading(self.doing.busy)
            .disabled(empty || held || self.doing.busy)
            .on_click(cx.listener(|this, _, window, cx| this.ask(window, cx)))
            .named("ask-agent");
        column()
            .gap(px(8.))
            .child(who)
            .children(private)
            .child(
                row()
                    .gap(px(8.))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .child(input(&self.field, cx).disabled(held))
                            .named("the-question"),
                    )
                    .child(div().relative().flex_none().child(sends)),
            )
            .children(held.then(|| quiet(cx.text("meet.sources.agentHeld"), cx)))
    }
}

impl Does for Used {
    fn doing(&mut self) -> &mut Doing {
        &mut self.doing
    }
    fn read(&mut self, cx: &mut Context<Self>) {
        self.sources.update(cx, Sources::read);
    }
}

impl Render for Used {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let none = self.sources.read(cx).is_empty();
        let none = none.then(|| nothing(cx.text("meet.sources.empty"), cx));
        let problem = self.doing.problem.clone();
        column()
            .gap(px(16.))
            .child(quiet(cx.text("meet.sources.intro"), cx))
            .child(self.asks(cx))
            .children(problem.map(|problem| trouble(problem, cx)))
            .children(none)
            .child(self.sources.clone())
    }
}
