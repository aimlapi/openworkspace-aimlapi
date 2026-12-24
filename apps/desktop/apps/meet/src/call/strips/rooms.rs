//! What the breakout rooms of a meeting say over the stage: the time that is left, what the host says to every room,
//! and who asks for help. From here one goes into a room, and from the room back to the meeting.

use super::super::{CallView, Room, look::dark, panels::Panel};
use gpui::{Context, Div, Styled, px};
use ows_ui::{Named, Words, parts::symbol};

impl CallView {
    pub(super) fn room_strips(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let room = self.room.read(cx);
        let rooms = &room.rooms;
        if !rooms.are_open() {
            return vec![];
        }
        let (hosts, apart) = (room.hosts(), room.is_apart());
        let now = rooms.now();
        let own = rooms.own().cloned();
        let said = now.broadcasts.last().map(|it| it.text.clone());
        let left = rooms.left();
        let text = match (left.filter(|_| rooms.end()), &own) {
            (Some(left), _) => cx.text_with(
                "meet.interaction.breakoutCountdown",
                &[("seconds", left.into())],
            ),
            (None, Some(own)) => {
                let name = own.name.as_str().into();
                cx.text_with("meet.interaction.breakoutInRoom", &[("name", name)])
            }
            (None, None) => {
                let count = now.rooms.len() as i64;
                cx.text_with(
                    "meet.interaction.breakoutOpenCount",
                    &[("count", count.into())],
                )
            }
        };
        let time = left.filter(|_| !rooms.end()).map(|left| {
            cx.text_with(
                "meet.interaction.breakoutRemaining",
                &[("seconds", left.into())],
            )
        });
        let text = match time {
            Some(time) => format!("{text} \u{b7} {time}").into(),
            None => text,
        };
        let help = now.rooms.iter().find_map(|part| {
            let help = part.help.as_ref()?;
            let given = [
                ("name", help.by.name.as_str().into()),
                ("room", part.name.as_str().into()),
            ];
            let text = cx.text_with("meet.interaction.breakoutHelpAlert", &given);
            Some((text, part.call_id.clone()))
        });
        // Only a host can go to somebody who asks, and whoever is there already need not be told.
        let help = help.filter(|(_, call)| hosts && call.as_deref() != room.id());

        let mut actions = vec![];
        let call = own.as_ref().and_then(|own| own.call_id.clone());
        if let Some(call) = call.filter(|_| !apart) {
            actions.push(
                self.action("go-into-room", "meet.home.join", cx, move |view, _, cx| {
                    view.room
                        .update(cx, |room, cx| room.go_into(call.clone(), cx));
                }),
            );
        }
        if let Some(own) = own.filter(|_| apart && !hosts) {
            let ask = "meet.interaction.breakoutAskHelp";
            actions.push(self.action("ask-for-help", ask, cx, move |view, _, cx| {
                view.room
                    .update(cx, |room, cx| room.ask_for_help(own.id.clone(), cx));
            }));
        }
        if apart {
            actions.push(
                self.action("back-to-meeting", "meet.strip.back", cx, |view, _, cx| {
                    view.room.update(cx, Room::go_back);
                }),
            );
        } else if self.opened() != Some(Panel::Activities) {
            let manage = "meet.interaction.breakoutManage";
            actions.push(self.action("see-rooms", manage, cx, |view, window, cx| {
                view.show(Panel::Activities, window, cx);
            }));
        }
        let mut strips = vec![self.strip("schedule", text, actions, cx).named("rooms")];
        if let Some(said) = said {
            let label = cx.text("meet.interaction.broadcastLabel");
            let text = format!("{label}: {said}").into();
            strips.push(
                self.strip("campaign", text, vec![], cx)
                    .named("said-to-rooms"),
            );
        }
        if let Some((text, call)) = help {
            let go = call.map(|call| {
                self.action("go-help", "meet.home.join", cx, move |view, _, cx| {
                    view.room
                        .update(cx, |room, cx| room.go_into(call.clone(), cx));
                })
            });
            let icon = symbol("notifications")
                .size(px(18.))
                .text_color(dark(cx).error);
            strips.push(
                self.strip_of(icon, text, go.into_iter().collect(), cx)
                    .named("help-wanted"),
            );
        }
        strips
    }
}
