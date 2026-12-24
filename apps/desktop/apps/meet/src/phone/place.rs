//! What the place for calls shows of the telephone: the keys or the call in the middle of it, a number under the field
//! for people, and the calls there were.

use super::{
    Phone,
    active::Active,
    ask,
    dialer::{Closed, Dialer},
    facts::{Record, clean, is_number},
    history,
    keypad::LOW,
};
use crate::page::names::Names;
use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, Subscription, Window, div, prelude::*, px,
};
use ows_api::rtc::{PhoneHistory, PhoneHistoryInput};
use ows_ui::{
    Calls as _, Named, Words,
    parts::{column, icon_button, quiet, row},
};
use serde::Deserialize;

pub struct Place {
    phone: Entity<Phone>,
    names: Entity<Names>,
    dialer: Entity<Dialer>,
    active: Entity<Active>,
    records: Vec<Record>,
    /// Whether the keys are open.
    keys: bool,
    /// What the calls that were are known for: whether there is a number, and how many ended here.
    known: (bool, usize),
    /// How often the call that ended last is still looked for: the server lets go of a call a moment before it lists it.
    looks: usize,
    /// Whether a call takes the place of the keys.
    calls: bool,
    _subscriptions: Vec<Subscription>,
}

/// The telephone is asked how it is every few seconds, and the list with it as long as a call is missing in it.
const LOOKS: usize = 5;

#[derive(Deserialize)]
struct Records {
    entries: Vec<Record>,
}

impl Place {
    pub fn new(names: Entity<Names>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let phone = Phone::of(cx);
        let dialer = cx.new(|cx| Dialer::new(phone.clone(), names.clone(), window, cx));
        let active = cx.new(|cx| Active::new(phone.clone(), names.clone(), cx));
        let subscriptions = vec![
            cx.observe_in(&phone, window, |this, _, window, cx| {
                this.follow(cx);
                let calls = this.phone.read(cx).call().is_some();
                // The keys are back, and take what is typed again.
                if std::mem::replace(&mut this.calls, calls) && !calls && this.takes_all(cx) {
                    this.dialer
                        .update(cx, |dialer, cx| dialer.focus(window, cx));
                }
            }),
            cx.observe(&dialer, |_, _, cx| cx.notify()),
            cx.subscribe(&dialer, |this, _, _: &Closed, cx| {
                this.keys = false;
                cx.notify();
            }),
        ];
        let mut this = Self {
            phone,
            names,
            dialer,
            active,
            records: vec![],
            keys: false,
            known: (false, 0),
            looks: 0,
            calls: false,
            _subscriptions: subscriptions,
        };
        this.follow(cx);
        this
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let phone = self.phone.read(cx);
        let now = (phone.status.enabled, phone.ended);
        if self.known != now {
            self.known = now;
            self.looks = LOOKS;
            self.read(cx);
        } else if self.looks > 0 && !self.lists_last(cx) {
            self.looks -= 1;
            self.read(cx);
        }
        cx.notify();
    }

    /// Whether the call that ended last is in the list, or none did.
    fn lists_last(&self, cx: &App) -> bool {
        let last = self.phone.read(cx).last.as_ref();
        last.is_none_or(|last| self.records.iter().any(|record| record.call.id == *last))
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        if !self.phone.read(cx).status.enabled {
            self.records.clear();
            return;
        }
        cx.work(
            |api| ask::<PhoneHistory, Records>(&api, &PhoneHistoryInput::default()),
            |this, answer, cx| {
                let Ok(answer) = answer else { return };
                this.records = answer.entries;
                let last = this.phone.read(cx).last.clone();
                let failed = this.records.iter().find(|record| {
                    Some(&record.call.id) == last.as_ref() && record.result == "failed"
                });
                let failed = failed.map(|record| record.call.clone());
                this.dialer.update(cx, |dialer, cx| {
                    dialer.failed = failed;
                    cx.notify();
                });
                let peers: Vec<_> = this
                    .records
                    .iter()
                    .filter_map(|it| it.call.peer.clone())
                    .collect();
                this.names.update(cx, |names, cx| names.want(peers, cx));
            },
        );
    }

    pub fn is_on(&self, cx: &App) -> bool {
        self.phone.read(cx).status.enabled
    }
    /// The number of a member, where the person can call it.
    pub fn extension(&self, user: &str, cx: &App) -> Option<String> {
        let extensions = &self.phone.read(cx).status.extensions;
        let one = extensions.iter().find(|one| one.user == user);
        one.map(|one| one.number.clone())
    }
    pub fn records(&self) -> &[Record] {
        &self.records
    }

    /// Whether the keys or the call take the place of everything else.
    pub fn takes_all(&self, cx: &App) -> bool {
        let phone = self.phone.read(cx);
        let own = phone.call().is_some_and(|call| !call.other);
        phone.status.enabled && !phone.away && (self.keys || own)
    }

    /// Puts a number in the field, from a contact or from a call that was, for the person to look at.
    pub fn put(
        &mut self,
        number: &str,
        line: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.keys = true;
        self.dialer.update(cx, |dialer, cx| {
            dialer.put(number, line, window, cx);
            dialer.focus(window, cx);
        });
        cx.notify();
    }

    /// Follows what is typed in the field for people: a number is looked up as one.
    pub fn typed(&mut self, typed: &str, window: &mut Window, cx: &mut Context<Self>) {
        let digits = clean(typed);
        let number = if is_number(&digits) {
            digits
        } else {
            String::new()
        };
        self.dialer
            .update(cx, |dialer, cx| dialer.put(&number, None, window, cx));
    }

    /// The call is looked at again, by whoever comes back to this place.
    pub fn look(&self, cx: &mut Context<Self>) {
        self.phone.update(cx, |phone, cx| {
            phone.look_away(false, cx);
            phone.read(cx);
        });
    }

    /// The button beside the field for people that opens the keys.
    pub fn draw_toggle(&self, cx: &mut Context<Self>) -> Div {
        let button = icon_button("keypad", "dialpad", cx.text("meet.phone.keypad"));
        let button = button.on_click(cx.listener(|this, _, window, cx| {
            this.keys = true;
            this.dialer
                .update(cx, |dialer, cx| dialer.focus(window, cx));
            cx.notify();
        }));
        div().relative().child(button.named("keypad"))
    }

    /// What stands under the field for people: the person's own number, and the number that is typed there.
    pub fn draw_under(&self, chosen: bool, cx: &mut Context<Self>) -> Div {
        let phone = self.phone.read(cx);
        let other = phone.call().is_some_and(|call| call.other);
        let note = if other {
            "meet.phone.occupied"
        } else if !phone.status.ready {
            "meet.phone.down"
        } else if chosen {
            "meet.phone.selected"
        } else {
            "meet.phone.emergency"
        };
        let number = self.dialer.read(cx).my_number(cx);
        let typed = !chosen && !other && !self.dialer.read(cx).is_empty();
        let line = typed.then(|| self.dialer.update(cx, |dialer, cx| dialer.draw_line(cx)));
        column()
            .gap(px(8.))
            .child(
                row()
                    .flex_wrap()
                    .justify_between()
                    .gap(px(8.))
                    .child(number)
                    .child(quiet(cx.text(note), cx)),
            )
            .children(line)
    }

    pub fn draw_record(&self, record: &Record, cx: &mut Context<Self>) -> AnyElement {
        let (number, line) = (record.call.number.clone(), record.call.line.clone());
        let this = cx.entity().downgrade();
        let again = move |window: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| this.put(&number, line.clone(), window, cx));
        };
        let (phone, names) = (self.phone.read(cx), self.names.read(cx));
        history::draw(record, phone, names, again, cx)
    }
}

impl Render for Place {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let low = f32::from(window.viewport_size().height) <= LOW;
        let calls = self.phone.read(cx).call().is_some();
        let shown = if calls {
            self.active.clone().into_any_element()
        } else {
            self.dialer.clone().into_any_element()
        };
        column()
            .id("telephone-place")
            .size_full()
            .items_center()
            .overflow_y_scroll()
            .p(px(if low { 8. } else { 16. }))
            // In the middle, and from its top where there is not room for all of it.
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .w_full()
                    .when(calls, |place| place.h_full())
                    .when(!calls, |place| place.flex_none().my_auto())
                    .child(shown),
            )
    }
}
