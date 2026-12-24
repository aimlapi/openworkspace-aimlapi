//! One to-do in full, beside the list. What the person changes is saved as they leave a field or choose something.

mod assistant;
mod draw;

use crate::filter::here;
use assistant::Offer;
use gpui::{App, AppContext, Context, Entity, EventEmitter, ScrollHandle, Subscription, Window};
use gpui_component::{
    calendar::Date as Picked,
    date_picker::{DatePickerEvent, DatePickerState},
    input::{InputEvent, InputState, TextareaState},
};
use jiff::{
    SignedDuration,
    civil::{Date, DateTime, Time, Weekday},
};
use ows_api::copilot::agent_get::Agent;
use ows_api::todos::{
    ItemAssign, ItemAssignInput, ItemCreate, ItemCreateInput, ItemDelete, ItemDeleteInput,
    ItemFollow, ItemFollowInput, ItemSchedule, ItemScheduleInput, ItemUnschedule,
    ItemUnscheduleInput, ItemUpdate, ItemUpdateInput, item_list::Item, list_list::List,
};
use ows_ui::{
    Answer, Calls, Route, When, Words, Workspace,
    parts::{confirm, toast, toast_problem},
    pick::{Chosen, People, Someone},
};

/// How wide it is.
pub const WIDE: f32 = 380.;

/// What the list has to know.
pub enum Changed {
    Saved,
    Closed,
    /// A step to open.
    Open(String),
    /// A to-do to finish or open again.
    Done(String),
}

pub struct Detail {
    item: Item,
    steps: Vec<Item>,
    lists: Vec<List>,
    title: Entity<InputState>,
    notes: Entity<TextareaState>,
    step: Entity<InputState>,
    due: Entity<DatePickerState>,
    planned: Entity<DatePickerState>,
    related: Entity<People>,
    assignee: Entity<People>,
    agent: Option<Agent>,
    offer: Option<Offer>,
    /// Whether a rule changes the to-do now.
    busy: bool,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}
impl EventEmitter<Changed> for Detail {}

fn day(text: &str) -> Option<Date> {
    text.get(..10)?.parse().ok()
}

impl Detail {
    pub fn new(
        item: Item,
        steps: Vec<Item>,
        lists: Vec<List>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let words = |id: &str, cx: &mut Context<Self>| cx.text(id);
        let (say_title, say_notes, say_step, say_people, say_assign) = (
            words("todos.title", cx),
            words("todos.addDetails", cx),
            words("todos.addStep", cx),
            words("todos.addPeople", cx),
            words("todos.assign", cx),
        );
        let title = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(say_title)
                .default_value(item.title.clone())
        });
        let notes = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 12)
                .placeholder(say_notes)
                .default_value(item.notes.clone().unwrap_or_default())
        });
        let step = cx.new(|cx| InputState::new(window, cx).placeholder(say_step));
        let due = cx.new(|cx| DatePickerState::new(window, cx));
        let planned = cx.new(|cx| DatePickerState::new(window, cx));
        let mine = Workspace::of(cx).me.user.id.clone();
        let related: Vec<_> = item
            .related
            .iter()
            .map(|one| Someone::person(&one.id, one.name.clone().unwrap_or_default()))
            .collect();
        let without = [mine];
        let related = cx.new(|cx| {
            People::new(say_people, window, cx)
                .without(without.clone())
                .having(related)
        });
        let assignee = cx.new(|cx| People::new(say_assign, window, cx).without(without).one());
        let subscriptions = vec![
            cx.subscribe_in(&title, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    this.save_title(window, cx);
                }
            }),
            cx.subscribe_in(&notes, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::Blur) {
                    this.save_notes(window, cx);
                }
            }),
            cx.subscribe_in(&step, window, |this, _, event, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.add_step(window, cx);
                }
            }),
            cx.subscribe_in(&due, window, |this, _, event, window, cx| {
                let DatePickerEvent::Change(value) = event;
                let date = value.start().map(|start| start.date());
                if date != this.due_date() {
                    let time = this.due_time();
                    this.save_due(date, time, window, cx);
                }
            }),
            cx.subscribe_in(&planned, window, |this, _, event, window, cx| {
                let DatePickerEvent::Change(value) = event;
                let date = value.start().map(|start| start.date());
                if date != this.block(cx).map(|(start, _)| start.date()) {
                    this.plan_day(date, window, cx);
                }
            }),
            cx.subscribe_in(&related, window, |this, people, _: &Chosen, window, cx| {
                let related = Some(people.read(cx).ids());
                let changes = ItemUpdateInput {
                    related,
                    ..this.changes()
                };
                this.update(changes, window, cx);
            }),
            cx.subscribe_in(&assignee, window, |this, people, _: &Chosen, window, cx| {
                if let Some(to) = people.read(cx).chosen().first().cloned() {
                    this.ask_assign(to, window, cx);
                }
            }),
        ];
        let mut this = Self {
            item,
            steps,
            lists,
            title,
            notes,
            step,
            due,
            planned,
            related,
            assignee,
            agent: None,
            offer: None,
            busy: false,
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        };
        this.show_dates(window, cx);
        this.meet_agent(cx);
        this
    }

    /// Takes the to-do as it is now. What the person is writing stays.
    pub fn fresh(&mut self, item: Item, steps: Vec<Item>, cx: &mut Context<Self>) {
        self.take(item);
        self.steps = steps;
        cx.notify();
    }

    /// What a rule offered was for the to-do as it was.
    fn take(&mut self, item: Item) {
        if item.version != self.item.version {
            self.offer = None;
        }
        self.item = item;
    }

    fn due_date(&self) -> Option<Date> {
        day(&self.item.due.as_ref()?.date)
    }
    fn due_time(&self) -> Option<Time> {
        self.item.due.as_ref()?.time.as_ref()?.parse().ok()
    }
    /// The time that is planned for it, as the clock here shows it.
    fn block(&self, cx: &App) -> Option<(DateTime, DateTime)> {
        let planned = self.item.planned.as_ref()?;
        let at = |text: &str| Some(here(text, cx)?.datetime());
        Some((at(&planned.start_at)?, at(&planned.end_at)?))
    }
    fn show_dates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let due = Picked::Single(self.due_date());
        let planned = Picked::Single(self.block(cx).map(|(start, _)| start.date()));
        for (field, date) in [(&self.due, due), (&self.planned, planned)] {
            // Setting a date closes the calendar, which the person may have open.
            if field.read(cx).date() != date {
                field.update(cx, |field, cx| field.set_date(date, window, cx));
            }
        }
    }

    fn may_edit(&self) -> bool {
        self.item.access != "read" && self.item.state != "done"
    }
    fn zone(&self, cx: &App) -> Option<String> {
        cx.clock().zone.iana_name().map(str::to_owned)
    }
    fn changes(&self) -> ItemUpdateInput {
        ItemUpdateInput {
            item: self.item.id.clone(),
            expected_version: Some(self.item.version),
            ..Default::default()
        }
    }

    fn update(&mut self, changes: ItemUpdateInput, window: &Window, cx: &mut Context<Self>) {
        cx.call_in::<ItemUpdate>(window, changes, |this, answer, window, cx| {
            this.took(answer, None, window, cx);
        });
    }
    fn took(
        &mut self,
        answer: Answer<Item>,
        said: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match answer {
            Ok(item) => {
                self.take(item);
                if let Some(said) = said {
                    toast(cx.text(said), window, cx);
                }
            }
            Err(error) => toast_problem(&error, window, cx),
        }
        // A date that was refused goes back to what it is.
        self.show_dates(window, cx);
        cx.emit(Changed::Saved);
    }

    fn save_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.title.read(cx).value().trim().to_owned();
        if title.is_empty() {
            let title = self.item.title.clone();
            self.title
                .update(cx, |field, cx| field.set_value(title, window, cx));
        } else if title != self.item.title && self.may_edit() {
            let changes = ItemUpdateInput {
                title: Some(title),
                ..self.changes()
            };
            self.update(changes, window, cx);
        }
    }
    fn save_notes(&mut self, window: &Window, cx: &mut Context<Self>) {
        let notes = self.notes.read(cx).value().trim().to_owned();
        if notes != self.item.notes.clone().unwrap_or_default() && self.may_edit() {
            let changes = ItemUpdateInput {
                notes: Some(notes),
                ..self.changes()
            };
            self.update(changes, window, cx);
        }
    }
    fn save_due(
        &mut self,
        date: Option<Date>,
        time: Option<Time>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let due = date.map(|date| match time {
            Some(time) => format!("{date}T{}", time.strftime("%H:%M")),
            None => date.to_string(),
        });
        // The fields show the time as it was chosen, so it stays in the zone it was chosen in.
        let kept = self.item.due.as_ref();
        let kept = kept.and_then(|due| due.time_zone.clone());
        let timed = date.is_some() && time.is_some();
        let changes = ItemUpdateInput {
            due_time_zone: timed.then(|| kept.or_else(|| self.zone(cx))).flatten(),
            // What repeats counts from its due date.
            repeat: (due.is_none() && self.item.repeat.is_some()).then_some(None),
            due: Some(due),
            ..self.changes()
        };
        self.update(changes, window, cx);
    }

    fn plan_day(&mut self, date: Option<Date>, window: &Window, cx: &mut Context<Self>) {
        let Some(date) = date else {
            let input = ItemUnscheduleInput {
                item: self.item.id.clone(),
                expected_version: Some(self.item.version),
            };
            return cx.call_in::<ItemUnschedule>(window, input, |this, answer, window, cx| {
                this.took(answer, None, window, cx);
            });
        };
        let (start, end) = self
            .block(cx)
            .map(|(start, end)| (start.time(), end.time()))
            .unwrap_or((Time::constant(9, 0, 0, 0), Time::constant(10, 0, 0, 0)));
        self.plan(date.to_datetime(start), date.to_datetime(end), window, cx);
    }
    fn plan(&mut self, start: DateTime, end: DateTime, window: &Window, cx: &mut Context<Self>) {
        let end = if end > start {
            end
        } else {
            start
                .checked_add(SignedDuration::from_hours(1))
                .unwrap_or(end)
        };
        let input = ItemScheduleInput {
            item: self.item.id.clone(),
            expected_version: Some(self.item.version),
            start: start.strftime("%Y-%m-%dT%H:%M").to_string(),
            end: end.strftime("%Y-%m-%dT%H:%M").to_string(),
            time_zone: self.zone(cx),
            only_if_free: None,
        };
        cx.call_in::<ItemSchedule>(window, input, |this, answer, window, cx| {
            this.took(answer, None, window, cx);
        });
    }

    fn add_step(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.step.read(cx).value().trim().to_owned();
        if title.is_empty() {
            return;
        }
        self.step
            .update(cx, |field, cx| field.set_value("", window, cx));
        let input = ItemCreateInput {
            title,
            parent: Some(self.item.id.clone()),
            ..Default::default()
        };
        cx.call_in::<ItemCreate>(window, input, |this, answer, window, cx| {
            match answer {
                Ok(step) => this.steps.push(step),
                Err(error) => toast_problem(&error, window, cx),
            }
            cx.emit(Changed::Saved);
        });
    }

    fn ask_assign(&mut self, to: Someone, window: &mut Window, cx: &mut Context<Self>) {
        self.assignee
            .update(cx, |field, cx| field.clear(window, cx));
        let this = cx.entity();
        confirm(
            cx.text_with("todos.assignTo", &[("name", (&to.name).into())]),
            cx.text("todos.assignLead"),
            cx.text("todos.assignAction"),
            false,
            move |window, cx| {
                this.update(cx, |this, cx| {
                    let input = ItemAssignInput {
                        item: this.item.id.clone(),
                        to: to.id.clone(),
                    };
                    cx.call_in::<ItemAssign>(window, input, |this, answer, window, cx| {
                        this.took(answer, Some("todos.assigned"), window, cx);
                    });
                });
            },
            window,
            cx,
        );
    }

    fn ask_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity();
        confirm(
            cx.text("todos.deleteTask"),
            cx.text("todos.deleteLead"),
            cx.text("todos.delete"),
            true,
            move |window, cx| {
                this.update(cx, |this, cx| {
                    let input = ItemDeleteInput {
                        item: this.item.id.clone(),
                    };
                    cx.call_in::<ItemDelete>(window, input, |_, answer, window, cx| {
                        match answer {
                            Ok(_) => {
                                toast(cx.text("todos.deleted"), window, cx);
                                cx.emit(Changed::Closed);
                            }
                            Err(error) => toast_problem(&error, window, cx),
                        }
                        cx.emit(Changed::Saved);
                    });
                });
            },
            window,
            cx,
        );
    }

    /// The rules the page offers for a due date.
    fn repeats(date: Date) -> [(&'static str, String); 6] {
        let day = match date.weekday() {
            Weekday::Monday => "MO",
            Weekday::Tuesday => "TU",
            Weekday::Wednesday => "WE",
            Weekday::Thursday => "TH",
            Weekday::Friday => "FR",
            Weekday::Saturday => "SA",
            Weekday::Sunday => "SU",
        };
        let nth = (date.day() + 6) / 7;
        let nth = if nth > 4 { -1 } else { nth };
        [
            ("daily", "FREQ=DAILY".into()),
            ("weekly", format!("FREQ=WEEKLY;BYDAY={day}")),
            ("monthly", format!("FREQ=MONTHLY;BYDAY={nth}{day}")),
            ("monthDate", "FREQ=MONTHLY".into()),
            ("yearly", "FREQ=YEARLY".into()),
            ("weekdays", "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR".into()),
        ]
    }

    /// Where the to-do came from, as the page opens it.
    fn source(&self) -> Option<(&'static str, &'static str, Option<Route>)> {
        let source = self.item.source.as_ref()?;
        let id = source.id.as_deref().filter(|_| source.available);
        let anchor = |name: &str| {
            source
                .anchor
                .as_ref()
                .and_then(|anchor| anchor[name].as_str())
        };
        let (icon, name) = match source.r#type.as_str() {
            "chat.conversation" => ("chat", "todos.source.chat"),
            "mail.mailbox" => ("mail", "todos.source.mail"),
            "minutes.summary" => ("videocam", "todos.source.minutes"),
            _ => ("description", "todos.source.file"),
        };
        let route = id.and_then(|id| match source.r#type.as_str() {
            "chat.conversation" => {
                let mut route = Route::of(["chat", "c", id]);
                if let Some(thread) = anchor("thread") {
                    route.path.extend(["t".to_owned(), thread.to_owned()]);
                }
                if let Some(message) = anchor("id") {
                    route.path.extend(["m".to_owned(), message.to_owned()]);
                }
                Some(route)
            }
            "mail.mailbox" => Some(match anchor("id") {
                Some(message) => Route::of(["mail", "message", message]).with("mailbox", id),
                None => Route::of(["mail", id, "inbox"]),
            }),
            "minutes.summary" => Some(Route::of([
                "meet",
                "minutes",
                id,
                anchor("id").unwrap_or(""),
            ])),
            "files.file" => Some(match anchor("id") {
                Some(at) => Route::of(["file", id]).with("anchor", at),
                None => Route::of(["file", id]),
            }),
            _ => None,
        });
        Some((icon, name, route))
    }

    fn unfollow(&mut self, window: &Window, cx: &mut Context<Self>) {
        let input = ItemFollowInput {
            item: self.item.id.clone(),
            following: false,
            message: None,
        };
        cx.call_in::<ItemFollow>(window, input, |this, answer, window, cx| {
            this.took(answer, None, window, cx);
        });
    }
}
