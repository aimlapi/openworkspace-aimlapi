//! A call, from its lobby to its end. There is one at a time, and it does not belong to a place in the client: the
//! app shows it in its content, it may have a window of its own, and while the person is elsewhere a strip under the
//! other apps keeps it at hand. What the rest of the app needs of it:
//!
//! - `go` leads into the lobby of a meeting or a call, or into a call that was pressed,
//! - `Desk` says which call there is, for what shows it or leads back to it,
//! - `CallView` shows it in all its states,
//! - `ringing` is what shows incoming calls and the strip, over every app.

mod band;
mod bar;
pub(crate) mod devices;
mod joining;
mod led;
mod lobby;
pub(crate) mod look;
mod over;
mod panels;
mod picture;
mod present;
mod private;
mod room;
mod share;
mod stage;
mod strips;
mod tiles;
mod translation;
mod view;
mod window;

pub use joining::At;
pub use over::ringing;
pub use room::{Ending, Room, Stand, Wish};
pub use view::CallView;
pub use window::{bring_back, open_apart};

use crate::phone::Phone;
use gpui::{AnyWindowHandle, App, AppContext, Context, Entity, Global, Subscription, Task, Window};
use ows_calls::engine::{Device, DeviceKind, Engine, Watch};
use ows_ui::{Words, enter::Pressed, parts::confirm, work};
use std::{cell::OnceCell, sync::Arc};

/// The call of this client, and what the computer has for it.
#[derive(Default)]
pub struct Desk {
    /// What carries sound and pictures, or nothing where this build has nothing. It is asked for when it is first
    /// needed: the library is large, and most days begin without a call.
    engine: OnceCell<Option<Arc<dyn Engine>>>,
    devices: Vec<Device>,
    /// Hears that a device came or went.
    watch: Option<(Watch, Task<()>)>,
    pub room: Option<Entity<Room>>,
    /// Where the call has a window of its own.
    pub window: Option<AnyWindowHandle>,
    /// Whether the app shows the call now.
    pub shown: bool,
    _observed: Option<Subscription>,
}

struct Kept(Entity<Desk>);
impl Global for Kept {}

impl Desk {
    pub fn of(cx: &mut App) -> Entity<Self> {
        if let Some(kept) = cx.try_global::<Kept>() {
            return kept.0.clone();
        }
        let desk = cx.new(|cx| {
            cx.on_app_quit(Self::quit).detach();
            Self::default()
        });
        cx.set_global(Kept(desk.clone()));
        desk
    }

    fn engine(&self) -> Option<Arc<dyn Engine>> {
        self.engine.get_or_init(ows_engine::engine).clone()
    }

    pub fn show(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.shown != shown {
            self.shown = shown;
            cx.notify();
        }
    }

    /// The client ends: the call is left as by hand, so that the others see it at once. There is a moment for it, and
    /// nobody to tell how it went.
    fn quit(&mut self, cx: &mut Context<Self>) -> impl Future<Output = ()> + use<> {
        let room = self.room.take();
        let left = room.and_then(|room| room.update(cx, |room, cx| room.quit(cx)));
        async move {
            if let Some(left) = left {
                let _ = left.await;
            }
        }
    }

    fn take(&mut self, room: Option<Entity<Room>>, cx: &mut Context<Self>) {
        self._observed = room
            .as_ref()
            .map(|room| cx.observe(room, |_, _, cx| cx.notify()));
        self.room = room;
        cx.notify();
    }

    /// The devices of a kind there are now, the system's choice first. The first question looks for them, off the main
    /// thread, and the desk is told when there is an answer.
    fn devices(&self, kind: DeviceKind) -> impl Iterator<Item = &Device> {
        self.devices
            .iter()
            .filter(move |device| device.kind == kind)
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        let Some(engine) = self.engine() else { return };
        if self.watch.is_none() {
            let (tell, mut told) = futures_channel::mpsc::unbounded();
            let watch = engine.on_devices(Box::new(move |()| {
                let _ = tell.unbounded_send(());
            }));
            let task = cx.spawn(async move |desk, cx| {
                while futures_util::StreamExt::next(&mut told).await.is_some() {
                    if desk.update(cx, Self::look).is_err() {
                        break;
                    }
                }
            });
            self.watch = Some((watch, task));
        }
        let found = work::aside(move || engine.devices());
        cx.spawn(async move |desk, cx| {
            let Ok(found) = found.await else { return };
            let _ = desk.update(cx, |desk: &mut Self, cx| {
                desk.devices = found;
                cx.notify();
            });
        })
        .detach();
    }
}

pub(crate) fn library(cx: &mut App) -> Option<Arc<dyn Engine>> {
    let desk = Desk::of(cx);
    desk.read(cx).engine()
}

/// Whether the person is in a call of the workspace, or about to be.
pub(crate) fn goes_on(cx: &mut App) -> bool {
    let room = Desk::of(cx).read(cx).room.clone();
    room.is_some_and(|room| room.read(cx).goes_on())
}

/// Looks for the computer's devices, and tells the desk what there is.
pub(crate) fn look_at_devices(cx: &mut App) -> Entity<Desk> {
    let desk = Desk::of(cx);
    desk.update(cx, Desk::look);
    desk
}

/// Calls use this engine from now on, for tests.
#[cfg(any(test, feature = "testing"))]
pub fn use_engine(engine: Arc<dyn Engine>, cx: &mut App) {
    let engine = OnceCell::from(Some(engine));
    let desk = Desk::of(cx);
    desk.update(cx, |desk, _| {
        *desk = Desk {
            engine,
            ..Desk::default()
        }
    });
}

/// Goes to the lobby of a meeting or a call, or into a call the person pressed. Somebody who is in another call is asked
/// first: a device is in one call at a time.
pub fn go(at: At, pressed: Option<Pressed>, window: &mut Window, cx: &mut App) {
    let desk = Desk::of(cx);
    if let Some(room) = desk.read(cx).room.clone() {
        let now = room.read(cx);
        let over = matches!(now.stand, Stand::Over(_));
        if (now.at == at || *now.place() == at) && !over {
            let looks = now.stand == Stand::Lobby && !now.is_meeting();
            if let Some(pressed) = pressed.filter(|_| looks) {
                room.update(cx, |room, cx| room.press(pressed, cx));
            }
            return;
        }
        if now.goes_on() {
            let then = move |_: &mut Window, cx: &mut App| {
                room.update(cx, |room, cx| room.leave(false, cx));
                enter(at.clone(), pressed, cx);
            };
            return leave_first(then, window, cx);
        }
    }
    let phone = Phone::of(cx);
    if phone.read(cx).talks() {
        let then = move |_: &mut Window, cx: &mut App| {
            phone.update(cx, |phone, cx| phone.hang_up(cx));
            enter(at.clone(), pressed, cx);
        };
        return leave_first(then, window, cx);
    }
    enter(at, pressed, cx);
}

fn leave_first(then: impl Fn(&mut Window, &mut App) + 'static, window: &mut Window, cx: &mut App) {
    let (title, lead) = (cx.text("meet.other.title"), cx.text("meet.other.lead"));
    let action = cx.text("meet.other.leave");
    confirm(title, lead, action, false, then, window, cx);
}

fn enter(at: At, pressed: Option<Pressed>, cx: &mut App) {
    let room = cx.new(|cx| Room::new(at, pressed, cx));
    Desk::of(cx).update(cx, |desk, cx| desk.take(Some(room), cx));
}

/// Puts away a call that is over, or a lobby nobody entered from.
pub fn put_away(cx: &mut App) {
    let desk = Desk::of(cx);
    let goes_on = desk
        .read(cx)
        .room
        .as_ref()
        .is_some_and(|room| room.read(cx).goes_on());
    if !goes_on {
        desk.update(cx, |desk, cx| desk.take(None, cx));
        window::close(cx);
    }
}

/// Leaves whatever call there is: the person signs out, or the client goes to another workspace.
fn leave_all(cx: &mut App) {
    let desk = Desk::of(cx);
    if let Some(room) = desk.read(cx).room.clone() {
        room.update(cx, |room, cx| {
            if room.goes_on() {
                room.leave(false, cx);
            }
        });
        desk.update(cx, |desk, cx| desk.take(None, cx));
    }
    window::close(cx);
}
