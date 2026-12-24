//! Calls without a meeting: people to call, one or several, and the calls there were.

use crate::{
    call::At,
    join::join,
    page::{Go, Session, names::Names, parts::section},
    phone::Place,
};
use gpui::{
    AnyElement, AppContext, Context, Div, Entity, EventEmitter, FontWeight, IntoElement,
    ParentElement, Render, SharedString, Styled, Subscription, Window, div, prelude::*, px,
};
use gpui_component::{Disableable, button::ButtonVariants, scroll::ScrollableElement};
use ows_api::{
    meet::{CallStart, CallStartInput},
    rtc::{CallList, CallListInput, call_list::Call},
};
use ows_ui::{
    Calls as _, Loaded, Named, Paints, When, Words, Workspace,
    parts::{
        button, chip, column, empty, failed, glyph, heading, main_head, quiet, row, small_button,
        symbol, toast_problem, waiting_rows,
    },
    people::person,
    pick::People,
    pieces::{app_color, list_head, list_row, soft_tile},
    when::length,
};

/// How many calls the history shows.
const RECENT: i64 = 50;

pub struct Calls {
    names: Entity<Names>,
    people: Entity<People>,
    recent: Loaded<Vec<Call>>,
    phone: Entity<Place>,
    /// Whether the person has a number of the telephone.
    telephone: bool,
    /// What stood in the field for people when it was last looked at.
    typed: String,
    calling: bool,
    _subscriptions: Vec<Subscription>,
}
impl EventEmitter<Go> for Calls {}

impl Calls {
    pub fn new(names: Entity<Names>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.text("meet.calls.search");
        let me = Workspace::of(cx).me.user.id.clone();
        let people = cx.new(|cx| People::new(search, window, cx).without([me]));
        let phone = cx.new(|cx| Place::new(names.clone(), window, cx));
        let subscriptions = vec![
            cx.observe_in(&people, window, |this, people, window, cx| {
                // What is typed there may be a number.
                let typed = people.read(cx).typed(cx);
                if this.typed != typed {
                    this.typed.clone_from(&typed);
                    this.phone
                        .update(cx, |phone, cx| phone.typed(&typed, window, cx));
                }
                cx.notify();
            }),
            cx.observe_in(&phone, window, |this, phone, window, cx| {
                let on = phone.read(cx).is_on(cx);
                if this.telephone != on {
                    this.telephone = on;
                    let says = if on {
                        cx.text("meet.phone.search")
                    } else {
                        cx.text("meet.calls.search")
                    };
                    this.people
                        .update(cx, |people, cx| people.say(says, window, cx));
                }
                cx.notify();
            }),
            cx.observe(&names, |_, _, cx| cx.notify()),
            cx.follow(&["rtc.call."], Self::read),
        ];
        let mut this = Self {
            names,
            people,
            recent: Loaded::Waiting,
            phone,
            telephone: false,
            typed: String::new(),
            calling: false,
            _subscriptions: subscriptions,
        };
        this.read(cx);
        this
    }

    /// The person came here, perhaps with a number from another app.
    pub fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = ows_ui::telephone::wanted(cx);
        self.phone.update(cx, |phone, cx| {
            phone.look(cx);
            if let Some(number) = wanted {
                phone.put(&number, None, window, cx);
            }
        });
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let input = CallListInput {
            limit: Some(RECENT),
        };
        cx.read::<CallList>("", input, |this, answer, cx| {
            // The calls of meetings are with their meetings.
            let own = |call: &Call| call.origin.r#type == concat!("meet", ".call");
            this.recent.take(answer.map(|answer| {
                let calls = answer.calls.into_iter();
                calls.filter(own).collect()
            }));
            let callers = this.recent.ready().into_iter().flatten();
            let callers: Vec<_> = callers.map(|call| call.created_by.clone()).collect();
            this.names.update(cx, |names, cx| names.want(callers, cx));
        });
    }

    fn call(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let users = self.people.read(cx).ids();
        if users.is_empty() || self.calling {
            return;
        }
        self.calling = true;
        cx.call_in::<CallStart>(
            window,
            CallStartInput { users },
            |this, answer, window, cx| {
                this.calling = false;
                match answer {
                    Ok(answer) => {
                        this.people
                            .update(cx, |people, cx| people.clear(window, cx));
                        let id = answer.call.id;
                        join(&At::Call(id), window, cx);
                        this.read(cx);
                    }
                    Err(error) => toast_problem(&error, window, cx),
                }
            },
        );
    }

    fn draw_row(&self, call: &Call, cx: &mut Context<Self>) -> AnyElement {
        let paint = cx.paint();
        let mine = call.created_by == Workspace::of(cx).me.user.id;
        let label = if mine {
            cx.text("meet.calls.outgoing")
        } else {
            let name = self.names.read(cx).name(&call.created_by, cx);
            cx.text_with("meet.calls.incoming", &[("name", name.to_string().into())])
        };
        let live = !matches!(call.state.as_str(), "ended" | "failed");
        let started = call.started_at.unwrap_or(call.created_at);
        let lasted = call
            .ended_at
            .filter(|_| call.started_at.is_some())
            .map(|ended| length((ended - started) / 1000));
        let state = if live {
            chip(
                cx.text("meet.calls.state.live"),
                paint.error_container,
                paint.on_error_container,
            )
            .into_any_element()
        } else {
            quiet(cx.text("meet.calls.state.ended"), cx).into_any_element()
        };
        let session = Session {
            call: call.id.clone(),
            meeting: None,
            started,
            ended: call.ended_at,
            left: None,
        };
        let at = At::Call(call.id.clone());
        let joins = live.then(|| {
            small_button("join-call")
                .primary()
                .label(cx.text("meet.home.join"))
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    join(&at, window, cx);
                })
                .named(format!("join call {}", call.id))
        });
        let caller = &call.created_by;
        let known = self.names.read(cx);
        let picture = known.member(caller).and_then(|it| it.picture.clone());
        let way = if mine {
            "arrow_upward"
        } else {
            "arrow_downward"
        };
        list_row(SharedString::from(call.id.clone()), cx)
            .aria_label(label.clone())
            .h(px(56.))
            .child(person(caller, known.name(caller, cx), picture, 32., cx))
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(ows_ui::cut::cut(label)),
                    )
                    .child(
                        row()
                            .gap(px(4.))
                            .child(symbol(way).size(px(16.)).text_color(if live {
                                paint.error
                            } else {
                                paint.on_surface_variant
                            }))
                            .child(quiet(cx.long(started), cx)),
                    ),
            )
            .children(lasted.map(|lasted| quiet(lasted, cx)))
            .child(state)
            .children(joins)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(Go::Held(session.clone()))))
            .named(format!("call {}", call.id))
            .into_any_element()
    }

    fn draw_recent(&self, cx: &mut Context<Self>) -> AnyElement {
        match &self.recent {
            Loaded::Waiting => waiting_rows(5).into_any_element(),
            Loaded::Failed(error) => {
                failed(error, cx.listener(|this, _, _, cx| this.read(cx)), cx).into_any_element()
            }
            Loaded::Ready(calls) => {
                let mut rows: Vec<_> = calls
                    .iter()
                    .map(|call| (call.created_at, self.draw_row(call, cx)))
                    .collect();
                // Calls to a telephone stand among the others, by their time.
                let records = self.phone.read(cx).records().to_vec();
                self.phone.update(cx, |phone, cx| {
                    let drawn = records.iter();
                    rows.extend(drawn.map(|it| (it.call.at, phone.draw_record(it, cx))));
                });
                rows.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
                if rows.is_empty() {
                    let title = cx.text("meet.calls.noHistory");
                    return empty("call", title, None, cx).into_any_element();
                }
                column()
                    .size_full()
                    .overflow_y_scrollbar()
                    .pb(px(16.))
                    .children(rows.into_iter().map(|(_, row)| row))
                    .into_any_element()
            }
        }
    }

    /// The field for people, what begins a call with them, and what the telephone adds.
    fn draw_field(&self, cx: &mut Context<Self>) -> Div {
        let chosen = self.people.read(cx).chosen().len();
        let label = if chosen > 1 {
            cx.text_with("meet.calls.callGroup", &[("count", chosen.into())])
        } else {
            cx.text("meet.calls.call")
        };
        let on = super::Home::calls_on(cx);
        let keypad = (self.telephone && chosen == 0)
            .then(|| self.phone.update(cx, |phone, cx| phone.draw_toggle(cx)));
        // Who has a number types it, or opens the keys. People are called once somebody is chosen.
        let call = (!self.telephone || chosen > 0).then(|| {
            button("call")
                .primary()
                .icon(glyph("call").size(px(18.)))
                .label(label)
                .loading(self.calling)
                .disabled(chosen == 0 || !on)
                .on_click(cx.listener(|this, _, window, cx| this.call(window, cx)))
                .named("call")
        });
        let under = self.telephone.then(|| {
            self.phone
                .update(cx, |phone, cx| phone.draw_under(chosen > 0, cx))
        });
        let extension = self.draw_extension(cx);
        // A number can only be dialed once nobody is chosen.
        let clear = (self.telephone && chosen > 0).then(|| {
            let button = button("clear-people")
                .label(cx.text("meet.phone.clear"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.people
                        .update(cx, |people, cx| people.clear(window, cx));
                    cx.notify();
                }));
            row().child(button.named("clear-people"))
        });
        column()
            .flex_none()
            .gap(px(12.))
            .p(px(16.))
            .child(
                row()
                    .gap(px(12.))
                    .child(soft_tile("call", app_color("meet"), 40., cx))
                    .child(
                        column()
                            .min_w_0()
                            .child(section(cx.text("meet.calls.heroTitle")))
                            .child(quiet(cx.text("meet.calls.heroSubtitle"), cx)),
                    ),
            )
            .child(
                row()
                    .items_start()
                    .gap(px(8.))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .child(self.people.clone())
                            .named("people"),
                    )
                    .children(keypad)
                    .children(extension)
                    .children(call),
            )
            .children(clear)
            .children(under)
    }

    /// One person can be called on their extension as well.
    fn draw_extension(&self, cx: &mut Context<Self>) -> Option<Div> {
        let [one] = self.people.read(cx).chosen() else {
            return None;
        };
        let number = self.phone.read(cx).extension(&one.id, cx)?;
        let text = cx.text_with("meet.phone.extension", &[("number", number.clone().into())]);
        let button = button("extension").label(text);
        let button = button.on_click(cx.listener(move |this, _, window, cx| {
            this.people
                .update(cx, |people, cx| people.clear(window, cx));
            this.phone
                .update(cx, |phone, cx| phone.put(&number, None, window, cx));
        }));
        Some(div().relative().child(button.named("extension")))
    }
}

impl Render for Calls {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let place = column()
            .size_full()
            .child(main_head(cx).child(heading(cx.text("meet.home.calls"))));
        if self.phone.read(cx).takes_all(cx) {
            return place.child(div().flex_1().min_h_0().child(self.phone.clone()));
        }
        place
            .child(self.draw_field(cx))
            .child(list_head(cx).child(cx.text("meet.calls.history")))
            .child(div().flex_1().min_h_0().child(self.draw_recent(cx)))
    }
}
