//! Polls and quizzes. A quiz is a poll with right answers, which are told when it is closed.

use super::{super::Room, Does, Doing, nothing};
use crate::page::parts::trouble;
use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, FontWeight, IntoElement, ParentElement,
    Render, SharedString, Styled, Subscription, Window, div, prelude::*, px, relative,
};
use gpui_component::{
    Disableable,
    button::{Button, ButtonVariants},
    checkbox::Checkbox,
    input::{Input, InputEvent, InputState},
    radio::Radio,
};
use ows_api::meet::{
    PollClose, PollCloseInput, PollCreate, PollCreateInput, PollGet, PollGetInput, PollVote,
    PollVoteInput,
    poll_close::{Option2 as Choice, Poll},
};
use ows_ui::{
    Calls, Loaded, Named, Paints, Words,
    parts::{card, chip, column, failed, quiet, row, symbol, waiting_rows},
};
use std::collections::HashMap;

// `INTERACTION_LIMITS` of `platform/core/src/call-interaction.ts`.
const QUESTION: usize = 300;
const CHOICE: usize = 150;
const EXPLAINED: usize = 500;
const CHOICES: usize = 10;

pub struct Polls {
    room: Entity<Room>,
    quiz: bool,
    polls: Loaded<Vec<Poll>>,
    /// What the person marked and has not sent yet.
    marked: HashMap<String, Vec<String>>,
    writes: Option<New>,
    doing: Doing,
    _subscriptions: Vec<Subscription>,
}

/// A poll that is being written.
struct New {
    question: Entity<InputState>,
    explained: Entity<InputState>,
    choices: Vec<Entity<InputState>>,
    right: Vec<usize>,
    many: bool,
    anonymous: bool,
}

fn written(field: &Entity<InputState>, most: usize, cx: &App) -> String {
    field.read(cx).value().trim().chars().take(most).collect()
}

impl Polls {
    pub fn new(room: Entity<Room>, quiz: bool, _: &mut Window, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![
            cx.observe(&room, |_, _, cx| cx.notify()),
            cx.follow(&["meet.poll."], Self::read),
        ];
        let mut this = Self {
            room,
            quiz,
            polls: Loaded::Waiting,
            marked: HashMap::new(),
            writes: None,
            doing: Doing::default(),
            _subscriptions: subscriptions,
        };
        this.read(cx);
        this
    }

    fn call(&self, cx: &App) -> String {
        self.room.read(cx).id().unwrap_or_default().to_owned()
    }

    fn line(text: SharedString, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let line = cx.new(|cx| InputState::new(window, cx).placeholder(text));
        cx.subscribe_in(&line, window, |this, _, event, window, cx| {
            match event {
                InputEvent::PressEnter { .. } => this.create(window, cx),
                // What was missing is being written.
                InputEvent::Change => {
                    this.doing.problem = None;
                    cx.notify();
                }
                _ => {}
            }
        })
        .detach();
        line
    }

    fn choice(at: usize, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let number = [("number", (at + 1).into())];
        let text = cx.text_with("meet.interaction.optionPlaceholder", &number);
        Self::line(text, window, cx)
    }

    fn write(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let question = if self.quiz {
            "meet.interaction.quizQuestionPlaceholder"
        } else {
            "meet.interaction.pollQuestionPlaceholder"
        };
        let question = Self::line(cx.text(question), window, cx);
        let explained = cx.text("meet.interaction.quizExplanationPlaceholder");
        question.update(cx, |field, cx| field.focus(window, cx));
        self.writes = Some(New {
            question,
            explained: Self::line(explained, window, cx),
            choices: (0..2).map(|at| Self::choice(at, window, cx)).collect(),
            right: vec![0],
            many: false,
            anonymous: false,
        });
        self.doing.problem = None;
        cx.notify();
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(new) = self.writes.as_ref().filter(|_| !self.doing.busy) else {
            return;
        };
        let question = written(&new.question, QUESTION, cx);
        let all = new.choices.iter().enumerate();
        let all = all.map(|(at, field)| (at, written(field, CHOICE, cx)));
        // A line that was left empty is no answer, and the right ones keep to theirs.
        let all: Vec<_> = all.filter(|(_, text)| !text.is_empty()).collect();
        let right = all.iter().enumerate();
        let right = right.filter(|(_, (at, _))| new.right.contains(at));
        let right: Vec<_> = right.map(|(at, _)| at as i64).collect();
        if question.is_empty() || all.len() < 2 || self.quiz && right.is_empty() {
            self.doing.problem = Some(cx.text("meet.interaction.pollValidation"));
            return cx.notify();
        }
        let explained = written(&new.explained, EXPLAINED, cx);
        let kind = if self.quiz { "quiz" } else { "poll" };
        let input = PollCreateInput {
            call: self.call(cx),
            kind: Some(kind.into()),
            question,
            options: all.into_iter().map(|(_, text)| text).collect(),
            multiple_choice: Some(new.many),
            anonymous: Some(new.anonymous),
            correct_options: self.quiz.then_some(right),
            explanation: Some(explained).filter(|text| self.quiz && !text.is_empty()),
            ..Default::default()
        };
        self.act::<PollCreate>(input, window, cx, |this, _, _| this.writes = None);
    }

    fn mark(&mut self, poll: &Poll, choice: &str, cx: &mut Context<Self>) {
        let marked = self.marked.entry(poll.id.clone()).or_default();
        let known = marked.iter().position(|it| it == choice);
        match known {
            Some(at) if poll.multiple_choice => _ = marked.remove(at),
            Some(_) => {}
            None => {
                if !poll.multiple_choice {
                    marked.clear();
                }
                marked.push(choice.to_owned());
            }
        }
        cx.notify();
    }

    fn draw_new(&self, new: &New, cx: &mut Context<Self>) -> Div {
        let place = |field: &Entity<InputState>, name: String| {
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .child(Input::new(field))
                .named(name)
        };
        let choices = new.choices.iter().enumerate().map(|(at, field)| {
            let right = self.quiz.then(|| {
                let on = new.right.contains(&at);
                let number = [("number", (at + 1).into())];
                let label = cx.text_with("meet.interaction.quizMarkCorrect", &number);
                let name = format!("right {}", at + 1);
                let then = cx.listener(move |this, _: &bool, _, cx| {
                    let Some(new) = &mut this.writes else { return };
                    let known = new.right.iter().position(|it| *it == at);
                    match known {
                        Some(known) if new.many => _ = new.right.remove(known),
                        _ if new.many => new.right.push(at),
                        _ => new.right = vec![at],
                    }
                    cx.notify();
                });
                let id = SharedString::from(name.clone());
                let mark = if new.many {
                    Checkbox::new(id)
                        .checked(on)
                        .tooltip(label)
                        .on_click(then)
                        .into_any_element()
                } else {
                    Radio::new(id)
                        .checked(on)
                        .tooltip(label)
                        .on_click(then)
                        .into_any_element()
                };
                div().relative().flex_none().child(mark).named(name)
            });
            row()
                .gap(px(8.))
                .children(right)
                .child(place(field, format!("choice {}", at + 1)))
        });
        let choices: Vec<_> = choices.collect();
        let more = (new.choices.len() < CHOICES).then(|| {
            Button::new("add-choice")
                .ghost()
                .icon(symbol("add").size(px(18.)))
                .label(cx.text("meet.interaction.addOption"))
                .on_click(cx.listener(|this, _, window, cx| {
                    let Some(at) = this.writes.as_ref().map(|new| new.choices.len()) else {
                        return;
                    };
                    let field = Self::choice(at, window, cx);
                    field.update(cx, |field, cx| field.focus(window, cx));
                    if let Some(new) = &mut this.writes {
                        new.choices.push(field);
                    }
                    cx.notify();
                }))
                .named("add-choice")
        });
        let explained = self.quiz.then(|| place(&new.explained, "explained".into()));
        let many = Checkbox::new("many")
            .checked(new.many)
            .label(cx.text("meet.interaction.multipleChoice"))
            .on_click(cx.listener(|this, on: &bool, _, cx| {
                if let Some(new) = &mut this.writes {
                    new.many = *on;
                    if !on {
                        new.right.truncate(1);
                        if new.right.is_empty() {
                            new.right.push(0);
                        }
                    }
                }
                cx.notify();
            }));
        let anonymous = Checkbox::new("anonymous")
            .checked(new.anonymous)
            .label(cx.text("meet.interaction.anonymous"))
            .on_click(cx.listener(|this, on: &bool, _, cx| {
                if let Some(new) = &mut this.writes {
                    new.anonymous = *on;
                }
                cx.notify();
            }));
        let starts = if self.quiz {
            "meet.interaction.quizLaunch"
        } else {
            "meet.interaction.pollLaunch"
        };
        let cancel = Button::new("leave-poll")
            .ghost()
            .label(cx.text("meet.hosting.cancel"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.writes = None;
                this.doing.problem = None;
                cx.notify();
            }))
            .named("leave-poll");
        let starts = Button::new("start-poll")
            .primary()
            .label(cx.text(starts))
            .loading(self.doing.busy)
            .on_click(cx.listener(|this, _, window, cx| this.create(window, cx)))
            .named("start-poll");
        column()
            .gap(px(10.))
            .child(row().child(place(&new.question, "question".into())))
            .children(choices)
            .children(more.map(|more| row().child(div().relative().child(more))))
            .children(explained.map(|explained| row().child(explained)))
            .child(div().relative().child(many).named("many"))
            .child(div().relative().child(anonymous).named("anonymous"))
            .child(
                row()
                    .justify_end()
                    .gap(px(8.))
                    .child(div().relative().child(cancel))
                    .child(div().relative().child(starts)),
            )
    }

    fn draw_choice(&self, poll: &Poll, choice: &Choice, cx: &mut Context<Self>) -> Div {
        let paint = cx.paint();
        let votes = choice.votes;
        let share = match votes {
            Some(votes) if poll.total_votes > 0 => votes as f32 / poll.total_votes as f32,
            _ => 0.,
        };
        let right = choice.correct == Some(true);
        let open = poll.state == "open" && !poll.has_voted;
        let text = SharedString::from(choice.text.clone());
        let words = if open {
            let marked = self.marked.get(&poll.id);
            let on = marked.is_some_and(|marked| marked.contains(&choice.id));
            let (known, id) = (poll.clone(), choice.id.clone());
            let then = cx.listener(move |this, _: &bool, _, cx| this.mark(&known, &id, cx));
            let id = SharedString::from(choice.id.clone());
            let mark = if poll.multiple_choice {
                let mark = Checkbox::new(id).checked(on).label(text.clone());
                mark.on_click(then).into_any_element()
            } else {
                let mark = Radio::new(id).checked(on).label(text.clone());
                mark.on_click(then).into_any_element()
            };
            div()
                .relative()
                .child(mark)
                .named(format!("mark {text}"))
                .into_any_element()
        } else {
            let count = votes.map(|votes| format!("{votes} ({}%)", (share * 100.).round() as i64));
            let tick = right.then(|| symbol("check").size(px(16.)).text_color(paint.success));
            row()
                .gap(px(6.))
                .children(tick)
                .child(div().flex_1().min_w_0().child(text.clone()))
                .children(count.map(|count| quiet(count, cx)))
                .into_any_element()
        };
        let bar = votes.map(|_| {
            let fill = if right { paint.success } else { paint.primary };
            div()
                .h(px(6.))
                .w_full()
                .rounded_full()
                .bg(paint.surface_container_high)
                .child(div().h_full().w(relative(share)).rounded_full().bg(fill))
        });
        let voters = choice.voters.as_ref().filter(|_| !poll.anonymous);
        let voters = voters.map(|voters| {
            let names: Vec<_> = voters.iter().map(|it| it.name.as_str()).collect();
            names.join(", ")
        });
        let voters = voters.filter(|voters| !voters.is_empty());
        column()
            .gap(px(4.))
            .child(words)
            .children(bar)
            .children(voters.map(|voters| {
                quiet(voters, cx)
                    .relative()
                    .text_size(px(12.))
                    .named(format!("voters {text}"))
            }))
    }

    fn draw(&self, poll: &Poll, cx: &mut Context<Self>) -> AnyElement {
        let paint = cx.paint();
        let open = poll.state == "open";
        let state = cx.text(if open {
            "meet.interaction.stateLive"
        } else {
            "meet.interaction.stateClosed"
        });
        let state = if open {
            chip(state, paint.primary_container, paint.on_primary_container)
        } else {
            chip(state, paint.surface_container_high, paint.on_surface)
        };
        let count = [("count", poll.total_votes.into())];
        let mut about = vec![cx.text_with("meet.interaction.voteCount", &count)];
        if poll.anonymous {
            about.push(cx.text("meet.interaction.anonymousBadge"));
        }
        if poll.has_voted {
            about.push(cx.text("meet.interaction.votedBadge"));
        }
        let choices = poll.options.iter();
        let choices: Vec<_> = choices.map(|it| self.draw_choice(poll, it, cx)).collect();
        let explained = poll.explanation.clone().filter(|text| !text.is_empty());
        let summary = poll.quiz_summary.as_ref().filter(|_| !open).map(|summary| {
            let given = [
                ("correct", summary.correct_count.into()),
                ("total", summary.total_responses.into()),
                ("accuracy", summary.accuracy.to_string().into()),
            ];
            let scores = summary.scores.iter().flatten().map(|score| {
                row()
                    .justify_between()
                    .child(score.name.clone())
                    .child(format!("{}%", score.score))
            });
            column()
                .gap(px(4.))
                .p(px(10.))
                .rounded(px(8.))
                .bg(paint.surface_container)
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(cx.text_with("meet.interaction.quizScoreSummary", &given)),
                )
                .children(scores)
        });
        let votes = (open && !poll.has_voted).then(|| {
            let marked = self.marked.get(&poll.id).cloned().unwrap_or_default();
            let text = if self.quiz {
                "meet.interaction.quizSubmit"
            } else {
                "meet.interaction.pollVote"
            };
            let id = poll.id.clone();
            Button::new("vote")
                .primary()
                .label(cx.text(text))
                .disabled(marked.is_empty() || self.doing.busy)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let input = PollVoteInput {
                        call: this.call(cx),
                        poll: id.clone(),
                        options: marked.clone(),
                    };
                    this.act::<PollVote>(input, window, cx, |_, _, _| {});
                }))
                .named("vote")
        });
        let closes = (open && self.room.read(cx).hosts()).then(|| {
            let text = if self.quiz {
                "meet.interaction.quizClose"
            } else {
                "meet.interaction.pollClose"
            };
            let id = poll.id.clone();
            Button::new("close-poll")
                .label(cx.text(text))
                .disabled(self.doing.busy)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let input = PollCloseInput {
                        call: this.call(cx),
                        poll: id.clone(),
                        show_results: Some(true),
                    };
                    this.act::<PollClose>(input, window, cx, |_, _, _| {});
                }))
                .named("close-poll")
        });
        let acts = (votes.is_some() || closes.is_some()).then(|| {
            row()
                .flex_wrap()
                .gap(px(8.))
                .children(votes.map(|it| div().relative().child(it)))
                .children(closes.map(|it| div().relative().child(it)))
        });
        card(cx)
            .id(SharedString::from(poll.id.clone()))
            .relative()
            .p(px(14.))
            .gap(px(10.))
            .child(
                row()
                    .items_start()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .font_weight(FontWeight::MEDIUM)
                            .child(poll.question.clone()),
                    )
                    .child(state),
            )
            .child(quiet(about.join(" \u{b7} "), cx))
            .children(choices)
            .children(explained.map(|text| quiet(text, cx)))
            .children(summary)
            .children(acts)
            .named(format!("poll {}", poll.question))
            .into_any_element()
    }
}

impl Does for Polls {
    fn doing(&mut self) -> &mut Doing {
        &mut self.doing
    }
    fn read(&mut self, cx: &mut Context<Self>) {
        let input = PollGetInput {
            call: self.call(cx),
            kind: Some(if self.quiz { "quiz" } else { "poll" }.into()),
            ..Default::default()
        };
        cx.call::<PollGet>(input, |this, answer, _| {
            this.polls.take(answer.map(|answer| answer.polls));
        });
    }
}

impl Render for Polls {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hosts = self.room.read(cx).hosts();
        let new = self.writes.as_ref().filter(|_| hosts);
        let new = new.map(|new| self.draw_new(new, cx));
        let starts = (hosts && new.is_none()).then(|| {
            let text = if self.quiz {
                "meet.interaction.quizStart"
            } else {
                "meet.interaction.pollStart"
            };
            let button = Button::new("new-poll")
                .icon(symbol("add").size(px(18.)))
                .label(cx.text(text))
                .on_click(cx.listener(|this, _, window, cx| this.write(window, cx)))
                .named("new-poll");
            row().child(div().relative().child(button))
        });
        let polls = match &self.polls {
            Loaded::Waiting => waiting_rows(2).into_any_element(),
            Loaded::Failed(error) => {
                failed(error, cx.listener(|this, _, _, cx| this.read(cx)), cx).into_any_element()
            }
            Loaded::Ready(polls) if polls.is_empty() && new.is_none() => {
                let text = if self.quiz {
                    "meet.interaction.quizEmpty"
                } else {
                    "meet.interaction.pollEmpty"
                };
                nothing(cx.text(text), cx).into_any_element()
            }
            Loaded::Ready(polls) => {
                let polls: Vec<_> = polls.iter().rev().map(|poll| self.draw(poll, cx)).collect();
                column().gap(px(12.)).children(polls).into_any_element()
            }
        };
        let problem = self.doing.problem.clone();
        column()
            .gap(px(14.))
            .children(problem.map(|problem| trouble(problem, cx)))
            .children(starts)
            .children(new)
            .child(polls)
    }
}
