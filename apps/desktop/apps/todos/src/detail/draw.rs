//! How the open to-do is drawn: its title and what is written about it as text that can be changed where it stands, a
//! line for each of its properties, then its steps, and what the person's own agent can do.

use super::{Changed, Detail, WIDE};
use crate::filter::due_text;
use gpui::{
    AnyElement, App, Context, Div, FocusHandle, Focusable, FontWeight, IntoElement, Render, Role,
    SharedString, Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    date_picker::{DatePicker, DatePickerState},
    input::{Input, Textarea},
    menu::{DropdownMenu, PopupMenuItem},
    scroll::ScrollableElement,
};
use jiff::civil::{Date, Time};
use ows_api::todos::{ItemUpdateInput, list_list::List};
use ows_ui::{
    Named, Off, Paints, When, Words, Workspace, open,
    parts::{
        column, glyph, icon_button, main_head, menu_item, quiet, row, small_button, switch, symbol,
    },
    pick::People,
};

/// How wide the icon and the name of a property are.
const NAMES: f32 = 84.;
/// How wide a date is.
const DATE: f32 = 140.;

/// One property: its icon and its name, and its value, which is changed where it stands.
fn line(icon: &str, name: SharedString, value: impl IntoElement, cx: &App) -> Div {
    row()
        .items_start()
        .gap(px(4.))
        .child(
            row()
                .flex_none()
                .w(px(NAMES))
                .h(px(32.))
                .gap(px(8.))
                .text_size(px(13.))
                .text_color(cx.paint().on_surface_variant)
                .child(symbol(icon).size(px(18.)))
                .child(div().min_w_0().truncate().child(ows_ui::cut::cut(name))),
        )
        .child(
            column()
                .flex_1()
                .min_w_0()
                .min_h(px(32.))
                .justify_center()
                .child(value),
        )
}
/// The value of a property that is only read, where the others have a button.
fn still(text: impl Into<SharedString>) -> Div {
    div()
        .px(px(8.))
        .truncate()
        .child(ows_ui::cut::cut(text.into()))
}
/// The value of a property: a button that shows no frame.
fn value(id: impl Into<gpui::ElementId>, label: impl Into<SharedString>) -> Button {
    small_button(id)
        .ghost()
        .px(px(8.))
        .text_size(px(14.))
        .font_weight(FontWeight::NORMAL)
        .label(label)
}
/// A date in the same way. It has a frame while the calendar hangs on it.
fn date(
    state: &gpui::Entity<DatePickerState>,
    none: SharedString,
    window: &Window,
    cx: &App,
) -> Div {
    let paint = cx.paint();
    let chooses = state.focus_handle(cx).contains_focused(window, cx);
    let picker = DatePicker::new(state).appearance(false).small();
    row()
        .flex_none()
        .w(px(DATE))
        .h(px(28.))
        .rounded(px(6.))
        .border_1()
        .map(|field| {
            if chooses {
                field.border_color(paint.focus_ring)
            } else {
                field
                    .border_color(gpui::transparent_black())
                    .hover(|field| field.bg(paint.state_hover))
            }
        })
        .child(picker.cleanable(true).placeholder(none).text_size(px(14.)))
}

/// A time of the day out of the half hours, or none where `none` names that.
fn time(
    id: &'static str,
    now: Option<Time>,
    none: Option<SharedString>,
    chosen: impl Fn(Option<Time>, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let name = |time: Option<Time>, none: &Option<SharedString>| match time {
        Some(time) => SharedString::from(time.strftime("%H:%M").to_string()),
        None => none.clone().unwrap_or_default(),
    };
    let label = name(now, &none);
    let button = value(id, label);
    div()
        .relative()
        .flex_none()
        .named(id)
        .child(button.dropdown_menu(move |menu, _, _| {
            let half_hours = (0..48).map(|half| Time::constant(half / 2, half % 2 * 30, 0, 0));
            let first = none.is_some().then_some(None);
            let times = first.into_iter().chain(half_hours.map(Some));
            times.fold(menu.scrollable(true).max_h(px(280.)), |menu, time| {
                let chosen = chosen.clone();
                menu.item(
                    PopupMenuItem::new(name(time, &none))
                        .checked(time == now)
                        .on_click(move |_, window, cx| chosen(time, window, cx)),
                )
            })
        }))
}

/// The field that adds people says what it does like the other values, and is a field once it is chosen.
fn people(
    field: &gpui::Entity<People>,
    says: SharedString,
    icon: &str,
    window: &Window,
    cx: &App,
) -> Div {
    let paint = cx.paint();
    let handle: FocusHandle = field.focus_handle(cx);
    let writes = handle.is_focused(window) || !field.read(cx).typed(cx).is_empty();
    div()
        .relative()
        // The field is higher than a line of the pane.
        .my(px(-2.))
        .child(field.clone())
        .children((!writes).then(|| {
            row()
                .id("says")
                .absolute()
                .bottom_0()
                .left_0()
                .w_full()
                .h(px(36.))
                .bg(paint.surface)
                .child(
                    row()
                        .h(px(28.))
                        .px(px(8.))
                        .gap(px(6.))
                        .rounded(px(6.))
                        .cursor_text()
                        .text_color(paint.on_surface_variant)
                        .hover(|line| line.bg(paint.state_hover))
                        .child(symbol(icon).size(px(16.)))
                        .child(says),
                )
                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                    window.prevent_default();
                    handle.focus(window, cx);
                })
        }))
}

impl Detail {
    fn draw_repeat(&self, date: Date, cx: &mut Context<Self>) -> Div {
        let rule = self.item.repeat.as_ref().map(|repeat| repeat.rule.clone());
        let rules = Self::repeats(date);
        let label = match &rule {
            None => cx.text("todos.repeat.none"),
            Some(rule) => match rules.iter().find(|(_, known)| known == rule) {
                Some((id, _)) => cx.text(&format!("todos.repeat.{id}")),
                None => cx.text("todos.repeat.other"),
            },
        };
        let this = cx.entity();
        row().child(
            div().relative().named("repeat").child(
                value("repeat", label)
                    .icon(symbol("repeat").min_size(px(16.)))
                    .disabled(!self.may_edit())
                    .dropdown_menu(move |menu, _, cx| {
                        let none = [("none", None)];
                        let some = rules.iter().map(|(id, rule)| (*id, Some(rule.clone())));
                        none.into_iter()
                            .chain(some)
                            .fold(menu, |menu, (id, choice)| {
                                let this = this.clone();
                                menu.item(
                                    PopupMenuItem::new(cx.text(&format!("todos.repeat.{id}")))
                                        .checked(choice == rule)
                                        .on_click(move |_, window, cx| {
                                            this.update(cx, |this, cx| {
                                                let changes = ItemUpdateInput {
                                                    repeat: Some(choice.clone()),
                                                    ..this.changes()
                                                };
                                                this.update(changes, window, cx);
                                            });
                                        }),
                                )
                            })
                    }),
            ),
        )
    }

    fn draw_due(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        if !self.may_edit() {
            let text = due_text(&self.item, cx);
            return still(text.map_or_else(|| cx.text("todos.noDate"), Into::into));
        }
        let this = cx.entity();
        let known = self.due_date();
        let field = date(&self.due, cx.text("todos.noDate"), window, cx);
        column()
            .child(
                row()
                    .h(px(32.))
                    .gap(px(2.))
                    .child(field.relative().named("due"))
                    .children(known.map(|date| {
                        time(
                            "due-time",
                            self.due_time(),
                            Some(cx.text("todos.noTime")),
                            move |time, window, cx| {
                                this.update(cx, |this, cx| {
                                    this.save_due(Some(date), time, window, cx);
                                });
                            },
                        )
                    })),
            )
            .children(known.map(|date| self.draw_repeat(date, cx).h(px(32.))))
    }

    fn draw_plan(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let block = self.block(cx);
        if !self.may_edit() {
            let text = block.map(|(start, end)| {
                let day = cx.clock().date_of(start.date());
                let (start, end) = (start.strftime("%H:%M"), end.strftime("%H:%M"));
                format!("{day} {start}\u{2013}{end}")
            });
            return still(text.map_or_else(|| cx.text("todos.notPlanned"), Into::into));
        }
        let (first, second) = (cx.entity(), cx.entity());
        let times = block.map(|(start, end)| {
            row()
                .h(px(32.))
                .gap(px(2.))
                .child(time(
                    "plan-start",
                    Some(start.time()),
                    None,
                    move |time, window, cx| {
                        let Some(time) = time else { return };
                        first.update(cx, |this, cx| {
                            let moved = start.date().to_datetime(time);
                            let length = start.duration_until(end);
                            let end = moved.checked_add(length).unwrap_or(moved);
                            this.plan(moved, end, window, cx);
                        });
                    },
                ))
                .child("\u{2013}")
                .child(time(
                    "plan-end",
                    Some(end.time()),
                    None,
                    move |time, window, cx| {
                        let Some(time) = time else { return };
                        second.update(cx, |this, cx| {
                            this.plan(start, start.date().to_datetime(time), window, cx);
                        });
                    },
                ))
        });
        let planned = self.item.planned.as_ref();
        let late = planned.is_some_and(|planned| planned.after_due);
        let field = date(&self.planned, cx.text("todos.notPlanned"), window, cx);
        column()
            .child(row().h(px(32.)).child(field.relative().named("plan")))
            .children(times)
            .children(late.then(|| {
                quiet(cx.text("todos.afterDue"), cx)
                    .px(px(8.))
                    .text_color(cx.paint().error)
            }))
    }

    fn draw_lists(&self, cx: &mut Context<Self>) -> Div {
        let name = |list: &List, cx: &App| -> SharedString {
            if list.primary {
                cx.text("todos.mine")
            } else {
                list.title.clone().into()
            }
        };
        let now = self.lists.iter().find(|list| list.id == self.item.list);
        let label = now.map(|list| name(list, cx)).unwrap_or_default();
        let choices: Vec<_> = self
            .lists
            .iter()
            .filter(|list| list.access != "read")
            .map(|list| (list.id.clone(), name(list, cx)))
            .collect();
        if !self.may_edit() || choices.len() < 2 || self.item.parent.is_some() {
            return div().relative().child(still(label)).named("move");
        }
        let (this, here) = (cx.entity(), self.item.list.clone());
        row().child(div().relative().min_w_0().named("move").child(
            value("move", label).dropdown_menu(move |menu, _, _| {
                choices.iter().fold(menu, |menu, (id, name)| {
                    let (this, id) = (this.clone(), id.clone());
                    menu.item(
                        PopupMenuItem::new(name.clone())
                            .checked(id == here)
                            .on_click(move |_, window, cx| {
                                this.update(cx, |this, cx| {
                                    let changes = ItemUpdateInput {
                                        list: Some(id.clone()),
                                        ..this.changes()
                                    };
                                    this.update(changes, window, cx);
                                });
                            }),
                    )
                })
            }),
        ))
    }

    fn draw_related(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let field = people(&self.related, cx.text("todos.addPeople"), "add", window, cx);
        column().py(px(2.)).child(field.named("people")).children(
            (!self.item.related.is_empty()).then(|| {
                switch("members-edit", cx)
                    .checked(self.item.members_can_edit)
                    .label(cx.text("todos.membersCanEdit"))
                    .on_click(cx.listener(|this, on: &bool, window, cx| {
                        let changes = ItemUpdateInput {
                            members_can_edit: Some(*on),
                            ..this.changes()
                        };
                        this.update(changes, window, cx);
                    }))
            }),
        )
    }

    fn draw_assign(&self, mine: bool, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let to = self.item.assigned_to.as_ref();
        let to = to.filter(|to| to.id != self.item.owner.id);
        if let Some(name) = to.and_then(|to| to.name.clone()) {
            let waits = cx.text_with("todos.waitsFor", &[("name", name.into())]);
            return Some(still(waits));
        }
        (mine && self.may_edit() && self.item.parent.is_none()).then(|| {
            let says = cx.text("todos.addPeople");
            let field = people(&self.assignee, says, "add", window, cx);
            field.named("assign")
        })
    }

    fn draw_steps(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let paint = cx.paint();
        let done = self.steps.iter().filter(|step| step.state == "done");
        let done = done.count();
        let head = row()
            .h(px(28.))
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::BOLD)
                    .child(cx.text("todos.steps")),
            )
            .children((!self.steps.is_empty()).then(|| {
                let given = [("done", done.into()), ("total", self.steps.len().into())];
                quiet(cx.text_with("todos.stepsDone", &given), cx)
            }));
        let steps: Vec<_> = self
            .steps
            .iter()
            .map(|step| {
                let done = step.state == "done";
                let (tick, open) = (step.id.clone(), step.id.clone());
                let (icon, label, ink) = if done {
                    ("check_circle", "todos.undone", paint.primary)
                } else {
                    (
                        "radio_button_unchecked",
                        "todos.done",
                        paint.on_surface_variant,
                    )
                };
                row()
                    .id(SharedString::from(step.id.clone()))
                    .role(Role::Button)
                    .aria_label(SharedString::from(step.title.clone()))
                    .min_h(px(32.))
                    .mx(px(-8.))
                    .pl(px(3.))
                    .pr(px(8.))
                    .gap(px(6.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|line| line.bg(paint.state_hover))
                    .child(
                        icon_button("step-tick", icon, cx.text(label))
                            .icon(glyph(icon).text_color(ink))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                cx.emit(Changed::Done(tick.clone()));
                            }))
                            .named(format!("step-tick {}", step.title)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .py(px(6.))
                            .when(done, |title| {
                                title.line_through().text_color(paint.on_surface_variant)
                            })
                            .child(step.title.clone()),
                    )
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.emit(Changed::Open(open.clone()));
                    }))
            })
            .collect();
        let adds = self.may_edit().then(|| {
            let writes = self.step.focus_handle(cx).is_focused(window);
            row()
                .id("add-step")
                .relative()
                .h(px(32.))
                .mx(px(-8.))
                .pl(px(7.))
                .rounded(px(6.))
                .border_1()
                .map(|line| {
                    if writes {
                        line.border_color(paint.focus_ring)
                    } else {
                        line.border_color(gpui::transparent_black())
                            .hover(|line| line.bg(paint.state_hover))
                    }
                })
                .child(symbol("add").size(px(18.)).text_color(paint.primary))
                .child(
                    Input::new(&self.step)
                        .appearance(false)
                        .small()
                        .pl(px(11.))
                        .text_size(px(14.)),
                )
                .named("add-step")
        });
        column().child(head).children(steps).children(adds)
    }

    fn draw_menu(&self, cx: &mut Context<Self>) -> Div {
        let this = cx.entity();
        let may_delete = self.item.access == "manage";
        let follows = self.item.following == Some(true);
        div().relative().named("item-menu").child(
            icon_button("item-menu", "more_vert", cx.text("todos.options"))
                .disabled(!may_delete && !follows)
                .dropdown_menu(move |menu, _, cx| {
                    let (first, second) = (this.clone(), this.clone());
                    menu.when(follows, |menu| {
                        menu.item(
                            menu_item("unfollow", "close", cx.text("todos.unfollow")).on_click(
                                move |_, window, cx| {
                                    first.update(cx, |this, cx| this.unfollow(window, cx));
                                },
                            ),
                        )
                    })
                    .when(may_delete, |menu| {
                        menu.item(
                            menu_item("delete-item", "delete", cx.text("todos.deleteTask"))
                                .on_click(move |_, window, cx| {
                                    second.update(cx, |this, cx| this.ask_delete(window, cx));
                                }),
                        )
                    })
                }),
        )
    }

    fn draw_head(&self, cx: &mut Context<Self>) -> Div {
        let done = self.item.state == "done";
        let id = self.item.id.clone();
        let finish = (self.item.access != "read" && self.item.state != "pending").then(|| {
            let label = cx.text(if done { "todos.undone" } else { "todos.done" });
            small_button("finish")
                .icon(symbol(if done { "undo" } else { "check" }).min_size(px(16.)))
                .label(label)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Changed::Done(id.clone()))))
                .named("finish")
        });
        let close = icon_button("close-detail", "close", cx.text("todos.close"))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Changed::Closed)))
            .named("close-detail");
        main_head(cx)
            .pr(px(10.))
            .gap(px(4.))
            .child(row().flex_1().children(finish))
            .child(self.draw_menu(cx))
            .child(close)
    }

    fn draw_source(&self, cx: &Context<Self>) -> Option<Div> {
        let (icon, name, route) = self.source()?;
        let label = cx.text(if route.is_some() {
            name
        } else {
            "todos.source.gone"
        });
        Some(
            row().child(
                small_button("source")
                    .icon(symbol(icon).min_size(px(16.)))
                    .label(label)
                    .disabled(route.is_none())
                    .on_click(move |_, window, cx| {
                        if let Some(route) = route.clone() {
                            open(route, window, cx);
                        }
                    })
                    .named("source"),
            ),
        )
    }

    /// The title, and what is written about it. Both are text until they are pointed at.
    fn draw_words(&self, window: &Window, cx: &App) -> Div {
        let paint = cx.paint();
        let edit = self.may_edit();
        let clear = gpui::transparent_black();
        let (titled, noted) = (
            self.title.focus_handle(cx).is_focused(window),
            self.notes.focus_handle(cx).is_focused(window),
        );
        let ground = |writes: bool, out: f32| {
            move |field: gpui::Stateful<Div>| {
                let points = edit && !writes;
                field
                    .relative()
                    .mx(px(-out))
                    .rounded(px(6.))
                    .when(points, |field| {
                        field.hover(|field| field.bg(paint.state_hover))
                    })
            }
        };
        let title = Input::new(&self.title)
            .off(!edit, cx)
            .bg(clear)
            .border_color(clear)
            .px(px(8.))
            .text_size(px(18.))
            .line_height(px(26.))
            .font_weight(FontWeight::BOLD);
        let notes = Textarea::new(&self.notes)
            .off(!edit, cx)
            .bg(clear)
            .border_color(clear);
        column()
            .gap(px(4.))
            .child(
                ground(titled, 9.)(div().id("title"))
                    .child(title)
                    .named("title"),
            )
            .child(
                ground(noted, 11.)(div().id("notes"))
                    .child(notes)
                    .named("notes"),
            )
    }
}

impl Render for Detail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let edit = self.may_edit();
        let mine = self.item.owner.id == Workspace::of(cx).me.user.id;
        let related = mine && edit && self.item.parent.is_none();
        let related = related.then(|| self.draw_related(window, cx));
        let assign = self.draw_assign(mine, window, cx);
        let made = self.item.created_by.name.clone().map(|name| {
            let kind = self.item.created_by.kind.as_str();
            let text = if kind == "app" {
                "todos.madeThrough"
            } else {
                "todos.madeBy"
            };
            quiet(cx.text_with(text, &[("name", name.into())]), cx)
        });
        let due = self.draw_due(window, cx);
        let plan = self.draw_plan(window, cx);
        let lists = self.draw_lists(cx);
        let mut lines: Vec<AnyElement> = vec![
            line("event", cx.text("todos.due"), due, cx).into_any_element(),
            line("schedule", cx.text("todos.planned"), plan, cx).into_any_element(),
            line("list_alt", cx.text("todos.list"), lists, cx).into_any_element(),
        ];
        let related = related.map(|value| line("group", cx.text("todos.people"), value, cx));
        lines.extend(related.map(IntoElement::into_any_element));
        let assign = assign.map(|value| line("assignment_ind", cx.text("todos.assign"), value, cx));
        lines.extend(assign.map(IntoElement::into_any_element));
        let steps = self.item.parent.is_none();
        let steps = steps.then(|| self.draw_steps(window, cx));
        column()
            .w(px(WIDE))
            .flex_none()
            .h_full()
            .bg(paint.surface)
            .border_l_1()
            .border_color(paint.outline_variant)
            .child(self.draw_head(cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(
                        column()
                            .id("detail-body")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .px(px(16.))
                            .pt(px(12.))
                            .pb(px(24.))
                            .gap(px(20.))
                            .child(self.draw_words(window, cx).flex_none())
                            .child(column().flex_none().gap(px(4.)).children(lines))
                            .children(steps.map(|steps| steps.flex_none()))
                            .children(self.draw_assistant(cx).map(|part| part.flex_none()))
                            .children(self.draw_source(cx).map(|source| source.flex_none()))
                            .children(made.map(|made| made.flex_none())),
                    )
                    .vertical_scrollbar(&self.scroll),
            )
            .named("detail")
    }
}
