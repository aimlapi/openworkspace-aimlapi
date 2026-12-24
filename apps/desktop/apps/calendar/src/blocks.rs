//! What stands on a day: an event, the planned hours of a to-do, and what is due. The grid of the hours and the row
//! above it draw them alike.

use crate::{
    Calendar, Thing,
    drag::Held,
    layout::Block,
    model::{color, title_of},
    tones::{Tone, full, todo_color, tone},
};
use gpui::{
    ClickEvent, Context, Div, FontWeight, MouseButton, MouseDownEvent, Role, SharedString,
    Stateful, div, pattern_slash, prelude::*, px,
};
use jiff::Timestamp;
use ows_api::calendar::event_list::Occurrence;
use ows_ui::{
    Named, Paints, When, Words,
    look::over,
    parts::{column, row, symbol},
};

/// How wide the bar of the full color is, at the left of what is drawn in a tint of it.
const EDGE: f32 = 3.;

/// How an answer to an invitation shows on an event.
#[derive(Clone, Copy, PartialEq)]
enum Answered {
    /// The person's own, or taken.
    Yes,
    Maybe,
    /// Nothing was answered yet.
    Open,
    No,
}
impl Answered {
    fn of(it: &Occurrence) -> Self {
        match it.response.as_deref() {
            Some("tentative") => Self::Maybe,
            Some("declined") if it.invited == Some(true) => Self::No,
            None if it.invited == Some(true) => Self::Open,
            _ => Self::Yes,
        }
    }
}

impl Calendar {
    pub(crate) fn draw_bar(&self, at: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let one = &self.all()[at];
        let title = title_of(&one.it, cx);
        let answered = Answered::of(&one.it);
        let bar = self.pressable(at, cx);
        self.in_tone(at, bar, cx)
            .h_full()
            .w_full()
            .pl(px(6.))
            .pr(px(6.))
            .gap(px(4.))
            .text_size(px(12.))
            .line_height(px(16.))
            .when(one.it.meeting == Some(true), |bar| {
                bar.child(symbol("videocam").size(px(14.)).flex_none())
            })
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .when(answered == Answered::No, |title| title.line_through())
                    .child(ows_ui::cut::cut(title)),
            )
            // Else the day under it would begin something new.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
    }

    /// The tone of an event: what is over stands back.
    fn tone_of(&self, at: usize, cx: &Context<Self>) -> Tone {
        let one = &self.all()[at];
        tone(color(&one.it.color), one.placed.end < Timestamp::now(), cx)
    }
    /// An event in its tone. One that waits for an answer or was declined is an outline alone, and one that was
    /// answered with "maybe" is hatched.
    fn in_tone(&self, at: usize, event: Stateful<Div>, cx: &Context<Self>) -> Stateful<Div> {
        let paint = cx.paint();
        let it = &self.all()[at].it;
        let marked = self.marked.as_ref() == Some(&it.id);
        let answered = Answered::of(it);
        // The card stands beside its event, which shows whose it is.
        let open = self.is_open(&it.id, cx);
        let tone = if open {
            full(color(&it.color))
        } else {
            self.tone_of(at, cx)
        };
        let hollow = !open && matches!(answered, Answered::Open | Answered::No);
        event
            .rounded(px(4.))
            .when(!marked, |event| {
                event
                    .when(hollow, |event| event.border_1())
                    .border_l(px(EDGE))
                    .border_color(tone.bar)
            })
            .map(|event| match answered {
                _ if open => event.bg(tone.ground).text_color(tone.ink),
                Answered::Open => event.bg(paint.surface).text_color(paint.on_surface),
                Answered::No => event.bg(paint.surface).text_color(paint.on_surface_variant),
                _ => event.bg(tone.ground).text_color(tone.ink),
            })
            .when(!hollow && !open, |event| {
                event.hover(|event| event.bg(over(tone.bar, 0.1, tone.ground)))
            })
            .when(answered == Answered::Maybe && !open, |event| {
                let hatch = pattern_slash(tone.bar.opacity(0.22), 3., 5.);
                event.child(div().absolute().inset_0().bg(hatch))
            })
    }

    /// What every event is, however it is drawn: a button that opens it.
    pub(crate) fn pressable(&self, at: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let one = &self.all()[at];
        let id = one.it.id.clone();
        let marked = self.marked.as_ref() == Some(&id);
        let title = title_of(&one.it, cx);
        let when = crate::model::when_text(&one.placed, cx.clock());
        let ring = cx.paint().primary;
        row()
            .id(SharedString::from(format!("event {id}")))
            .role(Role::Button)
            .aria_label(SharedString::from(format!("{title}, {when}")))
            .tab_index(0)
            .relative()
            .cursor_pointer()
            .overflow_hidden()
            .focus_visible(|one| one.border_2().border_color(ring))
            .when(marked, |one| one.border_2().border_color(ring))
            .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                if !std::mem::take(&mut this.dragged) {
                    this.look_at(&id, event.position(), window, cx);
                }
            }))
            .named(format!("event {title}"))
    }

    pub(crate) fn draw_event(
        &self,
        at: usize,
        block: &Block,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let one = &self.all()[at];
        let long = block.bottom - block.top;
        let short = long < 45;
        let title = title_of(&one.it, cx);
        let clock = cx.clock();
        let start = clock.at(one.placed.start.as_millisecond());
        let end = clock.at(one.placed.end.as_millisecond());
        let when = if short {
            clock.time_of(&start)
        } else {
            clock.times(start.time(), end.time())
        };
        let held = Held::Event(one.it.id.clone());
        let gone = self.is_held(&held);
        // Moving one of a series asks which of them is meant: that is the form's.
        let may_move = one.it.can_edit && !one.it.recurring;
        let answered = Answered::of(&one.it);
        let titled = row()
            .items_start()
            .gap(px(4.))
            .min_w_0()
            .when(one.it.meeting == Some(true), |title| {
                let icon = symbol("videocam").size(px(14.)).flex_none();
                title.child(icon.mt(px(1.)))
            })
            .child(
                div()
                    .min_w_0()
                    .font_weight(FontWeight::MEDIUM)
                    .map(|title| match long {
                        ..75 => title.truncate(),
                        75..105 => title.line_clamp(2),
                        _ => title.line_clamp(3),
                    })
                    .when(answered == Answered::No, |title| title.line_through())
                    .child(title),
            );
        let small = |text: SharedString| {
            div()
                .truncate()
                .text_size(px(11.))
                .child(ows_ui::cut::cut(text))
        };
        let body = if short {
            // One beside others has room for its title alone.
            let when = (block.columns == 1).then(|| small(when.into()).flex_none());
            row().min_w_0().gap(px(6.)).child(titled).children(when)
        } else {
            let place = one.it.location.clone().filter(|_| long >= 75);
            column()
                .min_w_0()
                .child(titled)
                .child(small(when.into()))
                .children(place.map(|place| small(place.into())))
        };
        let (moving, longer) = (held.clone(), held);
        let event = self.pressable(at, cx);
        self.in_tone(at, event, cx)
            .size_full()
            .px(px(6.))
            .map(|event| match long {
                // A quarter of an hour is lower than a line: the title stands in its middle all the same.
                ..30 => event.text_size(px(11.)).line_height(px(12.)),
                30..45 => event.text_size(px(12.)).line_height(px(16.)),
                _ => event
                    .items_start()
                    // Three quarters of an hour are as high as two lines.
                    .py(px(if long < 60 { 1. } else { 4. }))
                    .text_size(px(12.))
                    .line_height(px(16.)),
            })
            .when(gone, |event| event.opacity(0.4))
            .child(body)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if may_move {
                        this.press_thing(moving.clone(), false, event.position, cx);
                    }
                }),
            )
            .when(may_move && !block.continues, |event| {
                event.child(self.draw_edge(longer, cx))
            })
    }

    /// The lower edge of a block, which makes it longer.
    fn draw_edge(&self, held: Held, cx: &mut Context<Self>) -> Div {
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom_0()
            .h(px(7.))
            .cursor_ns_resize()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.press_thing(held.clone(), true, event.position, cx);
                }),
            )
    }

    /// The ring that says whether a to-do is done, and changes that.
    pub(crate) fn draw_ring(&self, at: usize, high: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let item = &self.todos[at];
        let done = item.state == "done";
        let tone = tone(todo_color(), done, cx);
        let id = item.id.clone();
        row()
            .id("ring")
            .role(Role::CheckBox)
            .aria_label(cx.text_with(
                if done {
                    "calendar.tasks.markUncompletedNamed"
                } else {
                    "calendar.tasks.markCompletedNamed"
                },
                &[("title", (&item.title).into())],
            ))
            .relative()
            .flex_none()
            .justify_center()
            .size(px(14.))
            .when(high, |ring| ring.mt(px(1.)))
            .rounded_full()
            .border_1()
            .border_color(tone.ink)
            .when(done, |ring| {
                let mark = symbol("check").size(px(10.));
                ring.bg(tone.ink).child(mark.text_color(tone.ground))
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.finish(&id, window, cx);
            }))
            .named(format!("ring {}", item.title))
    }
    /// What every planned to-do is, however it is drawn: a button that opens it.
    pub(crate) fn pressable_plan(&self, at: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let item = &self.todos[at];
        let id = item.id.clone();
        row()
            .id(SharedString::from(format!("plan {id}")))
            .role(Role::Button)
            .aria_label(SharedString::from(item.title.clone()))
            .tab_index(0)
            .relative()
            .size_full()
            .overflow_hidden()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                if !std::mem::take(&mut this.dragged) {
                    this.open_todo(&id, window, cx);
                }
            }))
            .named(format!("plan {}", item.title))
    }

    /// The hours a to-do is planned for: a ring that finishes it, and its title. Without a block it is a bar.
    pub(crate) fn draw_plan(
        &self,
        at: usize,
        block: Option<&Block>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let item = &self.todos[at];
        let id = item.id.clone();
        let done = item.state == "done";
        let may_move = item.access != "read" && block.is_some();
        let high = block.map(|block| block.bottom - block.top);
        let long = high.is_some_and(|high| high >= 45);
        let tone = tone(todo_color(), done, cx);
        let when = self
            .drawn
            .things
            .iter()
            .position(|thing| *thing == Thing::Plan(at));
        let when = when.map(|at| {
            let clock = cx.clock();
            let time = |at: Timestamp| clock.at(at.as_millisecond()).time();
            let placed = &self.drawn.placed[at];
            clock.times(time(placed.start), time(placed.end))
        });
        let ring = self.draw_ring(at, long, cx);
        let held = Held::Plan(id.clone());
        let gone = self.is_held(&held);
        let (moving, longer) = (held.clone(), held.clone());
        self.pressable_plan(at, cx)
            .gap(px(6.))
            .px(px(6.))
            .when(long, |plan| plan.items_start().py(px(4.)))
            .rounded(px(4.))
            .bg(tone.ground)
            .text_color(tone.ink)
            .hover(|plan| plan.bg(over(tone.bar, 0.1, tone.ground)))
            .text_size(px(12.))
            .line_height(px(match high {
                Some(..30) => 12.,
                _ => 16.,
            }))
            .when(gone, |plan| plan.opacity(0.4))
            .child(ring)
            .child(
                column()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .when(done, |title| title.line_through())
                            .child(ows_ui::cut::cut(item.title.clone())),
                    )
                    .children(when.filter(|_| long).map(|when| {
                        div()
                            .truncate()
                            .text_size(px(11.))
                            .child(ows_ui::cut::cut(when))
                    })),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if may_move {
                        this.press_thing(moving.clone(), false, event.position, cx);
                    }
                }),
            )
            .when(may_move, |plan| {
                plan.child(self.draw_edge(longer, cx))
                    .on_key_down(cx.listener(move |this, event, window, cx| {
                        this.nudge(&held, event, window, cx);
                    }))
            })
    }

    /// What is due, on its day or at its time.
    pub(crate) fn draw_due(&self, at: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let paint = cx.paint();
        let item = &self.todos[at];
        let done = item.state == "done";
        let may_move = item.access != "read" && self.view.has_hours();
        let held = Held::Due(item.id.clone());
        let (moving, opened) = (held.clone(), item.id.clone());
        let (ground, ink) = if item.overdue && !done {
            (paint.error_container, paint.on_error_container)
        } else {
            (paint.surface_container, paint.on_surface_variant)
        };
        row()
            .id(SharedString::from(format!("due {}", item.id)))
            .role(Role::Button)
            .aria_label(SharedString::from(item.title.clone()))
            .tab_index(0)
            .relative()
            .size_full()
            .gap(px(4.))
            .px(px(6.))
            .rounded(px(4.))
            .overflow_hidden()
            .cursor_pointer()
            .bg(ground)
            .hover(|due| due.bg(over(paint.on_surface, 0.08, ground)))
            .text_size(px(12.))
            .line_height(px(16.))
            .child(
                div()
                    .flex_none()
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(ink)
                    .child(cx.text("calendar.tasks.dueWord")),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when(done, |title| title.line_through())
                    .child(ows_ui::cut::cut(item.title.clone())),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    if may_move {
                        this.press_thing(moving.clone(), false, event.position, cx);
                    }
                }),
            )
            .on_key_down(cx.listener(move |this, event, window, cx| {
                if may_move {
                    this.nudge(&held, event, window, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                if !std::mem::take(&mut this.dragged) {
                    this.open_todo(&opened, window, cx);
                }
            }))
            .named(format!("due {}", item.title))
    }
}
