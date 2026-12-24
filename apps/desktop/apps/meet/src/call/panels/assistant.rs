//! The workspace's assistant beside the call: what was said so far in short, and answers from it.

use super::{hosting::Hosting, nothing, who_reads};
use crate::page::{cited::Cited, parts::trouble};
use gpui::{
    AnyElement, AppContext, Context, Div, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Window, div, px,
};
use gpui_component::{
    Disableable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
};
use ows_api::meet::{AssistantAsk, AssistantAskInput, assistant_ask::Reply};
use ows_ui::{
    Calls, Named, Paints, When, Words,
    markdown::markdown,
    parts::{card, column, quiet, row, symbol},
};

/// What it does at one press. The answers are the person's alone.
const QUICK: [(&str, &str); 4] = [
    ("summary", "summarize"),
    ("actions", "checklist"),
    ("questions", "help"),
    ("catchup", "history"),
];
/// The longest question the server takes.
const LONGEST: usize = 4000;

pub struct Assistant {
    hosting: Entity<Hosting>,
    field: Entity<InputState>,
    everyone: bool,
    /// The newest first. They are kept as long as the call: nowhere else are they written down.
    replies: Vec<Reply>,
    /// What it was asked for and has not answered yet.
    asked: Option<&'static str>,
    problem: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

impl Assistant {
    pub fn new(hosting: Entity<Hosting>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = cx.text("meet.assistant.askPlaceholder");
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let subscriptions = vec![
            cx.observe(&hosting, |_, _, cx| cx.notify()),
            cx.subscribe_in(&field, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.ask("ask", window, cx);
                }
                cx.notify();
            }),
        ];
        Self {
            hosting,
            field,
            everyone: false,
            replies: vec![],
            asked: None,
            problem: None,
            _subscriptions: subscriptions,
        }
    }

    /// Whether an agent is there to say an answer to everyone.
    fn may_tell(&self, cx: &gpui::App) -> bool {
        let hosting = self.hosting.read(cx);
        hosting.is_there() && !hosting.is_held()
    }

    fn ask(&mut self, mode: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let question = self.field.read(cx).value().trim().to_owned();
        let own = mode == "ask";
        if self.asked.is_some() || (own && question.is_empty()) {
            return;
        }
        let Some(call) = self.hosting.read(cx).call(cx) else {
            return;
        };
        let tells = own && self.everyone && self.may_tell(cx);
        let input = AssistantAskInput {
            call,
            mode: Some(mode.into()),
            question: own.then(|| question.chars().take(LONGEST).collect()),
            private: Some(!tells),
            files: None,
        };
        self.asked = Some(mode);
        self.problem = None;
        cx.call_in::<AssistantAsk>(window, input, move |this, answer, window, cx| {
            this.asked = None;
            match answer {
                Ok(answer) => {
                    this.replies.insert(0, answer.reply);
                    if own {
                        this.field
                            .update(cx, |field, cx| field.set_value("", window, cx));
                    }
                }
                Err(error) => this.problem = Some(cx.problem(&error)),
            }
        });
        cx.notify();
    }

    fn asks(&self, cx: &mut Context<Self>) -> Div {
        let empty = self.field.read(cx).value().trim().is_empty();
        let tells = self.may_tell(cx);
        let why = (!tells).then(|| cx.text("meet.assistant.publicNeedsAgent"));
        let this = cx.entity();
        let who = who_reads(
            self.everyone && tells,
            why.clone(),
            move |everyone, _, cx| {
                this.update(cx, |this, cx| {
                    this.everyone = everyone;
                    cx.notify();
                });
            },
            cx,
        );
        let sends = Button::new("ask-assistant")
            .primary()
            .label(cx.text("meet.sources.askSend"))
            .loading(self.asked == Some("ask"))
            .disabled(empty || self.asked.is_some())
            .on_click(cx.listener(|this, _, window, cx| this.ask("ask", window, cx)))
            .named("ask-assistant");
        column()
            .gap(px(8.))
            .child(who)
            .children(why.map(|why| quiet(why, cx)))
            .child(
                row()
                    .gap(px(8.))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.field))
                            .named("the-question"),
                    )
                    .child(div().relative().flex_none().child(sends)),
            )
    }

    fn draw(&self, reply: &Reply, cx: &mut Context<Self>) -> AnyElement {
        let tells = reply.visibility != "private";
        let who = cx.text(if tells {
            "meet.sources.scopePublic"
        } else {
            "meet.sources.scopePrivate"
        });
        let said = format!("{who} \u{b7} {}", cx.clock().time(reply.at));
        let cited: Vec<_> = reply.citations.iter().map(Cited::from).collect();
        let cited = cited.into_iter().map(|it| it.draw(cx));
        let question = reply.question.clone().filter(|it| !it.is_empty());
        card(cx)
            .id(SharedString::from(reply.id.clone()))
            .relative()
            .p(px(12.))
            .gap(px(8.))
            .child(
                row()
                    .gap(px(6.))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child(cx.text(&format!("meet.assistant.mode.{}", reply.mode))),
                    )
                    .child(super::mark(cx))
                    .child(div().flex_1())
                    .child(quiet(said, cx).flex_none()),
            )
            .children(question.map(|it| quiet(it, cx)))
            .child(markdown(
                SharedString::from(format!("answer {}", reply.id)),
                reply.answer.clone(),
                cx,
            ))
            .children(cited)
            .named(format!("reply {}", reply.mode))
            .into_any_element()
    }
}

impl Render for Assistant {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let quick = QUICK.map(|(mode, icon)| {
            div().relative().child(
                Button::new(mode)
                    .rounded(px(16.))
                    .icon(symbol(icon).size(px(16.)))
                    .label(cx.text(&format!("meet.assistant.mode.{mode}")))
                    .loading(self.asked == Some(mode))
                    .disabled(self.asked.is_some())
                    .on_click(cx.listener(move |this, _, window, cx| this.ask(mode, window, cx)))
                    .named(format!("assist {mode}")),
            )
        });
        let replies: Vec<_> = self.replies.iter().map(|it| self.draw(it, cx)).collect();
        let none = replies
            .is_empty()
            .then(|| nothing(cx.text("meet.assistant.empty"), cx));
        let problem = self.problem.clone();
        column()
            .gap(px(14.))
            .child(quiet(cx.text("meet.assistant.intro"), cx))
            .child(row().flex_wrap().gap(px(8.)).children(quick))
            .child(self.asks(cx))
            .children(problem.map(|problem| trouble(problem, cx)))
            .children(none)
            .children(replies)
            .text_color(cx.paint().on_surface)
    }
}
