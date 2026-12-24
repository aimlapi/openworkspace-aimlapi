//! The agenda while the meeting runs: who asks to speak, the items and their time, and what the agent that hosts is told.
//! It is kept as long as the call, since the current item stands over the stage for everyone.

use super::{super::Room, Does, Doing, hosting::Hosting};
use crate::{
    meeting::AgendaPane,
    page::{
        names::{Names, said},
        parts::{section, trouble},
    },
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
use ows_api::{
    meet::{AgendaGetInput, AgentInstruct, AgentInstructInput, HandNext, HandNextInput},
    rtc::call_get::Participant,
};
use ows_ui::{
    Named, Words,
    parts::{button, column, input, quiet, row, small_button},
    people,
};

pub struct Agenda {
    room: Entity<Room>,
    hosting: Entity<Hosting>,
    /// There is none before the call is known.
    pane: Option<Entity<AgendaPane>>,
    instruction: Entity<InputState>,
    doing: Doing,
    _subscriptions: Vec<Subscription>,
}

impl Agenda {
    pub fn new(
        room: Entity<Room>,
        hosting: Entity<Hosting>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let hint = cx.text("meet.agenda.instructPlaceholder");
        let instruction = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let subscriptions = vec![
            cx.observe_in(&room, window, |this, _, window, cx| this.follow(window, cx)),
            cx.observe(&hosting, |_, _, cx| cx.notify()),
            cx.subscribe_in(&instruction, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.instruct(window, cx);
                }
                cx.notify();
            }),
        ];
        let mut this = Self {
            room,
            hosting,
            pane: None,
            instruction,
            doing: Doing::default(),
            _subscriptions: subscriptions,
        };
        this.follow(window, cx);
        this
    }

    pub fn pane(&self) -> Option<&Entity<AgendaPane>> {
        self.pane.as_ref()
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let room = self.room.read(cx);
        let hosts = room.hosts();
        match &self.pane {
            Some(pane) if pane.read(cx).is_led() != hosts => {
                pane.update(cx, |pane, cx| pane.runs(true, hosts, cx));
            }
            Some(_) => {}
            None => {
                // Whoever came by the link is in the call, and the meeting itself may be unknown to them.
                let Some(call) = room.id().filter(|_| room.is_meeting()) else {
                    return;
                };
                let of = AgendaGetInput {
                    call: Some(call.to_owned()),
                    meeting: None,
                };
                let names = cx.new(|_| Names::default());
                let pane = cx.new(|cx| AgendaPane::new(of, hosts, true, names, window, cx));
                // The time over the stage moves with it.
                cx.observe(&pane, |_, _, cx| cx.notify()).detach();
                self.pane = Some(pane);
            }
        }
        cx.notify();
    }

    fn call_next(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(call) = self.room.read(cx).id().map(str::to_owned) else {
            return;
        };
        self.act::<HandNext>(HandNextInput { call }, window, cx, |_, _, _| {});
    }

    fn instruct(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let instruction = self.instruction.read(cx).value().trim().to_owned();
        let call = self.room.read(cx).id().map(str::to_owned);
        let Some(call) = call.filter(|_| !instruction.is_empty() && !self.doing.busy) else {
            return;
        };
        let input = AgentInstructInput { call, instruction };
        self.act::<AgentInstruct>(input, window, cx, |this, window, cx| {
            this.instruction
                .update(cx, |field, cx| field.set_value("", window, cx));
        });
    }

    fn hands(&self, cx: &mut Context<Self>) -> Div {
        let room = self.room.read(cx);
        let mut raised: Vec<Participant> = room
            .people()
            .filter(|person| person.hand.is_some())
            .cloned()
            .collect();
        raised.sort_by_key(|person| person.hand);
        let count = [("count", raised.len().into())];
        let next = (room.hosts() && !raised.is_empty()).then(|| {
            div().relative().flex_none().child(
                small_button("call-next")
                    .label(cx.text("meet.agenda.callNext"))
                    .disabled(self.doing.busy)
                    .on_click(cx.listener(|this, _, window, cx| this.call_next(window, cx)))
                    .named("call-next"),
            )
        });
        let none = raised
            .is_empty()
            .then(|| quiet(cx.text("meet.agenda.noHands"), cx));
        let lines = raised.iter().enumerate().map(|(at, person)| {
            let user = &person.user;
            row()
                .relative()
                .gap(px(8.))
                .child(quiet((at + 1).to_string(), cx).w(px(16.)).flex_none())
                .child(people::person(
                    &user.id,
                    user.name.clone(),
                    user.picture.clone(),
                    24.,
                    cx,
                ))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(ows_ui::cut::cut(said(&user.name, cx))),
                )
                .named(format!("hand {}", user.name))
        });
        let lines: Vec<_> = lines.collect();
        column()
            .gap(px(8.))
            .child(
                row()
                    .min_h(px(28.))
                    .justify_between()
                    .child(section(cx.text_with("meet.agenda.handsHeading", &count)))
                    .children(next),
            )
            .children(none)
            .children(lines)
    }

    /// What its person tells the agent that hosts.
    fn instructs(&self, cx: &mut Context<Self>) -> Option<Div> {
        let hosting = self.hosting.read(cx);
        if !hosting.is_there() || hosting.is_held() || !hosting.is_mine(cx) {
            return None;
        }
        let empty = self.instruction.read(cx).value().trim().is_empty();
        let sends = button("instruct")
            .primary()
            .label(cx.text("meet.agenda.send"))
            .disabled(empty || self.doing.busy)
            .on_click(cx.listener(|this, _, window, cx| this.instruct(window, cx)))
            .named("instruct");
        Some(
            column()
                .gap(px(8.))
                .child(section(cx.text("meet.agenda.instructHeading")))
                .child(
                    row()
                        .gap(px(8.))
                        .child(
                            div()
                                .relative()
                                .flex_1()
                                .min_w_0()
                                .child(input(&self.instruction, cx))
                                .named("instruction"),
                        )
                        .child(div().relative().flex_none().child(sends)),
                ),
        )
    }
}

impl Does for Agenda {
    fn doing(&mut self) -> &mut Doing {
        &mut self.doing
    }
    fn read(&mut self, cx: &mut Context<Self>) {
        self.room.update(cx, Room::read);
    }
}

impl Render for Agenda {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let problem = self.doing.problem.clone();
        column()
            .gap(px(20.))
            .child(self.hands(cx))
            .children(problem.map(|problem| trouble(problem, cx)))
            .children(self.instructs(cx))
            .children(self.pane.clone())
    }
}
