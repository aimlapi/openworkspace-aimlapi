//! Calls and huddles of a conversation: the buttons in its head, and the way into one. Meet holds the call.

use crate::{
    Chat,
    menus::{Item, item},
    wire::Room,
};
use gpui::{AnyElement, ClickEvent, Context, IntoElement, ParentElement, Styled, Window, px};
use gpui_component::{Disableable, Sizable};
use ows_api::chat;
use ows_ui::{
    Calls, Named, Route, Words, Workspace, open,
    parts::{icon_button, row, toast_problem},
};

/// Where a call is held.
pub fn call_route(call: &str) -> Route {
    Route::of(["meet", "call", call])
}

/// Where a meeting for the people of a conversation is planned. One other person is invited at once. Of a larger
/// circle everybody is chosen by hand.
fn planning(room: &Room, me: &str) -> Option<Route> {
    let calendar = Route::of(["calendar"]);
    if room.is_group() {
        return Some(calendar.with("create", "meeting"));
    }
    let other = room.other(me).filter(|_| room.kind() == "direct")?;
    let there = room.peer_departed != Some(true) && other.external != Some(true);
    there.then(|| calendar.with("invite", other.id.clone()))
}

impl Chat {
    /// What begins a call or leads into the one that runs, and the menu with the other ways to meet.
    pub fn call_buttons(&self, room: &Room, cx: &mut Context<Self>) -> Option<AnyElement> {
        let refused = room.may("call", cx).err();
        // Where nobody can be called, there is no button. Where calls are turned off, it says so.
        let off = room.why_not("call") == Some("callsOff");
        if self.apart
            || matches!(room.kind(), "self" | "ephemeral")
            || !Workspace::of(cx).has("meet")
            || (refused.is_some() && !off)
        {
            return None;
        }
        let (id, huddle) = (room.id.clone(), room.huddle.clone());
        let label = cx.text(if huddle.is_some() {
            "chat.huddle.join"
        } else {
            "chat.call.start"
        });
        let label = match &refused {
            Some(why) => format!("{label} \u{b7} {why}").into(),
            None => label,
        };
        let icon = if huddle.is_some() {
            "headphones"
        } else {
            "call"
        };
        let call = icon_button("call", icon, label)
            .disabled(refused.is_some() || self.calling)
            .on_click(cx.listener(move |this, _, window, cx| match &huddle {
                Some(call) => open(call_route(call), window, cx),
                None => this.call(&id, false, window, cx),
            }))
            .named("call");
        let shown = room.clone();
        let more = icon_button(
            "call-options",
            "keyboard_arrow_down",
            cx.text("chat.call.options"),
        )
        .xsmall()
        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
            let ways = this.ways_to_meet(&shown, cx);
            this.pop(event.position(), vec![ways], window, cx);
        }))
        .named("call-options");
        Some(row().gap(px(0.)).child(call).child(more).into_any_element())
    }

    fn ways_to_meet(&self, room: &Room, cx: &mut Context<Self>) -> Vec<Item> {
        let (mut ways, id) = (vec![], room.id.clone());
        let calls = room.allows("call");
        if calls && room.huddle.is_none() {
            let label = if room.kind() == "direct" {
                let name = room.name(cx).to_string();
                cx.text_with("chat.call.person", &[("name", (&name).into())])
            } else {
                cx.text("chat.call.start")
            };
            let id = id.clone();
            let call = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                this.call(&id, false, window, cx);
            };
            ways.push(item("start-call", "call", label, call));
        }
        let workspace = Workspace::of(cx);
        let plan = planning(room, &workspace.me.user.id);
        let plan = plan.filter(|_| workspace.has("calendar") && room.encrypted != Some(true));
        if room.allows("post") {
            ways.extend(plan.map(|route| {
                let label = cx.text("chat.call.schedule");
                item("plan-meeting", "event", label, move |_, window, cx| {
                    open(route.clone(), window, cx);
                })
            }));
            let label = cx.text("chat.call.sendLink");
            ways.push(item("send-link", "videocam", label, |this, window, cx| {
                if let Some(timeline) = this.room.ready() {
                    let composer = timeline.read(cx).composer.clone();
                    composer.update(cx, |composer, cx| composer.add_meeting(window, cx));
                }
            }));
        }
        if calls {
            let running = room.huddle.clone();
            let label = cx.text(if running.is_some() {
                "chat.huddle.join"
            } else {
                "chat.huddle.start"
            });
            let huddle = move |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                match &running {
                    Some(call) => open(call_route(call), window, cx),
                    None => this.call(&id, true, window, cx),
                }
            };
            ways.push(item("huddle", "headphones", label, huddle));
        }
        ways
    }

    /// Calls everybody in a conversation, or begins a huddle that people come to by themselves.
    fn call(&mut self, room: &str, huddle: bool, window: &mut Window, cx: &mut Context<Self>) {
        // A second click would ring everybody twice.
        if std::mem::replace(&mut self.calling, true) {
            return;
        }
        let input = chat::CallStartInput {
            conversation: room.to_owned(),
            huddle: Some(huddle),
        };
        cx.call_in::<chat::CallStart>(window, input, |this, answer, window, cx| {
            this.calling = false;
            match answer {
                Ok(started) => open(call_route(&started.call.id), window, cx),
                Err(error) => toast_problem(&error, window, cx),
            }
            cx.notify();
        });
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_meeting_is_planned_with_whoever_is_there() {
        let room = |kind: &str, more: serde_json::Value| -> Room {
            let people =
                json!([{ "id": "ada", "name": "Ada" }, { "id": "grace", "name": "Grace" }]);
            let mut room = json!({ "id": "c", "kind": kind, "people": people });
            room.as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            serde_json::from_value(room).unwrap()
        };
        let plan = |kind, more| planning(&room(kind, more), "ada").map(|route| route.to_string());
        let direct = plan("direct", json!({}));
        assert_eq!(direct.as_deref(), Some("#/calendar?invite=grace"));
        let space = plan("space", json!({}));
        assert_eq!(space.as_deref(), Some("#/calendar?create=meeting"));
        assert_eq!(plan("direct", json!({ "peerDeparted": true })), None);
        assert_eq!(plan("self", json!({})), None);
    }
}
