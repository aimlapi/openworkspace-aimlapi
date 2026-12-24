//! Polls: asking one, and its card in the conversation, where people vote and see how the others did.

use crate::{
    form::Form,
    frame::{card, foot, percent, quiet_action, share},
    timeline::Timeline,
    wire::Room,
};
use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, Role, SharedString, Styled, Window, div,
    prelude::*, px,
};
use gpui_component::{Disableable, button::ButtonVariants};
use ows_api::chat;
use ows_ui::{
    Answer, Calls, Named, Paints, When, Words, Workspace,
    parts::{column, quiet, row, small_button, symbol, toast, toast_problem},
};

/// What a poll or a question may be answered with: at most ten, each a line of its own.
const OPTIONS: [&str; 10] = [
    "option-1",
    "option-2",
    "option-3",
    "option-4",
    "option-5",
    "option-6",
    "option-7",
    "option-8",
    "option-9",
    "option-10",
];

/// Asks the question, what may be answered and how, and posts the poll.
pub fn ask_poll(room: &Room, thread: Option<String>, window: &mut Window, cx: &mut App) {
    let mut form = Form::new().line(
        "question",
        cx.text("chat.poll.questionField"),
        "",
        window,
        cx,
    );
    for (at, name) in OPTIONS.into_iter().enumerate() {
        let number = i64::try_from(at + 1).unwrap_or(0);
        let label = cx.text_with("chat.poll.optionLabel", &[("number", number.into())]);
        form = form.line(name, label, "", window, cx);
        if at > 1 {
            // Another line comes into sight once the ones before it are filled.
            form = form.only_if(move |form, cx| {
                OPTIONS[..at]
                    .iter()
                    .all(|before| !form.text(before, cx).is_empty())
            });
        }
    }
    let anonymous = Some(cx.text("chat.poll.anonymousMeans"));
    let form = form
        .switch("multiple", cx.text("chat.poll.multiple"), false, None, None)
        .switch(
            "anonymous",
            cx.text("chat.poll.anonymous"),
            false,
            anonymous,
            None,
        )
        .line(
            "close-in",
            cx.text("chat.poll.closeInField"),
            "",
            window,
            cx,
        );
    let conversation = room.id.clone();
    form.open(
        cx.text("chat.poll.createTitle"),
        cx.text("chat.poll.createSubmit"),
        move |form, window, cx| {
            let question = form.text("question", cx);
            let options: Vec<_> = OPTIONS.iter().map(|name| form.text(name, cx)).collect();
            let options: Vec<_> = options
                .into_iter()
                .filter(|words| !words.is_empty())
                .collect();
            if question.is_empty() || options.len() < 2 {
                return form.refuse(cx.text("chat.poll.incomplete"), cx);
            }
            let input = chat::PollCreateInput {
                conversation: conversation.clone(),
                thread: thread.clone(),
                question,
                options,
                multiple: Some(form.is("multiple")),
                anonymous: Some(form.is("anonymous")),
                closes_at: None,
                close_in_minutes: form.number("close-in", cx),
            };
            form.send::<chat::PollCreate>(input, window, cx, |_, _, _| {});
        },
        window,
        cx,
    );
}

impl Timeline {
    /// What came of voting, closing or answering: the message as it is now.
    pub fn acted(
        &mut self,
        message: &str,
        answer: Answer<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.busy.remove(message);
        match answer {
            Ok(()) => self.read_one(message, cx),
            Err(error) => toast_problem(&error, window, cx),
        }
        cx.notify();
    }
    fn vote(
        &mut self,
        poll: &chat::poll_get::Poll,
        options: Vec<i64>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = chat::PollVoteInput {
            conversation: poll.conversation.clone(),
            poll: poll.id.clone(),
            options,
        };
        let message = poll.message_id.clone();
        self.picked.remove(&poll.id);
        self.busy.insert(message.clone());
        cx.call_in::<chat::PollVote>(window, input, move |this, answer, window, cx| {
            this.acted(&message, answer.map(|_| ()), window, cx);
        });
        cx.notify();
    }

    pub fn poll_card(&self, poll: &chat::poll_get::Poll, cx: &mut Context<Self>) -> AnyElement {
        let me = &Workspace::of(cx).me.user.id;
        let open = poll.state == "open";
        let manages = poll.created_by == *me || self.room.role.as_deref() == Some("manager");
        let sealed = poll.anonymous && poll.has_voted;
        // Several answers, and those nobody can take back, are given with a button; one is given with a click.
        let gathers = poll.multiple || poll.anonymous;
        let mine = poll.my_votes.clone().unwrap_or_default();
        let picked = self.picked.get(&poll.id).cloned();
        let picked = picked.unwrap_or_else(|| mine.clone());
        let busy = self.busy.contains(&poll.message_id);
        let votes: i64 = poll.options.iter().map(|option| option.count).sum();
        let of = if poll.multiple {
            poll.total_voters
        } else {
            votes
        };

        let mut about = vec![cx.text(if poll.multiple {
            "chat.poll.multiBadge"
        } else {
            "chat.poll.singleBadge"
        })];
        about.extend(poll.anonymous.then(|| cx.text("chat.poll.anonymousBadge")));
        if let Some(at) = poll.closes_at.filter(|_| open) {
            let time = cx.clock().short(at);
            about.push(cx.text_with("chat.poll.closesAt", &[("time", (&time).into())]));
        }
        let state = cx.text(&format!("chat.poll.state.{}", poll.state));

        let options = poll.options.iter().map(|option| {
            let at = option.index;
            let own = if gathers && open && !sealed {
                picked.contains(&at)
            } else {
                mine.contains(&at)
            };
            let (poll_now, picked) = (poll.clone(), picked.clone());
            let id = SharedString::from(format!("{} {at}", poll.id));
            let words = SharedString::from(option.text.clone());
            let pick = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                if !gathers {
                    let options = if own { vec![] } else { vec![at] };
                    return this.vote(&poll_now, options, window, cx);
                }
                let mut picked = picked.clone();
                if !poll_now.multiple {
                    picked = vec![at];
                } else if own {
                    picked.retain(|kept| *kept != at);
                } else {
                    picked.push(at);
                    picked.sort_unstable();
                }
                this.picked.insert(poll_now.id.clone(), picked);
                cx.notify();
            };
            let takes = open && !sealed;
            let sign = own.then(|| symbol("check").size(px(16.)).flex_none());
            let empty = (!own && takes && poll.multiple).then(|| {
                let edge = cx.paint().outline;
                let sign = div().size(px(14.)).m(px(1.)).flex_none().rounded(px(4.));
                sign.border_1().border_color(edge)
            });
            let shown = row()
                .gap(px(6.))
                .children(sign)
                .children(empty)
                .child(div().min_w_0().child(words.clone()));
            let voters = option
                .voters
                .iter()
                .flatten()
                .map(|id| self.room.name_of(id, cx));
            let voters: Vec<SharedString> = voters.collect();
            let voters = (!poll.anonymous && !voters.is_empty()).then(|| voters.join(", ").into());
            let told = (option.count, percent(option.count, of));
            let role = if poll.multiple {
                Role::CheckBox
            } else {
                Role::RadioButton
            };
            share(shown.into_any_element(), told, own, voters, cx)
                .id(id)
                .role(role)
                .aria_label(words)
                .aria_selected(own)
                .when(takes && !busy, |choice| {
                    choice
                        .tab_index(0)
                        .cursor_pointer()
                        .hover(|choice| choice.border_color(cx.paint().primary))
                        .on_click(cx.listener(move |this, _, window, cx| pick(this, window, cx)))
                })
                .named(format!("vote {}", option.text))
                .into_any_element()
        });
        let options: Vec<_> = options.collect();

        let cast = (open && gathers && !sealed).then(|| {
            let (poll, options) = (poll.clone(), picked.clone());
            small_button(SharedString::from(format!("cast {}", poll.id)))
                .primary()
                .label(cx.text("chat.poll.castVote"))
                .disabled(busy || options.is_empty())
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.vote(&poll, options.clone(), window, cx)
                }))
                .named("cast-vote")
        });
        let manage = (open && manages).then(|| {
            let (remind, close) = (poll.clone(), poll.clone());
            let remind =
                quiet_action(
                    format!("remind {}", poll.id),
                    cx.text("chat.poll.remind"),
                    cx,
                )
                .on_click(cx.listener(move |_, _, window, cx| {
                    let input = chat::PollRemindInput {
                        conversation: remind.conversation.clone(),
                        poll: remind.id.clone(),
                    };
                    cx.call_in::<chat::PollRemind>(window, input, |_, answer, window, cx| {
                        match answer {
                            Ok(told) if told.pending_count > 0 => {
                                let count = [("count", told.pending_count.into())];
                                toast(cx.text_with("chat.poll.reminded", &count), window, cx);
                            }
                            Ok(_) => toast(cx.text("chat.poll.everyoneVoted"), window, cx),
                            Err(error) => toast_problem(&error, window, cx),
                        }
                    });
                }))
                .named("remind-poll");
            let close = quiet_action(format!("close {}", poll.id), cx.text("chat.poll.close"), cx)
                .on_click(cx.listener(move |_, _, window, cx| {
                    let input = chat::PollCloseInput {
                        conversation: close.conversation.clone(),
                        poll: close.id.clone(),
                    };
                    let message = close.message_id.clone();
                    cx.call_in::<chat::PollClose>(
                        window,
                        input,
                        move |this, answer, window, cx| {
                            this.acted(&message, answer.map(|_| ()), window, cx);
                        },
                    );
                }))
                .named("close-poll");
            row().gap(px(2.)).child(remind).child(close)
        });
        let said = (sealed && open).then(|| quiet(cx.text("chat.poll.anonVoted"), cx));
        let total = cx.text_with(
            "chat.poll.votersTotal",
            &[("count", poll.total_voters.into())],
        );
        let actions = row().children(manage).children(cast);
        card(
            "checklist",
            &poll.question,
            about.join(" \u{b7} "),
            Some(state),
            cx,
        )
        .child(column().gap(px(6.)).children(options))
        .children(said)
        .child(foot(quiet(total, cx), actions, cx))
        .named(format!("poll {}", poll.question))
        .into_any_element()
    }
}
