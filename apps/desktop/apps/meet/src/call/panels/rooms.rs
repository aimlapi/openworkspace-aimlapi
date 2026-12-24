//! Breakout rooms, among the activities of a meeting: a host makes them, opens and closes them and speaks to all of
//! them, and everyone sees who is where and goes into theirs.

use super::{super::Room, Does, Doing, nothing};
use crate::page::parts::trouble;
use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, FontWeight, IntoElement, ParentElement,
    Render, SharedString, Styled, Subscription, Window, div, px,
};
use gpui_component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
};
use ows_api::meet::{
    BreakoutBroadcast, BreakoutBroadcastInput, BreakoutClose, BreakoutCloseInput, BreakoutCreate,
    BreakoutCreateInput, BreakoutHelp, BreakoutHelpInput, BreakoutOpen, BreakoutOpenInput,
    breakout_get::Room as Part,
};
use ows_ui::{
    Named, Paints, Words,
    parts::{card, chip, column, quiet, row, symbol},
};
use std::ops::RangeInclusive;

// `INTERACTION_LIMITS` of `platform/core/src/call-interaction.ts`, and what the page takes for the time.
const ROOMS: RangeInclusive<i64> = 1..=100;
const MINUTES: RangeInclusive<i64> = 1..=240;
const COUNTDOWN: i64 = 30;
const WORDS: usize = 1000;

pub struct Rooms {
    room: Entity<Room>,
    count: Entity<InputState>,
    minutes: Entity<InputState>,
    words: Entity<InputState>,
    doing: Doing,
    _subscriptions: Vec<Subscription>,
}

/// A number that was written, or the nearest one there can be.
fn number(field: &Entity<InputState>, range: RangeInclusive<i64>, cx: &App) -> i64 {
    let written = field
        .read(cx)
        .value()
        .trim()
        .parse()
        .unwrap_or(*range.start());
    written.clamp(*range.start(), *range.end())
}

impl Rooms {
    pub fn new(room: Entity<Room>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut subscriptions = vec![cx.observe(&room, |_, _, cx| cx.notify())];
        let mut line = |value: &str, hint: SharedString, range: Option<RangeInclusive<i64>>| {
            let value = value.to_owned();
            let field = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(hint)
                    .default_value(value)
            });
            subscriptions.push(cx.subscribe_in(
                &field,
                window,
                move |this: &mut Self, field, event, window, cx| match (event, &range) {
                    (InputEvent::Blur, Some(range)) => {
                        let number = number(field, range.clone(), cx).to_string();
                        field.update(cx, |field, cx| field.set_value(number, window, cx));
                    }
                    (InputEvent::PressEnter { .. }, None) => this.tell(window, cx),
                    (InputEvent::Change, _) => cx.notify(),
                    _ => {}
                },
            ));
            field
        };
        let count = line("2", "".into(), Some(ROOMS));
        let minutes = line("5", "".into(), Some(MINUTES));
        let words = line("", "".into(), None);
        let hint = cx.text("meet.interaction.broadcastPlaceholder");
        words.update(cx, |field, cx| field.set_placeholder(hint, window, cx));
        room.update(cx, Room::read_rooms);
        Self {
            room,
            count,
            minutes,
            words,
            doing: Doing::default(),
            _subscriptions: subscriptions,
        }
    }

    fn call(&self, cx: &App) -> String {
        self.room.read(cx).whole().unwrap_or_default()
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = BreakoutCreateInput {
            call: self.call(cx),
            count: Some(number(&self.count, ROOMS, cx)),
            shuffle: Some(true),
            ..Default::default()
        };
        self.act::<BreakoutCreate>(input, window, cx, |_, _, _| {});
    }
    fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = BreakoutOpenInput {
            call: self.call(cx),
            duration_seconds: Some(number(&self.minutes, MINUTES, cx) * 60),
            countdown_seconds: Some(COUNTDOWN),
        };
        self.act::<BreakoutOpen>(input, window, cx, |_, _, _| {});
    }
    /// Closes them now, or once the people in them had some time to come to an end.
    fn close(&mut self, after: Option<i64>, window: &mut Window, cx: &mut Context<Self>) {
        let input = BreakoutCloseInput {
            call: self.call(cx),
            countdown_seconds: after,
        };
        self.act::<BreakoutClose>(input, window, cx, |_, _, _| {});
    }
    fn written(&self, cx: &App) -> String {
        let text = self.words.read(cx).value();
        text.trim().chars().take(WORDS).collect()
    }
    /// Says something to everyone in every room.
    fn tell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.written(cx);
        if text.is_empty() || self.doing.busy {
            return;
        }
        let call = self.call(cx);
        self.act::<BreakoutBroadcast>(
            BreakoutBroadcastInput { call, text },
            window,
            cx,
            |this, window, cx| {
                this.words
                    .update(cx, |field, cx| field.set_value("", window, cx));
            },
        );
    }
    fn ask(&mut self, room: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = BreakoutHelpInput {
            call: self.call(cx),
            room,
            message: None,
        };
        self.act::<BreakoutHelp>(input, window, cx, |_, _, _| {});
    }

    fn button(
        &self,
        name: &'static str,
        text: &str,
        cx: &mut Context<Self>,
        then: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Button {
        Button::new(name)
            .label(cx.text(text))
            .disabled(self.doing.busy)
            .on_click(cx.listener(move |this, _, window, cx| then(this, window, cx)))
    }

    /// How many rooms and for how long, before they are open.
    fn plan(&self, cx: &mut Context<Self>) -> Div {
        let room = self.room.read(cx);
        let ready = room.rooms.are_ready();
        let people = room
            .people()
            .filter(|it| it.kind.as_deref() != Some("agent"))
            .count();
        let field = |name: &'static str, text: &str, field: &Entity<InputState>, cx: &App| {
            column()
                .flex_1()
                .min_w_0()
                .gap(px(4.))
                .child(quiet(cx.text(text), cx))
                .child(div().relative().child(Input::new(field)).named(name))
        };
        let (count, minutes) = (
            "meet.interaction.breakoutRoomCount",
            "meet.interaction.breakoutTimerMinutes",
        );
        let people = [("count", (people as i64).into())];
        let create = self
            .button(
                "make-rooms",
                "meet.interaction.breakoutCreateShuffle",
                cx,
                Self::create,
            )
            .named("make-rooms");
        let open = ready.then(|| {
            self.button(
                "open-rooms",
                "meet.interaction.breakoutOpen",
                cx,
                Self::open,
            )
            .primary()
            .named("open-rooms")
        });
        column()
            .gap(px(10.))
            .child(
                row()
                    .items_end()
                    .gap(px(10.))
                    .child(field("room-count", count, &self.count, cx))
                    .child(field("room-minutes", minutes, &self.minutes, cx)),
            )
            .child(quiet(
                cx.text_with("meet.interaction.breakoutPeopleHint", &people),
                cx,
            ))
            .child(
                row()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(div().relative().child(create))
                    .children(open.map(|open| div().relative().child(open))),
            )
    }

    /// What a host does while they are open.
    fn lead(&self, cx: &mut Context<Self>) -> Div {
        let empty = self.written(cx).is_empty();
        let send = self
            .button(
                "tell-rooms",
                "meet.interaction.broadcastSend",
                cx,
                Self::tell,
            )
            .primary()
            .disabled(empty || self.doing.busy)
            .named("tell-rooms");
        let soon = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.close(Some(COUNTDOWN), window, cx);
        };
        let soon = self
            .button(
                "close-soon",
                "meet.interaction.breakoutCountdown30",
                cx,
                soon,
            )
            .named("close-soon");
        let now = self
            .button(
                "close-rooms",
                "meet.interaction.breakoutCloseNow",
                cx,
                |this, window, cx| this.close(None, window, cx),
            )
            .danger()
            .named("close-rooms");
        column()
            .gap(px(10.))
            .child(
                row()
                    .gap(px(8.))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .child(Input::new(&self.words))
                            .named("to-every-room"),
                    )
                    .child(div().relative().flex_none().child(send)),
            )
            .child(
                row()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(div().relative().child(soon))
                    .child(div().relative().child(now)),
            )
    }

    fn draw(&self, part: &Part, cx: &mut Context<Self>) -> AnyElement {
        let paint = cx.paint();
        let room = self.room.read(cx);
        let own = room.rooms.now().my_room.as_ref() == Some(&part.id);
        let hosts = room.hosts();
        let (id, name) = (part.id.clone(), SharedString::from(part.name.clone()));
        let names: Vec<_> = part.participants.iter().map(|it| it.name.clone()).collect();
        let people = if names.is_empty() {
            cx.text("meet.interaction.breakoutNoMembers")
        } else {
            names.join(", ").into()
        };
        let help = part.help.as_ref().map(|help| {
            let given = [
                ("name", help.by.name.as_str().into()),
                ("room", part.name.as_str().into()),
            ];
            let said = cx.text_with("meet.interaction.breakoutHelpAlert", &given);
            let text = match &help.message {
                Some(message) if !message.is_empty() => format!("{said} \u{2014} {message}").into(),
                _ => said,
            };
            row()
                .gap(px(6.))
                .text_color(paint.error)
                .child(symbol("notifications").size(px(16.)))
                .child(div().min_w_0().child(text))
                .named(format!("help {name}"))
        });
        let open = part.call_id.clone().filter(|_| own || hosts);
        let join = open.map(|call| {
            Button::new(SharedString::from(format!("join {id}")))
                .small()
                .primary()
                .label(cx.text("meet.home.join"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.room
                        .update(cx, |room, cx| room.go_into(call.clone(), cx));
                }))
                .named(format!("join {name}"))
        });
        let ask = (own && !hosts && room.rooms.are_open()).then(|| {
            Button::new(SharedString::from(format!("ask {id}")))
                .small()
                .icon(symbol("notifications").size(px(16.)))
                .label(cx.text("meet.interaction.breakoutAskHelp"))
                .disabled(self.doing.busy)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.ask(id.clone(), window, cx);
                }))
                .named(format!("ask {name}"))
        });
        let actions: Vec<_> = [join, ask]
            .into_iter()
            .flatten()
            .map(|button| div().relative().child(button))
            .collect();
        let count = chip(
            part.participants.len().to_string(),
            paint.surface_container_high,
            paint.on_surface,
        );
        card(cx)
            .relative()
            .p(px(12.))
            .gap(px(8.))
            .child(
                row()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(name.clone()),
                    )
                    .child(count),
            )
            .children(help)
            .child(quiet(people, cx))
            .children((!actions.is_empty()).then(|| row().gap(px(8.)).children(actions)))
            .named(format!("room {name}"))
            .into_any_element()
    }
}

impl Does for Rooms {
    fn doing(&mut self) -> &mut Doing {
        &mut self.doing
    }
    fn read(&mut self, cx: &mut Context<Self>) {
        self.room.update(cx, Room::read_rooms);
    }
}

impl Render for Rooms {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let room = self.room.read(cx);
        let (hosts, open) = (room.hosts(), room.rooms.are_open());
        let parts = room.rooms.now().rooms.clone();
        let form = hosts.then(|| if open { self.lead(cx) } else { self.plan(cx) });
        let list = if parts.is_empty() {
            nothing(cx.text("meet.interaction.breakoutEmpty"), cx).into_any_element()
        } else {
            let parts: Vec<_> = parts.iter().map(|part| self.draw(part, cx)).collect();
            column().gap(px(10.)).children(parts).into_any_element()
        };
        let problem = self.doing.problem.clone();
        column()
            .gap(px(14.))
            .children(problem.map(|problem| trouble(problem, cx)))
            .children(form)
            .child(list)
    }
}
