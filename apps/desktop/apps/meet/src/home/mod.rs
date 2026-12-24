//! The meetings of a day, or all of them, with a way into each: a code, a new meeting, a click.

pub mod calls;
pub mod code;
pub mod list;
pub mod new;
pub mod notes;
mod week;

use crate::{
    call::At,
    join::join,
    meeting::Detail,
    page::{
        Go,
        meetings::{Meetings, start_of},
        names::Names,
        parts::is_narrow,
    },
};
use code::code_of;
use gpui::{
    App, AppContext, Context, Div, Entity, EventEmitter, FocusHandle, FontWeight, IntoElement,
    KeyDownEvent, Render, ScrollHandle, SharedString, Subscription, Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable,
    button::ButtonVariants,
    input::{InputEvent, InputState},
    menu::DropdownMenu,
};
use jiff::{ToSpan, civil::Date};
use ows_api::meet::{MeetingGet, MeetingGetInput, meeting_get::Meeting};
use ows_ui::{
    CallError, Calls, Named, Paints, Route, When, Words, Workspace,
    look::hsla,
    open,
    palette::AVATARS,
    parts::{banner, column, glyph, heading, main_head, menu_item, row, small_button, small_input},
    pieces::{app_color, finder, open_card, soft_tile},
};

pub struct Home {
    meetings: Entity<Meetings>,
    names: Entity<Names>,
    code: Entity<InputState>,
    search: Entity<InputState>,
    /// The day whose meetings are listed.
    day: Date,
    /// Whether all meetings are listed, and not a day's.
    all: bool,
    trouble: Option<SharedString>,
    open: Option<(String, Entity<Detail>, Subscription)>,
    /// A meeting that was opened by its id, until the list tells its day.
    sought: Option<String>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    _subscriptions: Vec<Subscription>,
}
impl EventEmitter<Go> for Home {}

impl Home {
    pub fn new(
        meetings: Entity<Meetings>,
        names: Entity<Names>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (codes, words) = (
            cx.text("meet.home.codePlaceholder"),
            cx.text("meet.home.search"),
        );
        let code = cx.new(|cx| InputState::new(window, cx).placeholder(codes));
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(words));
        let subscriptions = vec![
            cx.observe(&meetings, |this, _, cx| this.turn_to_sought(cx)),
            cx.observe(&names, |_, _, cx| cx.notify()),
            cx.subscribe_in(&code, window, |this, _, event, window, cx| match event {
                InputEvent::PressEnter { .. } => this.enter(window, cx),
                InputEvent::Change => {
                    this.trouble = None;
                    cx.notify();
                }
                _ => {}
            }),
            cx.observe(&names, |_, _, cx| cx.notify()),
            cx.subscribe(&search, |_, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        Self {
            meetings,
            names,
            code,
            search,
            day: cx.clock().now().date(),
            all: false,
            trouble: None,
            open: None,
            sought: None,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    /// Whether calls are on in the organization. Without them a meeting can be planned, and not begun.
    pub(crate) fn calls_on(cx: &gpui::App) -> bool {
        Workspace::of(cx).has("rtc")
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
    }

    /// The keys of the list: up and down go through the meetings, left and right through the days, Escape puts away
    /// what is open.
    fn press(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let step = match event.keystroke.key.as_str() {
            "up" => -1,
            "down" => 1,
            "escape" if self.open.is_some() => {
                self.open = None;
                self.focus(window, cx);
                cx.stop_propagation();
                return cx.notify();
            }
            // Within a field these move the cursor.
            "left" if !self.all && self.focus.is_focused(window) => {
                return self.look_at_day(self.day - 1.day(), cx);
            }
            "right" if !self.all && self.focus.is_focused(window) => {
                return self.look_at_day(self.day + 1.day(), cx);
            }
            _ => return,
        };
        cx.stop_propagation();
        let listed = self.listed(cx);
        let open = self.open.as_ref().map(|(open, ..)| open.clone());
        let at = open.and_then(|open| listed.iter().position(|meeting| meeting.id == open));
        let next = match at {
            Some(at) => at.saturating_add_signed(step),
            None if step > 0 => 0,
            None => listed.len().saturating_sub(1),
        };
        if let Some(meeting) = listed.get(next) {
            self.look_at(meeting.id.clone(), window, cx);
            self.scroll.scroll_to_item(next);
        }
    }

    pub fn list_all(&mut self, all: bool, cx: &mut Context<Self>) {
        self.all = all;
        cx.notify();
    }

    fn look_at_day(&mut self, day: Date, cx: &mut Context<Self>) {
        self.day = day;
        self.open = None;
        self.sought = None;
        cx.notify();
    }

    /// Opens the details of a meeting, on its own day.
    pub fn show(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.look_at(id.to_owned(), window, cx);
        self.sought = Some(id.to_owned());
        self.turn_to_sought(cx);
    }

    /// Lists the day of the meeting that was opened by its id, as soon as the list has it.
    fn turn_to_sought(&mut self, cx: &mut Context<Self>) {
        let mut meetings = self.meetings.read(cx).list().iter();
        let found = meetings.find(|meeting| self.sought.as_ref() == Some(&meeting.id));
        if let Some(meeting) = found {
            let clock = cx.clock();
            // One without a time is listed today.
            self.day = start_of(meeting)
                .map_or(clock.now(), |start| clock.at(start))
                .date();
            self.sought = None;
        }
        cx.notify();
    }

    fn look_at(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        self.sought = None;
        if self.open.as_ref().is_some_and(|(open, ..)| *open == id) {
            return;
        }
        let (named, names) = (id.clone(), self.names.clone());
        let detail = cx.new(|cx| Detail::new(named, names, window, cx));
        let heard = cx.subscribe(&detail, |this, _, go: &Go, cx| match go {
            Go::Back => {
                this.open = None;
                cx.notify();
            }
            go => cx.emit(go.clone()),
        });
        self.open = Some((id, detail, heard));
        cx.notify();
    }

    /// Joins by what was typed.
    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.code.read(cx).value().to_string();
        if typed.trim().is_empty() || !Self::calls_on(cx) {
            return;
        }
        let Some(code) = code_of(&typed) else {
            self.trouble = Some(cx.text("meet.home.badCode"));
            return cx.notify();
        };
        // Whether there is such a meeting is said here, and not first in the call.
        let input = MeetingGetInput {
            code: Some(code.clone()),
            ..Default::default()
        };
        cx.call_in::<MeetingGet>(
            window,
            input,
            move |this, answer, window, cx| match answer {
                Ok(_) => {
                    this.code
                        .update(cx, |input, cx| input.set_value("", window, cx));
                    join(&At::Meeting(code), window, cx);
                }
                Err(error) => {
                    this.trouble = Some(no_such(&error, cx));
                    cx.notify();
                }
            },
        );
    }

    /// Follows a link that names a meeting by its code where there are no calls to go into: its details are shown. An
    /// address that is no code at all is told here too.
    pub fn follow_code(&mut self, named: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(code) = code_of(named) else {
            self.open = None;
            self.trouble = Some(cx.text("meet.home.badCode"));
            return cx.notify();
        };
        let input = MeetingGetInput {
            code: Some(code),
            ..Default::default()
        };
        cx.call_in::<MeetingGet>(window, input, |this, answer, window, cx| match answer {
            Ok(answer) => {
                if let Some(start) = start_of(&answer.meeting) {
                    this.day = cx.clock().at(start).date();
                }
                this.look_at(answer.meeting.id, window, cx);
            }
            Err(error) => {
                this.open = None;
                this.trouble = Some(no_such(&error, cx));
                cx.notify();
            }
        });
    }

    pub fn tell_no_such_code(&mut self, cx: &mut Context<Self>) {
        self.open = None;
        self.trouble = Some(cx.text("meet.home.noSuchCode"));
        cx.notify();
    }

    fn draw_new(&self, cx: &mut Context<Self>) -> Div {
        let this = cx.entity();
        let schedules = Workspace::of(cx).has("calendar");
        let begins = Self::calls_on(cx);
        div().relative().named("new-meeting").child(
            small_button("new-meeting")
                .primary()
                .icon(glyph("add").size(px(16.)))
                .label(cx.text("meet.home.newMeeting"))
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, cx| {
                    let (later, now) = (this.clone(), this.clone());
                    menu.item(
                        menu_item("for-later", "link", cx.text("meet.home.forLater")).on_click(
                            move |_, window, cx| {
                                later.update(cx, |this, cx| this.make_link(window, cx));
                            },
                        ),
                    )
                    .item(
                        menu_item("instant", "videocam", cx.text("meet.home.instant"))
                            .disabled(!begins)
                            .on_click(move |_, window, cx| {
                                now.update(cx, |this, cx| this.start_now(window, cx));
                            }),
                    )
                    .item(
                        menu_item("schedule", "calendar_add_on", cx.text("meet.home.schedule"))
                            .disabled(!schedules)
                            .on_click(|_, window, cx| {
                                open(
                                    Route::of(["calendar"]).with("create", "meeting"),
                                    window,
                                    cx,
                                );
                            }),
                    )
                }),
        )
    }

    /// The ways into a meeting of one's own, over the day: the same as in the menu, without opening it.
    fn draw_ways(&self, cx: &mut Context<Self>) -> Div {
        let way = |name: &'static str, icon: &str, color, label: &str, on: bool, cx: &App| {
            open_card(name, cx)
                .flex_1()
                .min_w_0()
                .child(
                    row()
                        .gap(px(12.))
                        .p(px(12.))
                        .child(soft_tile(icon, color, 36., cx))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(ows_ui::cut::cut(cx.text(label))),
                        ),
                )
                .when(!on, |card| card.opacity(0.5).cursor_default())
        };
        let (begins, plans) = (Self::calls_on(cx), Workspace::of(cx).has("calendar"));
        let [blue, _, _, orange, ..] = AVATARS;
        let teal = app_color("meet");
        row()
            .flex_none()
            .gap(px(12.))
            .px(px(16.))
            .pt(px(16.))
            .pb(px(8.))
            .child(
                way("way-now", "videocam", teal, "meet.home.instant", begins, cx)
                    .when(begins, |card| {
                        card.on_click(cx.listener(|this, _, window, cx| this.start_now(window, cx)))
                    })
                    .named("way now"),
            )
            .child(
                way(
                    "way-planned",
                    "calendar_add_on",
                    hsla(orange),
                    "meet.home.schedule",
                    plans,
                    cx,
                )
                .when(plans, |card| {
                    card.on_click(|_, window, cx| {
                        open(
                            Route::of(["calendar"]).with("create", "meeting"),
                            window,
                            cx,
                        );
                    })
                })
                .named("way planned"),
            )
            .child(
                way(
                    "way-later",
                    "link",
                    hsla(blue),
                    "meet.home.forLater",
                    true,
                    cx,
                )
                .on_click(cx.listener(|this, _, window, cx| this.make_link(window, cx)))
                .named("way later"),
            )
    }

    /// `tight` says that there is no room for the weekday, which the week under it says as well.
    fn draw_head(&self, tight: bool, cx: &mut Context<Self>) -> Div {
        let empty = self.code.read(cx).value().trim().is_empty();
        let title = if self.all {
            cx.text("meet.home.all")
        } else if tight {
            cx.clock().date_of(self.day).into()
        } else {
            cx.clock().day_of(self.day).into()
        };
        main_head(cx)
            .child(div().flex_1().min_w_0().child(heading(title)))
            .child(
                div()
                    .relative()
                    .w(px(if tight { 150. } else { 220. }))
                    .child(small_input(&self.code, cx))
                    .named("code"),
            )
            .child(
                small_button("join-code")
                    .label(cx.text("meet.home.join"))
                    .disabled(empty || !Self::calls_on(cx))
                    .on_click(cx.listener(|this, _, window, cx| this.enter(window, cx)))
                    .named("join-code"),
            )
            .child(self.draw_new(cx))
    }

    /// The meetings that are listed, in their order.
    fn listed(&self, cx: &gpui::App) -> Vec<Meeting> {
        let all = self.meetings.read(cx).list();
        if self.all {
            let words = self.search.read(cx).value().trim().to_lowercase();
            return list::found(all, &words);
        }
        list::of_day(all, self.day, cx.clock())
    }
}

/// Why a code leads nowhere.
fn no_such(error: &CallError, cx: &App) -> SharedString {
    match error {
        CallError::Refused(refused) if refused.code == "not_found" => {
            cx.text("meet.home.noSuchCode")
        }
        error => cx.problem(error),
    }
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let off = (!Self::calls_on(cx)).then(|| banner("info", cx.text("meet.home.callsOff"), cx));
        let paint = cx.paint();
        let trouble = self.trouble.clone().map(|trouble| {
            row()
                .relative()
                .px(px(16.))
                .py(px(8.))
                .bg(paint.error_container)
                .text_color(paint.on_error_container)
                .child(div().flex_1().min_w_0().child(trouble))
                .named("trouble")
        });
        let over = if self.all {
            row()
                .flex_none()
                .h(px(44.))
                .px(px(16.))
                .border_b_1()
                .border_color(paint.divider_soft)
                .child(
                    div()
                        .relative()
                        .child(finder(&self.search, cx).w(px(320.)))
                        .named("search"),
                )
        } else {
            self.draw_week(cx)
        };
        // In a narrow window a meeting's details stand in place of the list, and closing them leads back to it.
        let (details, narrow) = (self.open.is_some(), is_narrow(window));
        let ways = (!self.all && !details && !narrow).then(|| self.draw_ways(cx));
        let list = (!details || !narrow).then(|| {
            column()
                .flex_1()
                .min_w_0()
                .child(self.draw_head(details || narrow, cx))
                .children(off)
                .children(trouble)
                .children(ways)
                .child(over)
                .child(div().flex_1().min_h_0().child(self.draw_list(cx)))
        });
        row()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::press))
            .items_stretch()
            .size_full()
            .children(list)
            .children(self.open.as_ref().map(|(_, detail, _)| detail.clone()))
    }
}
