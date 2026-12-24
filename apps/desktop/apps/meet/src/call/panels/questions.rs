//! Questions to whoever leads the call: asked, voted up, answered, put aside.

use super::{super::Room, Does, Doing, nothing};
use crate::page::parts::trouble;
use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, FontWeight, IntoElement, ParentElement,
    Render, SharedString, Styled, Subscription, Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::{Input, InputEvent, InputState, Textarea, TextareaState},
};
use ows_api::meet::{
    QuestionAnswer, QuestionAnswerInput, QuestionHide, QuestionHideInput, QuestionList,
    QuestionListInput, QuestionSubmit, QuestionSubmitInput, QuestionVote, QuestionVoteInput,
    question_list::Question,
};
use ows_ui::{
    Calls, Loaded, Named, Paints, Words,
    parts::{card, chip, column, failed, icon_button, quiet, row, symbol, waiting_rows},
    pick::choice_button,
};

// `INTERACTION_LIMITS` of `platform/core/src/call-interaction.ts`.
const LONGEST: usize = 1000;
const ANSWER: usize = 2000;
const ORDERS: [(&str, &str); 3] = [
    ("popular", "meet.interaction.qaSortPopular"),
    ("oldest", "meet.interaction.qaSortOldest"),
    ("newest", "meet.interaction.qaSortNewest"),
];

pub struct Questions {
    room: Entity<Room>,
    questions: Loaded<Vec<Question>>,
    order: String,
    field: Entity<TextareaState>,
    anonymous: bool,
    /// The question that is being answered.
    answers: Option<String>,
    answer: Entity<InputState>,
    doing: Doing,
    _subscriptions: Vec<Subscription>,
}

impl Questions {
    pub fn new(room: Entity<Room>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = cx.text("meet.interaction.qaPlaceholder");
        let field = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 6)
                .placeholder(hint)
        });
        let hint = cx.text("meet.interaction.qaAnswerPlaceholder");
        let answer = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let subscriptions = vec![
            cx.observe(&room, |_, _, cx| cx.notify()),
            cx.observe(&field, |_, _, cx| cx.notify()),
            cx.subscribe_in(&answer, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.settle(window, cx);
                }
            }),
            cx.follow(&["meet.question."], Self::read),
        ];
        let mut this = Self {
            room,
            questions: Loaded::Waiting,
            order: ORDERS[0].0.into(),
            field,
            anonymous: false,
            answers: None,
            answer,
            doing: Doing::default(),
            _subscriptions: subscriptions,
        };
        this.read(cx);
        this
    }

    fn call(&self, cx: &App) -> String {
        self.room.read(cx).id().unwrap_or_default().to_owned()
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.field.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        let input = QuestionSubmitInput {
            call: self.call(cx),
            text: text.chars().take(LONGEST).collect(),
            anonymous: Some(self.anonymous),
        };
        self.act::<QuestionSubmit>(input, window, cx, |this, window, cx| {
            this.anonymous = false;
            this.field
                .update(cx, |field, cx| field.set_value("", window, cx));
        });
    }

    fn vote(&mut self, question: &Question, window: &Window, cx: &mut Context<Self>) {
        let input = QuestionVoteInput {
            call: self.call(cx),
            question: question.id.clone(),
            upvote: Some(!question.upvoted_by_me),
        };
        self.act::<QuestionVote>(input, window, cx, |_, _, _| {});
    }

    fn hide(&mut self, question: &Question, window: &Window, cx: &mut Context<Self>) {
        let input = QuestionHideInput {
            call: self.call(cx),
            question: question.id.clone(),
            hidden: Some(question.state != "hidden"),
        };
        self.act::<QuestionHide>(input, window, cx, |_, _, _| {});
    }

    /// Marks the question as answered, with what was written or without.
    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(question) = self.answers.clone().filter(|_| !self.doing.busy) else {
            return;
        };
        let answer = self.answer.read(cx).value().trim().to_owned();
        let answer: String = answer.chars().take(ANSWER).collect();
        let input = QuestionAnswerInput {
            call: self.call(cx),
            question,
            answer: Some(answer).filter(|answer| !answer.is_empty()),
            assigned_to: None,
        };
        self.act::<QuestionAnswer>(input, window, cx, |this, _, _| this.answers = None);
    }

    fn open_answer(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let same = self.answers.as_ref() == Some(&id);
        self.answers = (!same).then_some(id);
        self.answer.update(cx, |answer, cx| {
            answer.set_value("", window, cx);
            answer.focus(window, cx);
        });
        cx.notify();
    }

    fn draw(&self, question: &Question, hosts: bool, cx: &mut Context<Self>) -> AnyElement {
        let paint = cx.paint();
        let text = SharedString::from(question.text.clone());
        let hidden = question.state == "hidden";
        let author = question.author.as_ref().map(|author| author.name.clone());
        let author: SharedString = match author {
            Some(name) => name.into(),
            None => cx.text("meet.interaction.anonymousBadge"),
        };
        let state = match question.state.as_str() {
            "answered" => Some(chip(
                cx.text("meet.interaction.qaAnswered"),
                paint.primary_container,
                paint.on_primary_container,
            )),
            "hidden" => Some(chip(
                cx.text("meet.interaction.qaHidden"),
                paint.surface_container_high,
                paint.on_surface,
            )),
            _ => None,
        };
        let (voted, seen, id) = (question.clone(), question.clone(), question.id.clone());
        let mine = question.upvoted_by_me;
        let vote = Button::new(SharedString::from(format!("vote {id}")))
            .small()
            .icon(symbol("arrow_upward").size(px(16.)))
            .label(question.upvotes.to_string())
            .accessibility_label(cx.text("meet.call.upvote"))
            .tooltip(cx.text("meet.call.upvote"))
            .disabled(hidden || self.doing.busy)
            .when(mine, |button| button.primary())
            .on_click(cx.listener(move |this, _, window, cx| this.vote(&voted, window, cx)))
            .named(format!("upvote {text}"));
        let answers = (hosts && question.state == "open").then(|| {
            let id = id.clone();
            Button::new(SharedString::from(format!("answer {id}")))
                .small()
                .ghost()
                .icon(symbol("check").size(px(16.)))
                .label(cx.text("meet.interaction.qaMarkAnswered"))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_answer(id.clone(), window, cx);
                }))
                .named(format!("answer {text}"))
        });
        let hides = hosts.then(|| {
            let (icon, label) = if hidden {
                ("visibility", "meet.interaction.qaRestore")
            } else {
                ("visibility_off", "meet.interaction.qaHide")
            };
            let id = SharedString::from(format!("hide {id}"));
            icon_button(id, icon, cx.text(label))
                .small()
                .on_click(cx.listener(move |this, _, window, cx| this.hide(&seen, window, cx)))
                .named(format!("hide {text}"))
        });
        let place = |it| div().relative().child(it);
        let writes = (hosts && self.answers.as_ref() == Some(&question.id)).then(|| {
            let keep = Button::new("settle")
                .primary()
                .label(cx.text("meet.interaction.qaConfirmAnswer"))
                .loading(self.doing.busy)
                .on_click(cx.listener(|this, _, window, cx| this.settle(window, cx)))
                .named("settle");
            row()
                .gap(px(8.))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .child(Input::new(&self.answer))
                        .named("the-answer"),
                )
                .child(div().relative().flex_none().child(keep))
        });
        let answer = question.answer_text.clone().filter(|it| !it.is_empty());
        card(cx)
            .id(SharedString::from(question.id.clone()))
            .relative()
            .p(px(12.))
            .gap(px(8.))
            .when(hidden, |card| card.bg(paint.surface_container))
            .child(
                row()
                    .gap(px(8.))
                    .child(quiet(author, cx).flex_1().truncate())
                    .children(state),
            )
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .child(question.text.clone()),
            )
            .children(answer.map(|answer| div().child(answer)))
            .child(
                row()
                    .gap(px(6.))
                    .child(place(vote))
                    .child(div().flex_1())
                    .children(answers.map(place))
                    .children(hides.map(place)),
            )
            .children(writes)
            .named(format!("question {text}"))
            .into_any_element()
    }

    fn asks(&self, cx: &mut Context<Self>) -> Div {
        let empty = self.field.read(cx).value().trim().is_empty();
        let anonymous = Checkbox::new("ask-anonymous")
            .checked(self.anonymous)
            .label(cx.text("meet.interaction.qaAnonymous"))
            .on_click(cx.listener(|this, on: &bool, _, cx| {
                this.anonymous = *on;
                cx.notify();
            }));
        let sends = Button::new("ask-question")
            .primary()
            .label(cx.text("meet.interaction.qaPost"))
            .disabled(empty || self.doing.busy)
            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)))
            .named("ask-question");
        column()
            .gap(px(8.))
            .child(
                div()
                    .relative()
                    .child(Textarea::new(&self.field))
                    .named("the-question"),
            )
            .child(
                row()
                    .gap(px(8.))
                    .justify_between()
                    .child(div().relative().child(anonymous).named("ask-anonymous"))
                    .child(div().relative().child(sends)),
            )
    }
}

impl Does for Questions {
    fn doing(&mut self) -> &mut Doing {
        &mut self.doing
    }
    fn read(&mut self, cx: &mut Context<Self>) {
        let input = QuestionListInput {
            call: self.call(cx),
            sort: Some(self.order.clone()),
            state: None,
        };
        cx.call::<QuestionList>(input, |this, answer, _| {
            this.questions.take(answer.map(|answer| answer.questions));
        });
    }
}

impl Render for Questions {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hosts = self.room.read(cx).hosts();
        let orders = ORDERS.map(|(order, text)| (order.to_owned(), cx.text(text)));
        let this = cx.entity();
        let order = choice_button("order", &self.order, orders.into(), move |order, _, cx| {
            this.update(cx, |this, cx| {
                this.order = order;
                this.read(cx);
                cx.notify();
            });
        });
        let questions = match &self.questions {
            Loaded::Waiting => waiting_rows(2).into_any_element(),
            Loaded::Failed(error) => {
                failed(error, cx.listener(|this, _, _, cx| this.read(cx)), cx).into_any_element()
            }
            Loaded::Ready(all) if all.is_empty() => {
                nothing(cx.text("meet.interaction.qaEmpty"), cx).into_any_element()
            }
            Loaded::Ready(all) => {
                let all: Vec<_> = all.iter().map(|it| self.draw(it, hosts, cx)).collect();
                column().gap(px(10.)).children(all).into_any_element()
            }
        };
        let problem = self.doing.problem.clone();
        column()
            .gap(px(14.))
            .children(problem.map(|problem| trouble(problem, cx)))
            .child(self.asks(cx))
            .child(
                row()
                    .gap(px(8.))
                    .child(quiet(cx.text("meet.interaction.qaSort"), cx))
                    .child(order),
            )
            .child(questions)
    }
}
