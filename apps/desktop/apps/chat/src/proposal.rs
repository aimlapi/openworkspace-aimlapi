//! Times an agent found for a meeting, as a card in the conversation.

use crate::{
    frame::card,
    kinds::{from_to, join},
    timeline::Timeline,
    wire::Post,
};
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div,
    prelude::*, px,
};
use gpui_component::{Disableable, Selectable, button::ButtonVariants, checkbox::Checkbox};
use ows_api::chat;
use ows_ui::{
    Calls, Named, Paints, Words, Workspace,
    parts::{chip, column, quiet, row, small_button},
    pick::choice_button,
};

const ROLES: [&str; 2] = ["viewer", "editor"];

/// What becomes of the minutes of a meeting that is confirmed.
#[derive(Clone)]
pub struct Minutes {
    /// Someone looks at them before the space gets them.
    reviewed: bool,
    /// What the space may do with them.
    role: String,
}

impl Timeline {
    fn minutes_of(&self, meeting: &chat::message_get::MeetingProposal) -> Minutes {
        let chosen = self.minutes.get(&meeting.id).cloned();
        chosen.unwrap_or_else(|| Minutes {
            reviewed: meeting.review_minutes_first != Some(false),
            role: meeting.minutes_share.clone().unwrap_or(ROLES[0].into()),
        })
    }

    /// What the one who asked says of the minutes before a time is confirmed.
    fn choose_minutes(
        &self,
        meeting: &chat::message_get::MeetingProposal,
        busy: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = self.minutes_of(meeting);
        let (id, before) = (meeting.id.clone(), now.clone());
        let review = Checkbox::new(SharedString::from(format!("review {id}")))
            .checked(now.reviewed)
            .disabled(busy)
            .label(cx.text("chat.meeting.reviewMinutes"))
            .on_click(cx.listener(move |this, on: &bool, _, cx| {
                let reviewed = *on;
                let role = before.role.clone();
                this.minutes.insert(id.clone(), Minutes { reviewed, role });
                cx.notify();
            }));
        let roles = ROLES.map(|role| (role.to_owned(), cx.text(&format!("chat.shared.{role}"))));
        let (view, id, reviewed) = (cx.entity(), meeting.id.clone(), now.reviewed);
        let share = choice_button(
            format!("minutes-access {id}"),
            &now.role,
            roles.into(),
            move |role, _, cx| {
                view.update(cx, |this, cx| {
                    this.minutes.insert(id.clone(), Minutes { reviewed, role });
                    cx.notify();
                });
            },
        );
        column()
            .gap(px(6.))
            .child(div().relative().child(review).named("review-minutes"))
            .child(
                row()
                    .relative()
                    .gap(px(8.))
                    .child(quiet(cx.text("chat.meeting.minutesAccess"), cx))
                    .child(share)
                    .named("minutes-access"),
            )
            .into_any_element()
    }

    /// Times an agent found for a meeting: everybody says which suit, and the one who asked takes one.
    pub fn proposal(
        &self,
        post: &Post,
        meeting: &chat::message_get::MeetingProposal,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let paint = cx.paint();
        let me = &Workspace::of(cx).me.user.id;
        let runs = meeting.state == "proposed";
        let asker = meeting.asked_by == *me;
        let busy = self.busy.contains(&post.id);
        let minutes = self.minutes_of(meeting);
        let slots = meeting.slots.iter().map(|slot| {
            let voted = slot.votes.contains(me);
            let chosen = meeting.chosen_slot == Some(slot.index);
            let names: Vec<_> = slot
                .votes
                .iter()
                .map(|id| self.room.name_of(id, cx))
                .collect();
            let count = i64::try_from(names.len()).unwrap_or(0);
            let mut votes = cx
                .text_with("chat.meeting.votes", &[("count", count.into())])
                .to_string();
            if !names.is_empty() {
                votes = format!("{votes} \u{b7} {}", names.join(", "));
            }
            let time = from_to(Some(&slot.start), Some(&slot.end), cx).unwrap_or_default();
            let (id, slot_now, meeting_now) = (post.id.clone(), slot.index, meeting.id.clone());
            let minutes = minutes.clone();
            let vote = runs.then(|| {
                let label = if voted {
                    "chat.meeting.voted"
                } else {
                    "chat.meeting.vote"
                };
                let (id, meeting) = (id.clone(), meeting_now.clone());
                small_button(SharedString::from(format!("vote {id} {slot_now}")))
                    .ghost()
                    .label(cx.text(label))
                    .selected(voted)
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let input = chat::MeetingVoteInput {
                            conversation: this.room.id.clone(),
                            meeting: meeting.clone(),
                            slot: slot_now,
                            vote: Some(!voted),
                        };
                        let id = id.clone();
                        cx.call_in::<chat::MeetingVote>(
                            window,
                            input,
                            move |this, answer, window, cx| {
                                this.acted(&id, answer.map(|_| ()), window, cx);
                            },
                        );
                    }))
                    .named(format!("vote-slot {slot_now}"))
            });
            let confirm = (runs && asker).then(|| {
                small_button(SharedString::from(format!("confirm {id} {slot_now}")))
                    .primary()
                    .label(cx.text("chat.meeting.confirm"))
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let input = chat::MeetingConfirmInput {
                            conversation: this.room.id.clone(),
                            meeting: meeting_now.clone(),
                            slot: slot_now,
                            minutes_share: Some(minutes.role.clone()),
                            review_minutes_first: Some(minutes.reviewed),
                            ..Default::default()
                        };
                        let id = id.clone();
                        cx.call_in::<chat::MeetingConfirm>(
                            window,
                            input,
                            move |this, answer, window, cx| {
                                this.acted(&id, answer.map(|_| ()), window, cx);
                            },
                        );
                    }))
                    .named(format!("confirm-slot {slot_now}"))
            });
            let taken = chosen.then(|| {
                chip(
                    cx.text("chat.meeting.chosen"),
                    paint.primary_container,
                    paint.on_primary_container,
                )
            });
            row()
                .flex_wrap()
                .gap(px(8.))
                .px(px(10.))
                .py(px(8.))
                .rounded(px(8.))
                .border_1()
                .map(|slot| match chosen {
                    true => slot.border_color(paint.primary).bg(paint.primary_container),
                    false => slot
                        .border_color(paint.outline_variant)
                        .bg(paint.surface_container),
                })
                .child(
                    column()
                        .flex_1()
                        .min_w(px(160.))
                        .gap(px(2.))
                        .child(
                            div()
                                .text_size(px(13.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(time),
                        )
                        .child(quiet(votes, cx)),
                )
                .children(vote)
                .children(confirm)
                .children(taken)
        });
        let slots: Vec<_> = slots.collect();
        let choice = (runs && asker).then(|| self.choose_minutes(meeting, busy, cx));
        let about = cx.text_with(
            "chat.meeting.durationOption",
            &[("minutes", meeting.duration_minutes.into())],
        );
        let state = cx.text(&format!("chat.meeting.state.{}", meeting.state));
        let link = meeting.meet_link.clone().filter(|_| !runs);
        let link = link.map(|link| row().child(join(format!("join {}", post.id), link, cx)));
        card("event", &meeting.title, about.to_string(), Some(state), cx)
            .children((!meeting.agenda.is_empty()).then(|| quiet(meeting.agenda.clone(), cx)))
            .child(column().gap(px(6.)).children(slots))
            .children(choice)
            .children(link)
            .named(format!("proposal {}", meeting.title))
            .into_any_element()
    }
}
