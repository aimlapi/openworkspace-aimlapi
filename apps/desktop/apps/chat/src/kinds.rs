//! What a message carries besides its words and files: calls and meetings, a recording, a reminder, a decision that is
//! waited for, and what is thought of an agent's answer.

use crate::{
    actions::now,
    card::is_sound,
    place::RoomPlace,
    poll::card,
    timeline::Timeline,
    wire::{Approval, Notice, Post},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use gpui::{
    AnyElement, App, AppContext, Context, Div, FontWeight, IntoElement, ParentElement,
    SharedString, Styled, Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable, Selectable, Sizable,
    button::{Button, ButtonVariants},
};
use ows_api::{chat, todos};
use ows_client::{Api, transfer};
use ows_ui::{
    Calls, Named, Paints, When, Words, Workspace, enter, open, open_link,
    parts::{Parts, chip, column, quiet, row, symbol},
    voice::Player,
    when,
};
use std::collections::HashMap;

/// The most of attached sound that is played here, an hour of it uncompressed. Longer sound is offered in the browser.
const SOUND: u64 = 120 * 1024 * 1024;

/// The time a meeting or a slot begins, which the workspace gives as `2026-12-24T09:00:00Z`.
fn moment(time: &str) -> Option<i64> {
    let time: jiff::Timestamp = time.parse().ok()?;
    Some(time.as_millisecond())
}
/// `24 Dec 2026, 09:00 – 09:30`
pub fn from_to(start: Option<&str>, end: Option<&str>, cx: &App) -> Option<String> {
    let start = moment(start?)?;
    let Some(end) = end.and_then(moment) else {
        return Some(cx.clock().long(start));
    };
    let same = cx.clock().at(start).date() == cx.clock().at(end).date();
    let end = if same {
        cx.clock().time(end)
    } else {
        cx.clock().long(end)
    };
    Some(format!("{} \u{2013} {end}", cx.clock().long(start)))
}
/// Where a link to a meeting leads: into Meet of the workspace, whichever address the workspace gave it, or to the
/// address itself.
pub fn join(id: String, link: String, cx: &App) -> AnyElement {
    let link = match link.split_once("#/") {
        Some((_, route)) => format!("#/{route}"),
        None => link,
    };
    join_by(id, move |window, cx| open_link(&link, window, cx), cx)
}

/// The button of all of them.
fn join_by(id: String, go: impl Fn(&mut Window, &mut App) + 'static, cx: &App) -> AnyElement {
    let meets = Workspace::of(cx).has("meet");
    Button::new(SharedString::from(id))
        .primary()
        .small()
        .icon(symbol("videocam"))
        .label(cx.text("chat.join"))
        .disabled(!meets)
        .when(!meets, |join| join.tooltip(cx.text("chat.meetingWaits")))
        .on_click(move |_, window, cx| go(window, cx))
        .named("join-meeting")
        .into_any_element()
}

/// A call or a huddle that was started here. Whoever sees it while it runs may join.
pub fn call(post: &Post, notice: &Notice, cx: &App) -> AnyElement {
    let paint = cx.paint();
    let me = &Workspace::of(cx).me.user.id;
    let own = notice.by.as_ref() == Some(me);
    let runs = notice.ended_at.is_none();
    let huddle = notice.mode.as_deref() == Some("huddle");
    let state = match (runs, notice.started_at) {
        (true, Some(_)) => "active",
        (true, None) if own => "calling",
        (true, None) => "incoming",
        (false, Some(_)) => "ended",
        (false, None) => match notice.reason.as_deref() {
            Some("declined") => "declined",
            Some("cancelled" | "left") if own => "cancelled",
            None | Some(_) if own => "noAnswer",
            _ => "missed",
        },
    };
    let words = if huddle {
        cx.text(if runs {
            "chat.huddle.started"
        } else {
            "chat.huddle.ended"
        })
    } else {
        cx.text(&format!("chat.call.{state}"))
    };
    let lasted = notice.started_at.zip(notice.ended_at).filter(|_| !huddle);
    let lasted = lasted.map(|(start, end)| {
        let minutes = ((end - start) as f64 / 60_000.).round() as i64;
        cx.text_with("chat.call.lasted", &[("minutes", minutes.into())])
    });
    let missed = matches!(state, "missed" | "noAnswer" | "cancelled") && !huddle;
    let link = notice.call.clone().filter(|_| runs);
    let link = link.map(|call| {
        let id = format!("join {}", post.id);
        // Whoever presses it wants to be in the call, and not only to see its lobby.
        join_by(id, move |window, cx| enter::join(&call, window, cx), cx)
    });
    let body = row()
        .relative()
        .gap(px(10.))
        .px(px(12.))
        .py(px(8.))
        .border_1()
        .border_color(paint.outline_variant)
        .rounded(px(10.))
        .when(missed, |card| card.text_color(paint.error))
        .child(symbol(if huddle { "headphones" } else { "videocam" }).size(px(20.)))
        .child(div().font_weight(FontWeight::MEDIUM).child(words))
        .children(lasted.map(|lasted| quiet(lasted, cx)))
        .children(link);
    let head = row()
        .gap(px(8.))
        .child(quiet(post.sender.name.clone(), cx))
        .child(quiet(cx.clock().time(post.sent_at), cx));
    column()
        .w_full()
        .items_center()
        .gap(px(2.))
        .py(px(6.))
        .child(head)
        .child(body.named(format!("call {state}")))
        .into_any_element()
}

/// Where a forwarded message came from.
pub fn origin(post: &Post, cx: &App) -> Option<Div> {
    let from = post.forwarded.as_ref()?;
    let time = cx.clock().long(from.sent_at);
    let words = cx.text_with(
        "chat.forward.origin",
        &[
            ("conversation", (&from.conversation_name).into()),
            ("author", (&from.author_name).into()),
            ("time", (&time).into()),
        ],
    );
    let there = from.source.as_ref().and_then(|source| {
        let place = RoomPlace::of(source.conversation.as_ref()?);
        Some(place.message(source.message.as_ref()?).route())
    });
    let there = there.map(|route| {
        Button::new(SharedString::from(format!("original {}", post.id)))
            .link()
            .small()
            .label(cx.text("chat.forward.original"))
            .on_click(move |_, window, cx| open(route.clone(), window, cx))
            .named("open-original")
    });
    // The words and the link wrap beside the sign, not below it.
    let said = row().flex_1().min_w_0().flex_wrap().gap_x(px(6.));
    let line = row()
        .relative()
        .items_start()
        .gap(px(6.))
        .child(symbol("forward").flex_none().mt(px(2.)).size(px(16.)))
        .child(said.child(quiet(words, cx)).children(there));
    Some(div().child(line.named("forwarded")))
}

impl Timeline {
    /// Everything a message carries that is drawn as a card.
    pub fn cards(&self, post: &Post, window: &mut Window, cx: &mut Context<Self>) -> Parts {
        let mut cards: Parts = vec![];
        if !post.is_whole() {
            return cards;
        }
        cards.extend(self.links(post, window, cx));
        cards.extend(post.task.as_ref().map(|task| self.run(post, task, cx)));
        cards.extend(
            post.agent_answer
                .as_ref()
                .map(|answer| self.feedback(post, answer, cx)),
        );
        cards.extend(
            post.todo_reminder
                .as_ref()
                .map(|reminder| self.reminder(post, reminder, cx)),
        );
        cards.extend(
            post.approval_card
                .as_ref()
                .map(|request| self.approval(post, request, cx)),
        );
        cards.extend(
            post.meeting_proposal
                .as_ref()
                .map(|meeting| self.proposal(post, meeting, cx)),
        );
        cards.extend(post.poll.as_ref().map(|poll| self.poll_card(poll, cx)));
        cards.extend(
            post.survey
                .as_ref()
                .map(|survey| self.survey_card(survey, cx)),
        );
        cards.extend(post.meeting.as_ref().map(|meeting| {
            let title = meeting.title.clone();
            let title = title.unwrap_or_else(|| cx.text("chat.meeting").to_string());
            let time = from_to(meeting.start.as_deref(), meeting.end.as_deref(), cx);
            let link = meeting.link.clone();
            let link = link.map(|link| join(format!("join {}", post.id), link, cx));
            card("videocam", &title, time.unwrap_or_default(), None, cx)
                .children(meeting.agenda.clone().map(|agenda| quiet(agenda, cx)))
                .children(meeting.code.clone().map(|code| quiet(code, cx)))
                .child(row().children(link))
                .named("meeting-card")
                .into_any_element()
        }));
        cards
    }

    /// Gives every recording that is there a player of its own, which goes on while its message is scrolled away: a
    /// voice message by the message, and sound that was attached by the file.
    pub fn lay_players(&mut self, cx: &mut Context<Self>) {
        let mut before = std::mem::take(&mut self.players);
        let mut players = HashMap::new();
        for post in self.root.iter().chain(self.posts()) {
            if !post.is_whole() {
                continue;
            }
            let route = RoomPlace::of(&post.conversation).thread(post.thread.as_deref());
            let route = route.message(&post.id).route();
            let mut add = |id: &str, made: &dyn Fn(&mut Context<Player>) -> Player| {
                let kept = before.remove(id).unwrap_or_else(|| {
                    let (route, message) = (route.clone(), post.id.clone());
                    let player = cx.new(|cx| made(cx).or_in_browser(route));
                    // Why it does not play stands below it.
                    let grows = cx.observe(&player, move |this, _, cx| this.measure(&message, cx));
                    (player, grows)
                });
                players.insert(id.to_owned(), kept);
            };
            if let Some(voice) = &post.voice {
                add(&post.id, &|cx| {
                    let input = chat::VoiceGetInput {
                        conversation: post.conversation.clone(),
                        message: post.id.clone(),
                    };
                    let fetch = move |api: &Api| {
                        let voice = api.call::<chat::VoiceGet>(&input)?;
                        Ok((voice.audio, voice.media_type))
                    };
                    Player::new(Some(voice.seconds), voice.waveform.clone(), fetch, cx)
                });
            }
            for file in post.files.iter().filter(|file| is_sound(file)) {
                add(&file.id, &|cx| {
                    let path = transfer::content_of(&file.id);
                    let fetch = move |api: &Api| {
                        let (kind, sound) = api.bytes(&path, SOUND)?;
                        Ok((STANDARD.encode(sound), kind))
                    };
                    Player::new(None, vec![], fetch, cx)
                });
            }
        }
        self.players = players;
    }

    /// A recording: how loud it was, how long it is, and its words once they are written down.
    pub fn voice(&self, post: &Post, cx: &mut Context<Self>) -> Option<AnyElement> {
        let paint = cx.paint();
        let voice = post.voice.as_ref().filter(|_| post.is_whole())?;
        let (player, _) = self.players.get(&post.id)?;
        let shows = self.unfolded.contains(&post.id);
        let words = match voice.transcript.as_str() {
            "ready" if !post.text.is_empty() => {
                let id = post.id.clone();
                let label = if shows {
                    "chat.voice.hideTranscript"
                } else {
                    "chat.voice.viewTranscript"
                };
                let button = Button::new(SharedString::from(format!("transcript {id}")))
                    .link()
                    .small()
                    .label(cx.text(label))
                    .on_click(cx.listener(move |this, _, _, cx| this.unfold(&id, cx)))
                    .named("transcript");
                Some(button.into_any_element())
            }
            "pending" => Some(quiet(cx.text("chat.voice.transcribing"), cx).into_any_element()),
            "failed" => Some(quiet(cx.text("chat.voice.noTranscript"), cx).into_any_element()),
            _ => None,
        };
        let line = row()
            .relative()
            .pl(px(4.))
            .pr(px(12.))
            .py(px(4.))
            .rounded(px(20.))
            .bg(paint.surface_container)
            .child(player.clone());
        let said = shows.then(|| div().child(post.text.clone()));
        Some(
            column()
                .items_start()
                .gap(px(4.))
                .child(line.named("voice"))
                .children(words)
                .children(said)
                .into_any_element(),
        )
    }
    pub fn unfold(&mut self, id: &str, cx: &mut Context<Self>) {
        if !self.unfolded.remove(id) {
            self.unfolded.insert(id.to_owned());
        }
        cx.notify();
    }

    /// Whether an agent's answer was right. Where someone says it was not, it is marked until a manager set it right.
    fn feedback(
        &self,
        post: &Post,
        answer: &chat::message_get::AgentAnswer,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let paint = cx.paint();
        let disputed = answer.disputed == Some(true);
        let mine = answer.mine.as_deref();
        let busy = self.busy.contains(&post.id);
        let say = |verdict: &'static str, label: &str, cx: &mut Context<Self>| {
            let id = post.id.clone();
            Button::new(SharedString::from(format!("{verdict} {id}")))
                .ghost()
                .small()
                .label(cx.text(label))
                .selected(mine == Some(verdict))
                .disabled(busy)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let input = chat::AgentFeedbackInput {
                        conversation: this.room.id.clone(),
                        message: id.clone(),
                        verdict: verdict.to_owned(),
                    };
                    let id = id.clone();
                    this.busy.insert(id.clone());
                    cx.call_in::<chat::AgentFeedback>(
                        window,
                        input,
                        move |this, answer, window, cx| {
                            this.acted(&id, answer.map(|_| ()), window, cx);
                        },
                    );
                    cx.notify();
                }))
                .named(format!("answer {verdict}"))
        };
        let corrects = disputed && self.room.manages();
        row()
            .gap(px(4.))
            .children(disputed.then(|| {
                chip(
                    cx.text("chat.answer.disputed"),
                    paint.warning_container,
                    paint.on_warning_container,
                )
            }))
            .child(say("helpful", "chat.answer.helpful", cx))
            .child(say("wrong", "chat.answer.wrong", cx))
            .children(corrects.then(|| say("corrected", "chat.answer.corrected", cx)))
            .into_any_element()
    }

    fn reminder(
        &self,
        post: &Post,
        reminder: &chat::message_get::TodoReminder,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let done = reminder.state == "done";
        let owner = reminder.owner.name.clone().unwrap_or_default();
        let due = reminder.due.as_deref().and_then(|day| {
            let day = day.get(..10)?.parse().ok()?;
            Some(cx.clock().date_of(day))
        });
        let about: Vec<_> = [Some(owner), due]
            .into_iter()
            .flatten()
            .filter(|part| !part.is_empty())
            .collect();
        let complete = (reminder.can_complete && !done).then(|| {
            let (id, item) = (post.id.clone(), reminder.todo.clone());
            Button::new(SharedString::from(format!("complete {id}")))
                .small()
                .label(cx.text("chat.tasks.markDone"))
                .on_click(cx.listener(move |_, _, window, cx| {
                    let (id, item) = (id.clone(), item.clone());
                    let input = todos::ItemCompleteInput {
                        item,
                        ..Default::default()
                    };
                    cx.call_in::<todos::ItemComplete>(
                        window,
                        input,
                        move |this, answer, window, cx| {
                            this.acted(&id, answer.map(|_| ()), window, cx);
                        },
                    );
                }))
                .named("complete-reminder")
        });
        let state = done.then(|| cx.text("chat.task.completed"));
        card(
            "task_alt",
            &reminder.title,
            about.join(" \u{b7} "),
            state,
            cx,
        )
        .children(complete.map(|button| row().child(button)))
        .named(format!("reminder {}", reminder.title))
        .into_any_element()
    }

    /// A request that waits for a decision. Whoever may decide does it here.
    fn approval(&self, post: &Post, request: &Approval, cx: &mut Context<Self>) -> AnyElement {
        let waits = request.status == "pending" && request.can_decide;
        let busy = self.busy.contains(&post.id);
        let decide = |yes: bool, cx: &mut Context<Self>| {
            let id = post.id.clone();
            let (decision, label) = if yes {
                ("approved", "chat.approvalCard.approve")
            } else {
                ("declined", "chat.approvalCard.decline")
            };
            let button = Button::new(SharedString::from(format!("{decision} {id}")))
                .small()
                .label(cx.text(label));
            let button = if yes { button.primary() } else { button };
            button
                .disabled(busy)
                .on_click(cx.listener(move |this, _, window, cx| {
                    let input = chat::ApprovalCardDecideInput {
                        conversation: this.room.id.clone(),
                        message: id.clone(),
                        decision: decision.to_owned(),
                        comment: None,
                    };
                    let id = id.clone();
                    this.busy.insert(id.clone());
                    cx.call_in::<chat::ApprovalCardDecide>(
                        window,
                        input,
                        move |this, answer, window, cx| {
                            this.acted(&id, answer.map(|_| ()), window, cx);
                        },
                    );
                    cx.notify();
                }))
                .named(decision)
        };
        let link = request.link.clone();
        let there = Button::new(SharedString::from(format!("request {}", post.id)))
            .link()
            .small()
            .label(cx.text("chat.approvalCard.open"))
            .on_click(move |_, window, cx| open_link(&link, window, cx))
            .named("open-request");
        let state = cx.text(&format!("chat.approvalCard.status.{}", request.status));
        let decisions: Vec<_> = if waits {
            vec![decide(true, cx), decide(false, cx)]
        } else {
            vec![]
        };
        card(
            "approval",
            &request.title,
            request.requester_name.clone(),
            Some(state),
            cx,
        )
        .children((!request.summary.is_empty()).then(|| quiet(request.summary.clone(), cx)))
        .child(row().gap(px(6.)).children(decisions).child(there))
        .named(format!("approval {}", request.title))
        .into_any_element()
    }

    /// Whether a message will be gone soon, and when.
    pub fn fades(&self, post: &Post, cx: &App) -> Option<Div> {
        let ends = post
            .ephemeral
            .as_ref()
            .map(|state| state.expires_at)
            .or(post.expires_at)?;
        let left = ((ends - now(cx)) / 1000).max(0);
        let words = quiet(when::length(left), cx).text_size(px(11.));
        Some(
            row()
                .gap(px(2.))
                .child(symbol("timer").size(px(14.)))
                .child(words),
        )
    }
}
