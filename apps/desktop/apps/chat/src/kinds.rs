//! What a message carries besides its words and files: calls and meetings, a recording, a reminder, a decision that is
//! waited for, and what is thought of an agent's answer.

use crate::{
    actions::now,
    card::is_sound,
    frame::{self, inline_action},
    marks,
    place::RoomPlace,
    timeline::Timeline,
    wire::{Approval, Notice, Post},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use gpui::{
    AnyElement, App, AppContext, Context, Div, FontWeight, IntoElement, ParentElement,
    SharedString, Styled, Window, div, prelude::*, px,
};
use gpui_component::{Disableable, Selectable, button::ButtonVariants, tooltip::Tooltip};
use ows_api::{chat, todos};
use ows_client::{Api, transfer};
use ows_ui::{
    Calls, Named, Paints, When, Words, Workspace, enter, open, open_link,
    parts::{Parts, column, quiet, row, small_button, symbol, tiny_button},
    people,
    pieces::{app_color, ink_of, soft_tile, wash},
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
fn within(link: String) -> String {
    match link.split_once("#/") {
        Some((_, route)) => format!("#/{route}"),
        None => link,
    }
}
/// The button that leads there.
pub fn join(id: String, link: String, cx: &App) -> AnyElement {
    let link = within(link);
    join_by(id, move |window, cx| open_link(&link, window, cx), cx)
}

/// The button of all of them.
fn join_by(id: String, go: impl Fn(&mut Window, &mut App) + 'static, cx: &App) -> AnyElement {
    let meets = Workspace::of(cx).has("meet");
    small_button(SharedString::from(id))
        .outline()
        .text_color(cx.paint().primary)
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
        .gap(px(12.))
        .px(px(16.))
        .py(px(10.))
        .min_h(px(48.))
        .border_2()
        .border_color(paint.primary_container)
        .rounded(px(20.))
        .bg(paint.surface)
        .child(
            symbol(if huddle { "headphones" } else { "videocam" })
                .size(px(20.))
                .text_color(if missed {
                    paint.error
                } else {
                    paint.on_surface_variant
                }),
        )
        .child(div().font_weight(FontWeight::MEDIUM).child(words))
        .children(lasted.map(|lasted| quiet(lasted, cx)))
        .children(link);
    let head = row()
        .gap(px(8.))
        .child(quiet(post.sender.name.clone(), cx))
        .child(quiet(cx.clock().time(post.sent_at), cx));
    // It stands where the messages stand, though nobody wrote it.
    column()
        .w_full()
        .items_start()
        .gap(px(4.))
        .pl(px(66.))
        .pr(px(20.))
        .py(px(8.))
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
        inline_action(
            format!("original {}", post.id),
            cx.text("chat.forward.original"),
            cx,
        )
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

/// Whose something is, and a word about it.
fn said_of(id: &str, name: &str, words: String, cx: &App) -> Div {
    let face = (!name.is_empty()).then(|| people::person(id, name.to_owned(), None, 20., cx));
    let parts = [name.to_owned(), words].into_iter();
    let words: Vec<_> = parts.filter(|part| !part.is_empty()).collect();
    let words = quiet(words.join(" \u{b7} "), cx);
    row()
        .items_start()
        .gap(px(6.))
        .children(face)
        .child(words.min_w_0().line_clamp(2).text_ellipsis())
}

/// A meeting: when it is and what it is about, or, where only its address was sent, an invitation to it.
fn meeting_card(id: &str, meeting: &chat::message_get::Meeting, cx: &App) -> AnyElement {
    let paint = cx.paint();
    let time = from_to(meeting.start.as_deref(), meeting.end.as_deref(), cx);
    let link = meeting.link.clone();
    if let Some(link) = link
        .clone()
        .filter(|_| time.is_none() && meeting.agenda.is_none())
    {
        return invitation(id, link, cx);
    }
    let title = meeting.title.clone();
    let title = title.unwrap_or_else(|| cx.text("chat.meeting").to_string());
    // The code is for whoever has no link to press.
    let code = meeting.code.clone().filter(|_| link.is_none());
    let link = link.map(|link| join(format!("join {id}"), link, cx));
    let agenda = meeting.agenda.clone();
    column()
        .relative()
        .w(px(400.))
        .max_w_full()
        .mt(px(4.))
        .p(px(12.))
        .gap(px(8.))
        .rounded(px(12.))
        .border_1()
        .border_color(paint.outline_variant)
        .bg(paint.surface)
        .child(
            row()
                .gap(px(12.))
                .child(
                    symbol("videocam")
                        .size(px(20.))
                        .flex_none()
                        .text_color(paint.on_surface_variant),
                )
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::MEDIUM).child(title))
                        .children(time.map(|time| quiet(time, cx)))
                        .children(code.map(|code| quiet(code, cx))),
                )
                .children(link),
        )
        .children(agenda.map(|agenda| quiet(agenda, cx)))
        .named("meeting-card")
        .into_any_element()
}
/// The address of a meeting at Google that someone wrote in a message.
pub fn pasted(text: &str) -> Option<String> {
    const AT: &str = "https://meet.google.com/";
    let link = &text[text.find(AT)?..];
    let end = link.find(|letter: char| letter.is_whitespace() || "()<>\"'".contains(letter));
    let link = &link[..end.unwrap_or(link.len())];
    let code = link[AT.len()..].split(['/', '?', '#']).next()?;
    let parts: Vec<_> = code.split('-').map(str::len).collect();
    let plain = code
        .chars()
        .all(|letter| letter == '-' || letter.is_ascii_lowercase());
    (plain && parts == [3, 4, 3]).then(|| link.to_owned())
}
/// The address of a meeting: a picture of one, and the way in.
pub fn invitation(id: &str, link: String, cx: &App) -> AnyElement {
    let paint = cx.paint();
    let color = app_color("meet");
    let label = cx.text("chat.meeting.joinVideo");
    let link = within(link);
    let meets = Workspace::of(cx).has("meet") || !link.starts_with("#/");
    column()
        .id(SharedString::from(format!("invitation {id}")))
        .role(gpui::Role::Button)
        .aria_label(label.clone())
        .relative()
        .w(px(320.))
        .max_w_full()
        .mt(px(4.))
        .overflow_hidden()
        .rounded(px(20.))
        .border_2()
        .border_color(paint.outline_variant)
        .bg(paint.surface)
        .map(|card| match meets {
            true => card
                .tab_index(0)
                .cursor_pointer()
                .hover(|card| card.bg(paint.surface_hover))
                .on_click(move |_, window, cx| open_link(&link, window, cx)),
            false => {
                let waits = cx.text("chat.meetingWaits");
                card.tooltip(move |window, cx| Tooltip::new(waits.clone()).build(window, cx))
            }
        })
        .child(
            row()
                .h(px(120.))
                .justify_center()
                .bg(wash(color, paint.surface))
                .child(soft_tile("videocam-fill", color, 56., cx)),
        )
        .child(
            row()
                .min_h(px(44.))
                .px(px(12.))
                .gap(px(8.))
                .font_weight(FontWeight::MEDIUM)
                .child(
                    symbol("videocam-fill")
                        .size(px(20.))
                        .text_color(ink_of(color, cx)),
                )
                .child(label),
        )
        .named("join-meeting")
        .into_any_element()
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
        let meeting = post.meeting.as_ref();
        cards.extend(meeting.map(|meeting| meeting_card(&post.id, meeting, cx)));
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
                let button = tiny_button(SharedString::from(format!("transcript {id}")))
                    .ghost()
                    .text_color(paint.primary)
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
            .min_h(px(44.))
            .pl(px(4.))
            .pr(px(14.))
            .py(px(4.))
            .rounded_full()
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
        let disputed = answer.disputed == Some(true);
        let mine = answer.mine.as_deref();
        let busy = self.busy.contains(&post.id);
        let say = |verdict: &'static str, label: &str, cx: &mut Context<Self>| {
            let id = post.id.clone();
            small_button(SharedString::from(format!("{verdict} {id}")))
                .ghost()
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
            .children(disputed.then(|| marks::outside(cx.text("chat.answer.disputed"), cx)))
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
        let due = reminder.due.as_deref().and_then(|day| {
            let day = day.get(..10)?.parse().ok()?;
            Some(cx.clock().date_of(day))
        });
        let complete = (reminder.can_complete && !done).then(|| {
            let (id, item) = (post.id.clone(), reminder.todo.clone());
            frame::quiet_action(format!("complete {id}"), cx.text("chat.tasks.markDone"), cx)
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
        let state =
            done.then(|| marks::state(cx.text("chat.task.completed"), cx).bg(cx.paint().surface));
        let end = state.map(IntoElement::into_any_element);
        let end = end.into_iter();
        let end = end.chain(complete.map(IntoElement::into_any_element));
        let owner = reminder.owner.name.clone().unwrap_or_default();
        let about = said_of(&reminder.owner.id, &owner, due.unwrap_or_default(), cx);
        frame::line(&reminder.title, about, end.collect(), cx)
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
            frame::quiet_action(format!("{decision} {id}"), cx.text(label), cx)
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
        let there = frame::quiet_action(
            format!("request {}", post.id),
            cx.text("chat.approvalCard.open"),
            cx,
        );
        let there = there
            .on_click(move |_, window, cx| open_link(&link, window, cx))
            .named("open-request");
        let mut end: Parts = if waits {
            vec![
                decide(true, cx).into_any_element(),
                decide(false, cx).into_any_element(),
            ]
        } else {
            let state = cx.text(&format!("chat.approvalCard.status.{}", request.status));
            vec![
                marks::state(state, cx)
                    .bg(cx.paint().surface)
                    .into_any_element(),
            ]
        };
        end.push(there.into_any_element());
        let about = said_of("", &request.requester_name, request.summary.clone(), cx);
        frame::line(&request.title, about, end, cx)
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

#[cfg(test)]
mod tests {
    use super::pasted;

    #[test]
    fn a_meeting_that_was_pasted() {
        let link = "https://meet.google.com/abc-defg-hij";
        for text in [
            link.to_owned(),
            format!("Join at 10: {link}"),
            format!("({link})"),
        ] {
            assert_eq!(pasted(&text).as_deref(), Some(link), "{text}");
        }
        assert_eq!(pasted("https://meet.google.com/landing"), None);
        assert_eq!(pasted("see you at 10"), None);
    }
}
