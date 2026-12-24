//! The form of an event: the small one beside its place among the days, and the full one with everything there is.

use crate::{
    calm::{OUT, choice},
    facts::draw_history,
    form::{Form, Kind, Said},
    times::{WORDS, line, told},
};
use gpui::{
    AnyElement, Context, Div, FontWeight, KeyDownEvent, Render, Role, SharedString, Window, div,
    prelude::*, px,
};
use gpui_component::{button::ButtonVariants, checkbox::Checkbox, scroll::ScrollableElement};
use ows_ui::{
    Named, Paints, Words,
    parts::{column, heading, icon_button, main_head, row, small_button, tiny_icon_button},
    pieces::{tab, tabs},
};

/// How wide the full form is at most: as much as a window of the usual size has for it.
const FORM: f32 = 1108.;

impl Form {
    /// What is done here.
    fn says(&self, cx: &gpui::App) -> SharedString {
        cx.text(match (&self.event, self.kind) {
            (Some(_), _) => "calendar.editEvent",
            (None, Kind::Task) => "calendar.tasks.newTask",
            _ => "calendar.newEvent",
        })
    }

    /// Enter in a field of one line saves, as in the page's form. The command key does so everywhere.
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if key.key == "enter" && key.modifiers.secondary(cx) {
            cx.stop_propagation();
            self.save(window, cx);
        }
    }

    fn draw_small(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        // The head and the foot stay, and what is between them scrolls where the window is low.
        let most = window.viewport_size().height - px(150.);
        let task = self.kind == Kind::Task;
        let more = self.event.is_none();
        let body = column()
            .gap(px(self.gap()))
            .px(px(20.))
            .pb(px(16.))
            .child(
                div()
                    .pl(px(WORDS))
                    .pb(px(8.))
                    .child(self.draw_kinds(more, cx)),
            )
            .children(self.draw_decline(window, cx))
            .child(self.draw_times(cx))
            .when(!task, |body| {
                let meet = self.draw_meet(cx);
                let files = (!self.files.is_empty())
                    .then(|| self.draw_files(cx))
                    .flatten();
                body.child(self.draw_guests(window, cx))
                    .children(meet)
                    .child(self.draw_location(window, cx))
                    .child(self.draw_words(cx))
                    .children(files.map(|files| line("attach_file", files, cx)))
                    .child(if self.settings_open {
                        self.draw_settings(cx)
                    } else {
                        self.draw_settings_line(cx)
                    })
            })
            .when(task, |body| {
                body.child(self.draw_words(cx))
                    .when(!self.lists.is_empty(), |body| {
                        body.child(self.draw_list(cx))
                    })
            })
            .children(self.draw_problem(cx));
        let foot = row()
            .flex_none()
            .justify_end()
            .gap(px(8.))
            .px(px(20.))
            .py(px(12.))
            .border_t_1()
            .border_color(cx.paint().divider_soft)
            .children((!task).then(|| {
                small_button("more-options")
                    .ghost()
                    .label(cx.text("calendar.moreOptions"))
                    .on_click(cx.listener(|this, _, _, cx| this.go_full(cx)))
                    .named("more-options")
            }))
            .child(self.draw_save(cx));
        let form = column()
            .flex_1()
            .min_w_0()
            .child(
                row()
                    .flex_none()
                    .gap(px(8.))
                    .pl(px(20. + WORDS))
                    .pr(px(12.))
                    .pt(px(16.))
                    .pb(px(12.))
                    .child(div().flex_1().min_w_0().child(self.draw_title(window, cx)))
                    .child(
                        icon_button("close-form", "close", cx.text("calendar.close"))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(Said::Closed)))
                            .named("close-form"),
                    ),
            )
            .child(
                div()
                    .relative()
                    .child(
                        div()
                            .id("form-body")
                            .max_h(most)
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(body),
                    )
                    .vertical_scrollbar(&self.scroll),
            )
            .child(foot);
        let lanes = (self.finding && !task).then(|| {
            column()
                .w(px(420.))
                .h((most + px(60.)).min(px(620.)))
                .flex_none()
                .p(px(12.))
                .border_l_1()
                .border_color(cx.paint().outline_variant)
                .child(self.lanes.clone())
        });
        row()
            .w_full()
            .items_start()
            .child(form)
            .children(lanes)
            .into_any_element()
    }

    fn draw_tab(
        &self,
        name: &'static str,
        id: &str,
        on: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        tab(name, cx.text(id), on, cx)
            .on_click(cx.listener(move |this, _, window, cx| match name {
                "tab-details" => this.find_time(false, window, cx),
                "tab-find" => this.find_time(true, window, cx),
                _ => {
                    this.helping = name == "tab-suggest";
                    cx.notify();
                }
            }))
            .named(name)
    }

    fn draw_details(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let history = self
            .event
            .as_ref()
            .and_then(|(event, _)| draw_history(event, cx));
        let outside = self
            .accounts
            .first()
            .filter(|_| self.event.is_none())
            .map(|account| {
                let label = cx.text_with(
                    "calendar.coex.alsoWriteExternal",
                    &[("label", account.external_account_label.as_str().into())],
                );
                let check = Checkbox::new("write-outside")
                    .checked(self.write_outside)
                    .label(label)
                    .on_change(cx.listener(|this, on: &bool, _, cx| {
                        this.write_outside = *on;
                        cx.notify();
                    }));
                line(
                    "sync",
                    div().relative().child(check).named("write-outside"),
                    cx,
                )
            });
        let meet = self.draw_meet(cx);
        let files = self.draw_files(cx);
        column()
            .gap(px(12.))
            .children(meet)
            .child(self.draw_location(window, cx))
            .child(self.draw_settings(cx))
            .children(history.map(|history| told("history", history, cx)))
            .children(files.map(|files| line("attach_file", files, cx)))
            .children(outside)
            // The words take the rest of the page, so nothing is pushed out of sight below them.
            .child(self.draw_words(cx))
    }

    fn draw_permissions(&self, cx: &mut Context<Self>) -> Div {
        let own = &self.permissions;
        let checks = [
            ("modify", "calendar.guestModify", own.modify),
            ("invite", "calendar.guestInvite", own.invite),
            ("see-list", "calendar.guestList", own.see_list),
        ];
        let checks: Vec<_> = checks
            .into_iter()
            .map(|(name, id, on)| {
                let check = Checkbox::new(name)
                    .checked(on)
                    .label(cx.text(id))
                    .on_change(cx.listener(move |this, on: &bool, _, cx| {
                        let own = &mut this.permissions;
                        match name {
                            "modify" => own.modify = *on,
                            "invite" => own.invite = *on,
                            _ => own.see_list = *on,
                        }
                        cx.notify();
                    }));
                div()
                    .relative()
                    .child(check)
                    .named(format!("guests-{name}"))
            })
            .collect();
        let head = div()
            .py(px(4.))
            .font_weight(FontWeight::MEDIUM)
            .child(cx.text("calendar.guestPermissions"));
        line(
            "tune",
            column().gap(px(8.)).child(head).children(checks),
            cx,
        )
    }

    /// The rooms and the equipment that can be booked, and those that are.
    fn draw_rooms(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.rooms.is_empty() && self.booked.is_empty() {
            return None;
        }
        let paint = cx.paint();
        let free = |available: Option<bool>| {
            cx.text(if available == Some(false) {
                "calendar.resource.busyTag"
            } else {
                "calendar.resource.freeTag"
            })
        };
        let mut options = vec![(None, cx.text("calendar.resource.addPrompt"))];
        for room in &self.rooms {
            if self.booked.contains(&room.id) {
                continue;
            }
            let mut said = vec![room.name.clone()];
            if let Some(count) = room.capacity {
                let seats = [("count", count.into())];
                said.push(
                    cx.text_with("calendar.resource.capacity", &seats)
                        .to_string(),
                );
            }
            said.extend(room.building_name.clone());
            said.push(free(room.available).to_string());
            options.push((Some(room.id.clone()), said.join(" · ").into()));
        }
        let this = cx.entity();
        let menu = choice(
            "rooms",
            cx.text("calendar.resource.picker"),
            options,
            &None,
            true,
            move |room: Option<String>, _, cx| {
                this.update(cx, |this, cx| {
                    this.booked.extend(room);
                    cx.notify();
                });
            },
            cx,
        );
        let known = self
            .event
            .iter()
            .flat_map(|(event, _)| event.resources.iter().flatten());
        let known: Vec<_> = known
            .map(|room| (room.id.clone(), room.name.clone()))
            .collect();
        let booked: Vec<_> = self
            .booked
            .iter()
            .map(|id| {
                let room = self.rooms.iter().find(|room| room.id == *id);
                let name = room
                    .map(|room| room.name.clone())
                    .or_else(|| {
                        known
                            .iter()
                            .find(|room| room.0 == *id)
                            .map(|room| room.1.clone())
                    })
                    .unwrap_or_else(|| id.clone());
                let taken = room.is_some_and(|room| room.available == Some(false));
                let gone = id.clone();
                let label = [("name", name.as_str().into())];
                let label = cx.text_with("calendar.resource.removeNamed", &label);
                row()
                    .relative()
                    .gap(px(8.))
                    .h(px(28.))
                    .child(div().child(name.clone()))
                    .children(taken.then(|| {
                        div()
                            .text_size(px(12.))
                            .text_color(paint.error)
                            .child(cx.text("calendar.resource.busyTag"))
                    }))
                    .child(
                        tiny_icon_button(
                            gpui::SharedString::from(format!("free {id}")),
                            "close",
                            label,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.booked.retain(|id| *id != gone);
                            cx.notify();
                        }))
                        .named(format!("unbook {name}")),
                    )
                    .named(format!("booked {name}"))
            })
            .collect();
        let body = column()
            .gap(px(6.))
            .child(row().ml(px(-OUT)).child(menu))
            .children(booked);
        Some(line("apartment", body, cx))
    }

    fn draw_side(&mut self, window: &Window, cx: &mut Context<Self>) -> Div {
        let wish = self.wish(cx);
        let timed = !self.times.read(cx).slot().all_day;
        let suggest = self.services.suggest && timed;
        let helping = self.helping && suggest;
        if helping {
            self.helper.update(cx, |helper, _| helper.follow(wish));
        }
        let google = self.calendar.starts_with("google-");
        let guests = self.draw_guests(window, cx);
        let rooms = self.draw_rooms(cx);
        let permissions = (!google && !helping).then(|| self.draw_permissions(cx));
        column()
            .gap(px(12.))
            .child(
                tabs(cx)
                    .px_0()
                    .child(self.draw_tab("tab-guests", "calendar.guests", !helping, cx))
                    .children(suggest.then(|| {
                        self.draw_tab("tab-suggest", "calendar.suggestedTimes", helping, cx)
                    })),
            )
            .child(guests)
            .children(helping.then(|| self.helper.clone()))
            .children(permissions)
            .children(rooms)
    }

    fn draw_full(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let task = self.kind == Kind::Task;
        let widest = if task { 760. } else { FORM };
        let head = row()
            .w_full()
            .max_w(px(widest))
            .px(px(16.))
            .gap(px(10.))
            .child(
                icon_button("close-form", "close", cx.text("calendar.close"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(Said::Closed)))
                    .named("close-form"),
            )
            .child(heading(self.says(cx)).flex_1().truncate())
            .child(self.draw_save(cx));
        // What saves the form stands over its right edge, also where the window is wider than the form.
        let head = main_head(cx).px_0().child(head);
        let over = column()
            .pl(px(WORDS))
            .pb(px(4.))
            .gap(px(12.))
            .child(self.draw_title(window, cx))
            .child(row().ml(px(-OUT)).child(self.draw_kinds(false, cx)));
        let top = column()
            .gap(px(12.))
            .child(over)
            .children(self.draw_decline(window, cx))
            .child(self.draw_times(cx))
            .children(self.draw_problem(cx));
        if task {
            let body = column()
                .gap(px(12.))
                .px(px(16.))
                .py(px(20.))
                .max_w(px(widest))
                .child(top)
                .child(self.draw_words(cx))
                .when(!self.lists.is_empty(), |body| {
                    body.child(self.draw_list(cx))
                });
            return column()
                .size_full()
                .child(head)
                .child(column().flex_1().overflow_y_scrollbar().child(body))
                .into_any_element();
        }
        let finding = self.finding;
        let tabs = tabs(cx)
            .px_0()
            .child(self.draw_tab("tab-details", "calendar.eventDetails", !finding, cx))
            .child(self.draw_tab("tab-find", "calendar.findTime", finding, cx));
        let left = column().gap(px(12.)).child(tabs).child(if finding {
            div()
                .h(px(620.))
                .child(self.lanes.clone())
                .into_any_element()
        } else {
            self.draw_details(window, cx).into_any_element()
        });
        let body = column()
            .gap(px(16.))
            .px(px(16.))
            .py(px(20.))
            .max_w(px(widest))
            .child(top)
            .child(
                row()
                    .items_start()
                    .gap(px(32.))
                    .child(div().flex_1().min_w_0().child(left))
                    .child(
                        div()
                            .w(px(320.))
                            .flex_none()
                            .child(self.draw_side(window, cx)),
                    ),
            );
        column()
            .size_full()
            .child(head)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(column().size_full().overflow_y_scrollbar().child(body)),
            )
            .into_any_element()
    }
}

impl Render for Form {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = if self.full {
            self.draw_full(window, cx)
        } else {
            self.draw_small(window, cx)
        };
        let label = self.says(cx);
        div()
            .id("form")
            .role(Role::Form)
            .aria_label(label)
            .key_context("Form")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .relative()
            .w_full()
            .when(self.full, gpui::Styled::h_full)
            .text_size(px(14.))
            .line_height(px(20.))
            .bg(cx.paint().surface)
            .child(body)
            .named("form")
    }
}
