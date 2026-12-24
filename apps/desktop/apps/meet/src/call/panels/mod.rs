//! What stands beside the stage: who is there, what is written, and what the people do together. One panel is open at a
//! time. What has to go on while it is closed, such as the messages that are counted, is kept as long as the call.

mod activities;
mod agenda;
mod agent;
mod assistant;
mod attached;
mod chat;
mod files;
mod host;
mod hosting;
mod info;
mod memory;
mod people;
mod polls;
mod questions;
mod recording;
mod rooms;
mod used;

pub use agenda::Agenda;
pub use hosting::{Hosting, told};
pub use people::admit;
pub use recording::Recording;

use self::{
    activities::Activities, assistant::Assistant, chat::Chat, host::Host, info::Info,
    people::People, used::Used,
};
use super::Room;
use gpui::{
    AnyElement, AnyView, App, AppContext, Context, Div, Entity, InteractiveElement, IntoElement,
    ParentElement, SharedString, Styled, Subscription, Task, Window, div, px,
};
use gpui_component::{Disableable, Selectable, Sizable, button::Button, scroll::ScrollableElement};
use ows_api::Capability;
use ows_ui::{
    Calls, Named, Paints, Words,
    parts::{chip, column, quiet, row, symbol},
};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Assistant,
    Agenda,
    Sources,
    Info,
    People,
    Chat,
    Activities,
    Host,
    Recording,
}

impl Panel {
    /// Whether it is about the meeting rather than about its people. The two stand at the two ends of the bar.
    pub fn helps(self) -> bool {
        matches!(self, Self::Assistant | Self::Agenda | Self::Sources)
    }

    /// Its name in menus and for a tour, its icon, and its title.
    pub fn named(self, meeting: bool) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Assistant => ("assistant", "wand_stars", "meet.panel.assistant"),
            Self::Agenda => ("agenda", "checklist", "meet.panel.agenda"),
            Self::Sources => ("sources", "library_books", "meet.panel.sources"),
            Self::Info => ("info", "info", "meet.info.title"),
            Self::People => ("people", "group", "meet.people.title"),
            Self::Chat => ("chat", "chat", "meet.chat.title"),
            Self::Activities => ("activities", "bar_chart", "meet.panel.activities"),
            Self::Host => ("host", "security", "meet.host.title"),
            // What is recorded of a meeting becomes its notes.
            Self::Recording if meeting => ("recording", "edit_note", "meet.recording.notesTitle"),
            Self::Recording => ("recording", "radio_button_checked", "meet.recording.title"),
        }
    }
}

/// The panels of the call the person is in.
pub struct Panels {
    room: Entity<Room>,
    open: Option<(Panel, AnyView)>,
    pub chat: Entity<Chat>,
    pub recording: Entity<Recording>,
    pub hosting: Entity<Hosting>,
    pub agenda: Entity<Agenda>,
    assistant: Entity<Assistant>,
}

impl Panels {
    pub fn new(room: &Entity<Room>, window: &mut Window, cx: &mut App) -> Self {
        let hosting = cx.new(|cx| Hosting::new(room.clone(), cx));
        Self {
            open: None,
            agenda: cx.new(|cx| Agenda::new(room.clone(), hosting.clone(), window, cx)),
            assistant: cx.new(|cx| Assistant::new(hosting.clone(), window, cx)),
            hosting,
            chat: cx.new(|cx| Chat::new(room.clone(), window, cx)),
            recording: cx.new(|cx| Recording::new(room.clone(), cx)),
            room: room.clone(),
        }
    }

    pub fn open(&self) -> Option<Panel> {
        self.open.as_ref().map(|(panel, _)| *panel)
    }

    /// The panels there are in this call, in the order of their buttons.
    pub fn offered(&self, cx: &App) -> Vec<Panel> {
        let room = self.room.read(cx);
        let meeting = room.is_meeting();
        let all = [
            (Panel::Assistant, meeting),
            (Panel::Agenda, meeting),
            (Panel::Sources, meeting),
            (Panel::Info, true),
            (Panel::People, true),
            (Panel::Chat, true),
            (Panel::Activities, meeting),
            (Panel::Host, room.hosts() && meeting),
            (Panel::Recording, self.recording.read(cx).is_there()),
        ];
        let there = all.into_iter().filter(|(_, there)| *there);
        there.map(|(panel, _)| panel).collect()
    }

    /// Opens a panel, or closes the one that is open.
    pub fn show(&mut self, panel: Option<Panel>, window: &mut Window, cx: &mut App) {
        let room = self.room.clone();
        self.open = panel.map(|panel| {
            let hosting = self.hosting.clone();
            let view: AnyView = match panel {
                Panel::Assistant => self.assistant.clone().into(),
                Panel::Agenda => self.agenda.clone().into(),
                Panel::Sources => cx.new(|cx| Used::new(hosting, window, cx)).into(),
                Panel::Activities => cx.new(|cx| Activities::new(room, window, cx)).into(),
                Panel::Info => cx.new(|cx| Info::new(room, cx)).into(),
                Panel::People => cx.new(|cx| People::new(room, hosting, window, cx)).into(),
                Panel::Chat => self.chat.clone().into(),
                Panel::Host => cx.new(|cx| Host::new(room, hosting, window, cx)).into(),
                Panel::Recording => self.recording.clone().into(),
            };
            (panel, view)
        });
        let whole = matches!(panel, Some(Panel::People | Panel::Host));
        self.room
            .update(cx, |room, cx| room.need_everyone(whole, cx));
        let reads = panel == Some(Panel::Chat);
        self.chat
            .update(cx, |chat, cx| chat.open(reads, window, cx));
    }

    /// What the open panel shows. The messages and the people keep their place by themselves, and all else scrolls.
    pub fn body(&self) -> Option<AnyElement> {
        let (panel, view) = self.open.as_ref()?;
        // Every panel is a place of its own: one does not open as far down as the last one was scrolled.
        let place = div().id(("panel", *panel as usize)).size_full();
        let body = div().size_full();
        Some(match panel {
            Panel::Chat | Panel::People => place.child(view.clone()).into_any_element(),
            _ => {
                let inner = column().px(px(20.)).pb(px(20.)).child(view.clone());
                let body = body.overflow_y_scrollbar().child(inner);
                place.child(body).into_any_element()
            }
        })
    }
}

/// What a panel does when something is pressed: the workspace is asked, what went wrong is said in the panel, and what
/// the panel shows is read again.
#[derive(Default)]
pub struct Doing {
    pub busy: bool,
    pub problem: Option<SharedString>,
}
pub trait Does: Sized + 'static {
    fn doing(&mut self) -> &mut Doing;
    fn read(&mut self, cx: &mut Context<Self>);

    fn act<C: Capability>(
        &mut self,
        input: C::Input,
        window: &Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        *self.doing() = Doing {
            busy: true,
            problem: None,
        };
        cx.call_in::<C>(window, input, |this, answer, window, cx| {
            this.doing().busy = false;
            match answer {
                Ok(_) => then(this, window, cx),
                Err(error) => this.doing().problem = Some(cx.problem(&error)),
            }
            this.read(cx);
        });
        cx.notify();
    }
}

/// Reads something now, again when the workspace tells of it, and this many seconds after the last time.
pub fn beat<V: 'static>(
    kinds: &'static [&'static str],
    seconds: u64,
    cx: &mut Context<V>,
    read: fn(&mut V, &mut Context<V>),
) -> (Subscription, Task<()>) {
    let beats = cx.spawn(async move |view, cx| {
        while view.update(cx, read).is_ok() {
            let timer = cx.background_executor().timer(Duration::from_secs(seconds));
            timer.await;
        }
    });
    (cx.follow(kinds, read), beats)
}

/// The mark of what an agent does or says: whoever sees it knows that it is no person.
pub fn mark(cx: &App) -> Div {
    let paint = cx.paint();
    chip(
        cx.text("meet.hosting.mark"),
        paint.tertiary_container,
        paint.on_surface,
    )
}

/// Words that say nothing is there yet.
fn nothing(text: impl Into<SharedString>, cx: &App) -> Div {
    quiet(text, cx).py(px(8.))
}

/// Who gets to read an answer: everyone in the call, or the person alone. `why` says why it cannot be everyone.
fn who_reads(
    everyone: bool,
    why: Option<SharedString>,
    chosen: impl Fn(bool, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> Div {
    let choices = [
        (true, "groups", "meet.sources.scopePublic", "to-everyone"),
        (false, "lock", "meet.sources.scopePrivate", "to-me"),
    ];
    let choices = choices.map(|(to, icon, text, id)| {
        let chosen = chosen.clone();
        let button = Button::new(id)
            .small()
            .icon(symbol(icon).size(px(16.)))
            .label(cx.text(text))
            .selected(everyone == to)
            .disabled(to && why.is_some())
            .on_click(move |_, window, cx| chosen(to, window, cx));
        let button = match why.clone().filter(|_| to) {
            Some(why) => button.tooltip(why),
            None => button,
        };
        div().relative().child(button.named(id))
    });
    row().flex_wrap().gap(px(8.)).children(choices)
}
