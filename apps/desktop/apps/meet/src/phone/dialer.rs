//! A number on its way to being called: who it belongs to, over which line it goes and what stands on the other
//! side's display. The server says all of that before anything is dialed, and only the person dials.

mod draw;

use super::{
    Phone, ask,
    facts::{Call, Preview, clean, is_number, may_stand},
};
use crate::page::names::Names;
use gpui::{
    App, AppContext, Context, Entity, EventEmitter, Focusable, KeyDownEvent, Subscription, Task,
    Window,
};
use gpui_component::input::{InputEvent, InputState};
use ows_api::{
    contacts::{ContactList, ContactListInput},
    rtc::{PhonePrepare, PhonePrepareInput},
};
use ows_ui::{Calls as _, Words, Workspace};
use std::time::Duration;

/// A number is looked up once the person stops typing, and again before the server forgets what it prepared.
const SETTLED: Duration = Duration::from_millis(240);
const RENEWED: Duration = Duration::from_secs(50);
/// How long a key is held for its other meaning.
const HELD: Duration = Duration::from_millis(500);
/// Fewer digits than this are nobody's number.
const LEAST: [usize; 2] = [3, 8];

/// The person puts the keys away.
pub struct Closed;

/// Somebody whose number begins like this one.
#[derive(Clone)]
struct Known {
    name: String,
    number: String,
    /// The member it is, or nothing for a contact.
    user: Option<String>,
}

pub struct Dialer {
    phone: Entity<Phone>,
    names: Entity<Names>,
    input: Entity<InputState>,
    digits: String,
    /// The line the person chose, where more than one leads there.
    line: Option<String>,
    ready: Option<Preview>,
    refused: bool,
    contacts: Vec<Known>,
    /// The call before, where it failed: what the network said of it stands under its number.
    pub failed: Option<Call>,
    /// Whether all who fit are listed, and not only the first.
    all: bool,
    /// What the phone was like when the number was looked up.
    seen: (i64, usize, bool, bool),
    turn: usize,
    looks: Task<()>,
    holds: Option<Task<()>>,
    held: bool,
    _subscriptions: Vec<Subscription>,
}
impl EventEmitter<Closed> for Dialer {}

impl Dialer {
    pub fn new(
        phone: Entity<Phone>,
        names: Entity<Names>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let empty = cx.text("meet.phone.empty");
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(empty));
        let subscriptions = vec![
            cx.subscribe_in(
                &input,
                window,
                |this, input, event, window, cx| match event {
                    InputEvent::Change => {
                        let typed = clean(&input.read(cx).value());
                        this.change(typed, window, cx);
                    }
                    InputEvent::PressEnter { .. } => this.dial(cx),
                    _ => {}
                },
            ),
            cx.observe(&phone, |this, phone, cx| {
                let now = Self::seen(phone.read(cx));
                if this.seen != now {
                    this.seen = now;
                    this.look(cx);
                }
                cx.notify();
            }),
            cx.observe(&names, |_, _, cx| cx.notify()),
        ];
        Self {
            seen: Self::seen(phone.read(cx)),
            phone,
            names,
            input,
            digits: String::new(),
            line: None,
            ready: None,
            refused: false,
            contacts: vec![],
            failed: None,
            all: false,
            turn: 0,
            looks: Task::ready(()),
            holds: None,
            held: false,
            _subscriptions: subscriptions,
        }
    }

    fn seen(phone: &Phone) -> (i64, usize, bool, bool) {
        let status = &phone.status;
        let calls = status.call.is_some();
        (status.revision, phone.ended, status.ready, calls)
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.focus_handle(cx).focus(window, cx);
    }
    pub fn is_empty(&self) -> bool {
        self.digits.is_empty()
    }

    /// Puts a number in the field, for the line it was called on before if there is one.
    pub fn put(
        &mut self,
        number: &str,
        line: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.line = None;
        self.change(clean(number), window, cx);
        if line.is_some() {
            self.line = line;
            self.look(cx);
        }
    }

    fn change(&mut self, digits: String, window: &mut Window, cx: &mut Context<Self>) {
        let next = if may_stand(&digits) {
            digits
        } else {
            self.digits.clone()
        };
        // The field shows what will be dialed, without the signs somebody pasted.
        if self.input.read(cx).value().as_ref() != next.as_str() {
            let shown = next.clone();
            self.input
                .update(cx, |input, cx| input.set_value(shown, window, cx));
        }
        if self.digits == next {
            return;
        }
        let status = &self.phone.read(cx).status;
        let chosen = self.line.as_deref().and_then(|line| status.line(line));
        // A switchboard has no numbers of other countries.
        let fits = chosen.is_some_and(|line| !line.office || !next.starts_with('+'));
        if next.is_empty() || !fits {
            self.line = None;
        }
        self.digits = next;
        self.contacts.clear();
        self.all = false;
        self.look(cx);
    }

    /// The line the number goes over: none where it is somebody's extension.
    fn way(&self, cx: &App) -> Option<String> {
        let status = &self.phone.read(cx).status;
        if status.extension(&self.digits).is_some() {
            return None;
        }
        let found = || status.way(&self.digits).map(|line| line.id.clone());
        self.line.clone().or_else(found)
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        self.turn += 1;
        self.ready = None;
        self.refused = false;
        self.looks = Task::ready(());
        cx.notify();
        let status = &self.phone.read(cx).status;
        if !is_number(&self.digits) || !status.ready || status.call.is_some() {
            return;
        }
        let members = status.extensions.iter().map(|one| one.user.clone());
        let members: Vec<_> = members.collect();
        self.names.update(cx, |names, cx| names.want(members, cx));
        let turn = self.turn;
        let long = self.digits.len() >= LEAST[usize::from(self.digits.starts_with('+'))];
        self.looks = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLED).await;
            let _ = this.update(cx, |this, cx| this.look_for_contacts(turn, cx));
            if !long {
                return;
            }
            // What was prepared is good for a while only.
            while this.update(cx, |this, cx| this.prepare(turn, cx)).is_ok() {
                cx.background_executor().timer(RENEWED).await;
            }
        });
    }

    fn prepare(&mut self, turn: usize, cx: &mut Context<Self>) {
        let input = PhonePrepareInput {
            number: self.digits.clone(),
            device: self.phone.read(cx).device.clone(),
            line: self.way(cx),
        };
        cx.work(
            move |api| ask::<PhonePrepare, Preview>(&api, &input),
            move |this, answer, cx| {
                if this.turn != turn {
                    return;
                }
                this.refused = answer.is_err();
                this.ready = answer.ok();
                cx.notify();
            },
        );
    }

    fn look_for_contacts(&mut self, turn: usize, cx: &mut Context<Self>) {
        let extension = self.phone.read(cx).status.extension(&self.digits).is_some();
        if extension || !Workspace::of(cx).has("contacts") {
            return;
        }
        let digits = self.digits.clone();
        let input = ContactListInput {
            query: Some(digits.clone()),
            limit: Some(20),
            ..Default::default()
        };
        cx.call::<ContactList>(input, move |this, answer, cx| {
            let Ok(answer) = answer else { return };
            if this.turn != turn {
                return;
            }
            let mut found: Vec<Known> = vec![];
            for contact in answer.contacts {
                for phone in &contact.phones {
                    let number = phone.e164.as_ref().filter(|number| !number.is_empty());
                    let number = clean(number.unwrap_or(&phone.value));
                    let fits = is_number(&number) && number.contains(&digits);
                    if fits && !found.iter().any(|known| known.number == number) {
                        found.push(Known {
                            name: contact.name.full.clone(),
                            number,
                            user: None,
                        });
                    }
                }
            }
            this.contacts = found;
            cx.notify();
        });
    }

    /// Those whose number begins like this one: members first, then the person's contacts.
    fn known(&self, cx: &App) -> Vec<Known> {
        let status = &self.phone.read(cx).status;
        if !is_number(&self.digits) || status.extension(&self.digits).is_some() {
            return vec![];
        }
        let names = self.names.read(cx);
        let members = status.extensions.iter().filter_map(|one| {
            let member = names.member(&one.user)?;
            one.number.starts_with(&self.digits).then(|| Known {
                name: member.name.clone(),
                number: one.number.clone(),
                user: Some(one.user.clone()),
            })
        });
        let mut all: Vec<_> = members.collect();
        let contacts = self.contacts.iter();
        for one in contacts.filter(|one| one.number != self.digits) {
            if !all.iter().any(|known| known.number == one.number) {
                all.push(one.clone());
            }
        }
        all
    }

    fn dial(&mut self, cx: &mut Context<Self>) {
        let phone = self.phone.read(cx);
        if phone.busy || !phone.status.ready || phone.status.call.is_some() {
            return;
        }
        if let Some(ready) = self.ready.take() {
            self.phone.update(cx, |phone, cx| phone.start(ready, cx));
        }
    }

    fn press(&mut self, key: char, window: &mut Window, cx: &mut Context<Self>) {
        self.change(format!("{}{key}", self.digits), window, cx);
        self.focus(window, cx);
    }

    /// Does something else once a key was held for a while.
    fn hold(
        &mut self,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.held = false;
        self.holds = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(HELD).await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.held = true;
                then(this, window, cx);
            });
        }));
    }
    /// Whether the click at the end of a press still counts: not where the key was held.
    fn let_go(&mut self) -> bool {
        self.holds = None;
        !std::mem::take(&mut self.held)
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.key == "escape" {
            cx.stop_propagation();
            cx.emit(Closed);
            return;
        }
        // The field takes the keys itself while it has the focus.
        let typing = self.input.focus_handle(cx).is_focused(window);
        let plain = !event.keystroke.modifiers.modified();
        if typing || !plain {
            return;
        }
        let typed = event.keystroke.key_char.as_deref().unwrap_or_default();
        if event.keystroke.key == "backspace" {
            self.erase(window, cx);
        } else if typed.len() == 1 && may_stand(typed) {
            self.press(typed.chars().next().unwrap_or_default(), window, cx);
        } else {
            return;
        }
        cx.stop_propagation();
    }

    fn erase(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut digits = self.digits.clone();
        digits.pop();
        self.change(digits, window, cx);
        self.focus(window, cx);
    }
}
