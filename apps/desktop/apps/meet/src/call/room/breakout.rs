//! Breakout rooms: for a while a meeting is split into smaller calls. Whoever goes into one keeps their place in the
//! meeting, which is how they hear of the time that is left and of what the host says to every room, and comes back to
//! it when the rooms close.

use super::{At, Ending, Joined, Room, Stand, Way};
use gpui::Context;
use ows_api::{
    meet::{
        BreakoutGet, BreakoutGetInput, BreakoutHelp, BreakoutHelpInput,
        breakout_get::{Breakout, Room as Part},
    },
    rtc::{CallLeave, CallLeaveInput},
};
use ows_calls::{
    call::Call,
    local::{Control, Held},
};
use ows_ui::{Calls as _, Words};
use std::time::{Duration, Instant};

/// The rooms are read again this often while they are open, beside the events.
const AGAIN: Duration = Duration::from_secs(15);
/// Once their time is over, it is the reading that closes them.
const OVERDUE: Duration = Duration::from_secs(2);

/// The meeting the person came from, while they are in a room of it.
pub(super) struct Main {
    at: At,
    joined: Joined,
    /// Keeps the place of this device there, without sound and pictures.
    _place: Option<Call>,
}

impl Main {
    pub(super) fn into_joined(self) -> Joined {
        self.joined
    }
}

#[derive(Default)]
pub struct Rooms {
    now: Breakout,
    asked_at: Option<Instant>,
    /// When what is known now was answered.
    read_at: Option<Instant>,
    shown: Option<i64>,
}
impl Rooms {
    pub fn are_open(&self) -> bool {
        matches!(self.now.state.as_str(), "open" | "closing")
    }
    /// They were made, and nobody can go into one yet.
    pub fn are_ready(&self) -> bool {
        self.now.state == "draft" && !self.now.rooms.is_empty()
    }
    pub fn now(&self) -> &Breakout {
        &self.now
    }
    /// The room the person belongs to.
    pub fn own(&self) -> Option<&Part> {
        let own = self.now.my_room.as_ref()?;
        self.now.rooms.iter().find(|room| room.id == *own)
    }
    /// How many seconds they stay open, where they do not stay open until somebody closes them.
    pub fn left(&self) -> Option<i64> {
        let left = self.now.remaining_seconds.filter(|_| self.are_open())?;
        let since = self.read_at.map_or(0, |at| at.elapsed().as_secs() as i64);
        Some((left - since).max(0))
    }
    /// Whether everyone is told to come to an end.
    pub fn end(&self) -> bool {
        let soon = |left| left <= self.now.countdown_seconds;
        self.now.in_countdown || self.left().is_some_and(soon)
    }
}

impl Room {
    /// Whether the person is in a room of a meeting, and their place in the meeting is kept.
    pub fn is_apart(&self) -> bool {
        self.main.is_some()
    }
    /// The room of the meeting the person is in. A host may be in one they do not belong to.
    pub fn room_apart(&self) -> Option<&Part> {
        let call = self.id().filter(|_| self.is_apart())?;
        let mut rooms = self.rooms.now().rooms.iter();
        rooms.find(|room| room.call_id.as_deref() == Some(call))
    }
    /// What leads back to it: the meeting, also from a room of it.
    pub fn place(&self) -> &At {
        self.main.as_ref().map_or(&self.at, |main| &main.at)
    }
    /// The call of the meeting, whichever of its rooms the person is in.
    pub fn whole(&self) -> Option<String> {
        let joined = match &self.main {
            Some(main) => &main.joined,
            None => self.joined.as_ref().filter(|_| self.is_meeting())?,
        };
        Some(joined.call.id.clone())
    }

    pub fn read_rooms(&mut self, cx: &mut Context<Self>) {
        let Some(call) = self.whole().filter(|_| self.stand == Stand::In) else {
            return;
        };
        self.rooms.asked_at = Some(Instant::now());
        let asked = call.clone();
        cx.call::<BreakoutGet>(BreakoutGetInput { call }, move |room, answer, cx| {
            let Ok(answer) = answer else { return };
            if room.whole().as_ref() != Some(&asked) {
                return;
            }
            room.rooms.now = answer.breakout;
            room.rooms.read_at = Some(Instant::now());
            // The call of the room ends as well, but its word may come later or not at all.
            if room.is_apart() && room.stand == Stand::In && !room.rooms.are_open() {
                room.go_back(cx);
            }
        });
    }

    /// Counts the seconds that are left.
    pub(super) fn count_down(&mut self, now: Instant, cx: &mut Context<Self>) {
        if !self.rooms.are_open() {
            return;
        }
        let left = self.rooms.left();
        if left != self.rooms.shown {
            self.rooms.shown = left;
            cx.notify();
        }
        let every = if left == Some(0) { OVERDUE } else { AGAIN };
        if self.rooms.asked_at.is_none_or(|at| now - at >= every) {
            self.read_rooms(cx);
        }
    }

    /// What is on, to be on in the call the person goes to as well. They turned it on themselves.
    pub(super) fn on_now(&self) -> Vec<Control> {
        let all = [Control::Microphone, Control::Camera];
        let on = all.into_iter();
        on.filter(|control| self.own.held(*control) == Held::On)
            .collect()
    }

    /// Goes into a room of the meeting, or from one room to another.
    pub fn go_into(&mut self, call: String, cx: &mut Context<Self>) {
        let at = At::Call(call);
        if self.stand != Stand::In || self.at == at {
            return;
        }
        let main = match self.main.take() {
            Some(main) => {
                self.give_up(cx);
                main
            }
            None => {
                let Some(joined) = self.joined.take() else {
                    return;
                };
                let place = self.call.take();
                if let Some(place) = &place {
                    place.rest();
                }
                Main {
                    at: self.at.clone(),
                    joined,
                    _place: place,
                }
            }
        };
        self.main = Some(main);
        self.go(at, Way::default(), cx);
    }

    /// Back to the meeting, with the devices on that were on in the room.
    pub fn go_back(&mut self, cx: &mut Context<Self>) {
        let Some(main) = self.main.take() else { return };
        self.give_up(cx);
        let way = Way {
            endpoint: main.joined.endpoint.clone(),
            ..Way::default()
        };
        self.go(main.at.clone(), way, cx);
    }

    fn go(&mut self, at: At, way: Way, cx: &mut Context<Self>) {
        let (on, choice) = (std::mem::take(&mut self.had_on), self.own.chosen.clone());
        self.forget();
        (self.joined, self.roster, self.leading) = (None, None, None);
        self.voices.clear();
        self.at = at;
        self.stand = Stand::Lobby;
        self.moves = true;
        self.enter(way, on, choice, cx);
    }

    /// Asks the host to come to the room.
    pub fn ask_for_help(&mut self, room: String, cx: &mut Context<Self>) {
        let Some(call) = self.whole() else { return };
        let message = None;
        self.act::<BreakoutHelp>(
            BreakoutHelpInput {
                call,
                room,
                message,
            },
            cx,
        );
    }

    /// Leaves the room, and not the meeting.
    fn give_up(&mut self, cx: &mut Context<Self>) {
        if let Some(joined) = self.joined.take() {
            leave(joined, cx);
        }
    }

    /// Leaves the meeting behind the room.
    pub(super) fn give_up_place(&mut self, cx: &mut Context<Self>) {
        if let Some(main) = self.main.take() {
            self.at = main.at;
            leave(main.joined, cx);
        }
    }

    /// The call is over for the person. From a room they come back to the meeting.
    pub(super) fn end(&mut self, ending: Ending, cx: &mut Context<Self>) {
        if !self.is_apart() {
            return self.finish(ending);
        }
        let why = (ending != Ending::Ended).then(|| cx.text(ending.text()));
        self.go_back(cx);
        self.told_of = why;
    }
}

pub(super) fn leave(joined: Joined, cx: &mut Context<Room>) {
    let (call, endpoint) = (joined.call.id, joined.endpoint);
    cx.call::<CallLeave>(CallLeaveInput { call, endpoint }, |_, _, _| {});
}
