//! What waits for the person: their to-dos and the requests they decide on, how the to-dos of the period stand, and
//! a new to-do.

use crate::{
    activity::{Kind, Mine, State},
    data::Row,
    history::said_of,
    overview::Overview,
    period::Period,
    rows::{arrow, aside, card, copy, foot, head, line, note, way},
};
use gpui::{
    AppContext, Bounds, Context, Div, Entity, FontWeight, Hsla, PathBuilder, Pixels, Role,
    SharedString, Stateful, Subscription, Window, canvas, div, linear_color_stop, linear_gradient,
    point, prelude::*, px,
};
use gpui_component::{
    Disableable,
    button::ButtonVariants,
    date_picker::DatePickerState,
    input::{InputEvent, InputState},
    menu::{DropdownMenu, PopupMenuItem},
};
use ows_api::todos::{ItemCreate, ItemCreateInput};
use ows_ui::{
    Calls, Loaded, Named, Paints, When, Words,
    look::{Look, hsla},
    parts::{
        chip, column, glyph, icon_button, quiet, row, small_button, small_input, symbol,
        waiting_rows,
    },
    pick::{Day, date_field},
    pieces::soft_tile,
    texts::grouped,
};

/// How much of what waits is shown at first, so that the board is seen at a glance.
pub const PENDING: usize = 8;

/// The line where a to-do is written.
pub struct NewTask {
    title: Entity<InputState>,
    due: Entity<DatePickerState>,
    saving: bool,
    problem: Option<SharedString>,
    _entered: Subscription,
}

impl Overview {
    fn task_row(&self, one: &Mine, cx: &gpui::App) -> Row {
        let items = self.data.tasks.ready().map_or(&[][..], |items| items);
        let item = &items[one.item];
        let late = one.state == State::Overdue;
        let due = one.due.map(|due| match item.due.as_ref() {
            Some(date) if date.at.is_none() => cx.clock().date(due),
            _ => cx.clock().long(due),
        });
        Row {
            title: item.title.clone(),
            link: format!("#/tasks/item/{}", ows_ui::route::encode(&item.id)),
            detail: said_of([
                if late {
                    cx.text("workbench.overdue").to_string()
                } else {
                    String::new()
                },
                due.unwrap_or_default(),
            ]),
            at: one.due,
            resource: format!("todos.item/{}", item.id),
            overdue: late,
            ..Default::default()
        }
    }
    /// All to-dos of the person, those due first at the top.
    pub(crate) fn task_rows(&self, cx: &gpui::App) -> Vec<(State, Row)> {
        let rows = self.worked.mine.iter();
        rows.map(|one| (one.state, self.task_row(one, cx)))
            .collect()
    }
    /// The to-dos that are due in the period and stand one way.
    fn due_rows(&self, state: State, cx: &gpui::App) -> Vec<Row> {
        let rows = self.worked.mine.iter();
        let rows = rows.filter(|one| one.in_period && one.state == state);
        rows.map(|one| self.task_row(one, cx)).collect()
    }

    pub(crate) fn add_task(&mut self, dated: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(task) = &self.task {
            task.title.update(cx, |title, cx| title.focus(window, cx));
            return;
        }
        // What is made today would not be seen among the days of a period that is over.
        if dated && self.range.due_through < self.range.today {
            self.choose_period(Period::Today, cx);
        }
        self.state = None;
        self.only = None;
        let hint = cx.text("workbench.taskTitle");
        let title = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let due = date_field(dated.then_some(self.range.today), window, cx);
        let entered =
            cx.subscribe_in(
                &title,
                window,
                |this, _, event: &InputEvent, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.save_task(window, cx),
                    InputEvent::Change => cx.notify(),
                    _ => {}
                },
            );
        title.update(cx, |title, cx| title.focus(window, cx));
        self.task = Some(NewTask {
            title,
            due,
            saving: false,
            problem: None,
            _entered: entered,
        });
        cx.notify();
    }
    fn save_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(task) = &mut self.task else {
            return;
        };
        let title = task.title.read(cx).value().trim().to_owned();
        if title.is_empty() || task.saving {
            return;
        }
        let due = task.due.read(cx).date().start();
        task.saving = true;
        task.problem = None;
        let input = ItemCreateInput {
            title,
            due: due.map(|due| Some(due.to_string())),
            ..Default::default()
        };
        cx.call_in::<ItemCreate>(window, input, |this, answer, window, cx| match answer {
            Ok(_) => {
                this.task = None;
                this.focus.focus(window, cx);
                this.read_all(cx);
            }
            Err(error) => {
                let said = cx.problem(&error);
                if let Some(task) = &mut this.task {
                    task.saving = false;
                    task.problem = Some(said);
                }
            }
        });
        cx.notify();
    }
    fn draw_new_task(&self, task: &NewTask, cx: &mut Context<Self>) -> Div {
        let paint = cx.paint();
        let ready = !task.title.read(cx).value().trim().is_empty() && !task.saving;
        column()
            .flex_none()
            .p(px(8.))
            .gap(px(8.))
            .rounded(px(8.))
            .bg(paint.surface_container_low)
            .child(
                div()
                    .relative()
                    .w_full()
                    .child(small_input(&task.title, cx))
                    .named("task-title"),
            )
            .child(
                row()
                    .gap(px(8.))
                    .child(
                        div()
                            .relative()
                            .w(px(160.))
                            .child(
                                Day::new(&task.due)
                                    .small()
                                    .placeholder(cx.text("workbench.dueDate"))
                                    .cleanable(true),
                            )
                            .named("task-due"),
                    )
                    .child(div().flex_1())
                    .child(
                        small_button("task-cancel")
                            .ghost()
                            .label(cx.text("workbench.cancel"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.task = None;
                                this.focus.focus(window, cx);
                                cx.notify();
                            }))
                            .named("task-cancel"),
                    )
                    .child(
                        small_button("task-add")
                            .primary()
                            .label(cx.text("workbench.add"))
                            .disabled(!ready)
                            .loading(task.saving)
                            .on_click(cx.listener(|this, _, window, cx| this.save_task(window, cx)))
                            .named("task-add"),
                    ),
            )
            .children(
                task.problem
                    .clone()
                    .map(|problem| quiet(problem, cx).text_color(paint.error)),
            )
    }

    pub(crate) fn draw_pending(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let paint = cx.paint();
        let (tasks, approvals) = (self.has("todos", cx), self.has("approvals", cx));
        let shows = |kind: Kind| self.only.is_none_or(|only| only == kind);
        let of_state = self.state;
        let mut rows: Vec<(Kind, Row)> = vec![];
        let (mut more, mut waiting, mut failed) = (false, false, false);
        if tasks && of_state.is_some() | shows(Kind::Tasks) {
            let open = match of_state {
                Some(state) => self.due_rows(state, cx),
                None => {
                    let rows = self.task_rows(cx).into_iter();
                    let rows = rows.filter(|(state, _)| *state != State::Done);
                    rows.map(|(_, row)| row).collect()
                }
            };
            rows.extend(open.into_iter().map(|row| (Kind::Tasks, row)));
            waiting |= matches!(self.data.tasks, Loaded::Waiting);
            failed |= matches!(self.data.tasks, Loaded::Failed(_));
        }
        if approvals && of_state.is_none() && shows(Kind::Approvals) {
            match &self.data.approvals {
                Loaded::Ready(found) => {
                    more |= found.more;
                    let found = found.rows.iter().cloned();
                    rows.extend(found.map(|row| (Kind::Approvals, row)));
                }
                Loaded::Waiting => waiting = true,
                Loaded::Failed(_) => failed = true,
            }
        }
        if of_state.is_none() {
            rows.sort_by_key(|(_, row)| (!row.overdue, row.at.unwrap_or(i64::MAX)));
        }
        let count = (!rows.is_empty()).then(|| {
            let least = more || (of_state.is_none() && (waiting || failed));
            crate::report::counted(rows.len(), least)
        });
        let title = match of_state {
            Some(state) => {
                let state = cx.text(&format!("workbench.state.{}", state.id()));
                cx.text_with("workbench.filtered", &[("state", state.to_string().into())])
            }
            None => cx.text("workbench.pending"),
        };
        let clear = self.task.is_none() && rows.is_empty() && !waiting && !failed;
        let all = self.data.projects.ready().map_or(&[][..], |all| all);
        let project = |resource: &str| {
            let mut all = all.iter();
            let found = all.find(|project| project.resources.iter().any(|one| one == resource))?;
            Some(found.title.clone().into())
        };
        let shown: Vec<_> = rows
            .iter()
            .take(self.pending_limit)
            .map(|(kind, row)| {
                let label = match (of_state, kind) {
                    (Some(state), _) => cx.text(&format!("workbench.state.{}", state.id())),
                    (None, Kind::Approvals) => cx.text("workbench.approval"),
                    _ => cx.text("workbench.task"),
                };
                let under = (!row.resource.is_empty())
                    .then(|| project(&row.resource))
                    .flatten();
                // A request to approve says so: it waits for a decision, where a to-do only waits.
                let asks = (of_state.is_none() && *kind == Kind::Approvals).then(|| {
                    let paint = cx.paint();
                    chip(
                        label.clone(),
                        paint.tertiary_container,
                        paint.on_tertiary_container,
                    )
                });
                line(SharedString::from(row.link.clone()), &row.link, cx)
                    .aria_label(format!("{label} {} {}", row.title, row.detail))
                    .child(mark(*kind, of_state == Some(State::Done), cx))
                    .child(copy(row.title.clone(), under, cx))
                    .children(asks)
                    .child(aside(row.detail.clone(), row.overdue, cx))
                    .named(format!("pending {}", row.title))
            })
            .collect();
        let left = rows.len() > self.pending_limit;
        let filter = (tasks && approvals && of_state.is_none()).then(|| self.draw_only(cx));
        let leads = [
            (tasks, Kind::Tasks, "to-tasks"),
            (approvals, Kind::Approvals, "to-approvals"),
        ];
        let leads: Vec<_> = leads
            .into_iter()
            .filter(|(on, ..)| *on)
            .map(|(_, kind, name)| {
                let label = cx.text(&format!("workbench.title.{}", kind.id()));
                way(name, label, kind.link(), cx)
            })
            .collect();
        card("pending", cx)
            .child(
                head(title, count, cx)
                    .children(of_state.map(|_| {
                        small_button("back-pending")
                            .ghost()
                            .label(cx.text("workbench.backPending"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.state = None;
                                cx.notify();
                            }))
                            .named("back-pending")
                    }))
                    .children(filter)
                    .children((tasks && !clear).then(|| {
                        icon_button("new-task", "add", cx.text("workbench.newTask"))
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.task.take().is_some() {
                                    this.focus.focus(window, cx);
                                    cx.notify();
                                } else {
                                    this.add_task(false, window, cx);
                                }
                            }))
                            .named("new-task")
                    })),
            )
            .children(self.task.as_ref().map(|task| self.draw_new_task(task, cx)))
            .children(failed.then(|| note(cx.text("workbench.unavailable"), cx)))
            .children((rows.is_empty() && waiting && !failed).then(|| waiting_rows(3)))
            .children(clear.then(|| {
                column()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .py(px(24.))
                    .gap(px(12.))
                    .child(soft_tile("check_circle", paint.success, 44., cx))
                    .child(
                        div()
                            .text_center()
                            .text_color(paint.on_surface_variant)
                            .child(cx.text("workbench.clear")),
                    )
                    .children(tasks.then(|| {
                        small_button("new-task")
                            .icon(glyph("add"))
                            .label(cx.text("workbench.newTask"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.add_task(false, window, cx)),
                            )
                            .named("new-task")
                    }))
            }))
            .child(column().children(shown))
            .child(
                foot()
                    .children(left.then(|| {
                        small_button("pending-more")
                            .ghost()
                            // Its first letter stands under those of the rows.
                            .ml(px(-10.))
                            .mr_auto()
                            .label(cx.text("workbench.loadMore"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pending_limit += 24;
                                cx.notify();
                            }))
                            .named("pending-more")
                    }))
                    .children(leads),
            )
    }

    /// Which of the two sorts that wait are shown.
    fn draw_only(&self, cx: &mut Context<Self>) -> Div {
        let this = cx.entity();
        let only = self.only;
        let label = move |only: Option<Kind>, cx: &gpui::App| match only {
            Some(kind) => cx.text(&format!("workbench.title.{}", kind.id())),
            None => cx.text("workbench.allWork"),
        };
        div().relative().named("only").child(
            small_button("only")
                .ghost()
                .label(label(only, cx))
                .accessibility_label(cx.text("workbench.filter"))
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, cx| {
                    [None, Some(Kind::Tasks), Some(Kind::Approvals)]
                        .into_iter()
                        .fold(menu, |menu, one| {
                            let (this, shown) = (this.clone(), label(one, cx));
                            let read = shown.clone();
                            let name = format!("only {}", one.map_or("all", Kind::id));
                            menu.item(
                                PopupMenuItem::element(move |_, _| {
                                    div().relative().child(shown.clone()).named(name.clone())
                                })
                                .accessibility_label(read)
                                .checked(one == only)
                                .on_click(move |_, _, cx| {
                                    this.update(cx, |this, cx| {
                                        this.only = one;
                                        this.pending_limit = PENDING;
                                        cx.notify();
                                    })
                                }),
                            )
                        })
                }),
        )
    }

    /// How the to-dos that are due in the period stand, as a gauge and as three numbers that lead to them. It is the
    /// one strong card of the page.
    pub(crate) fn draw_states(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let paint = cx.paint();
        let ink = paint.on_chrome;
        let counts = State::ALL.map(|state| {
            let mine = self.worked.mine.iter();
            mine.filter(|one| one.in_period && one.state == state)
                .count()
        });
        let total: usize = counts.iter().sum();
        // The frame's color is dark in some light palettes and light in others: what stands on it is taken from the
        // palette's set for such a ground.
        let set = cx.global::<Look>().palette.colors(ink.l > 0.5);
        let color = move |state: State| {
            hsla(match state {
                State::Done => set.success,
                State::Pending => set.warning,
                State::Overdue => set.error,
            })
        };
        let range = &self.range;
        let dates = cx.clock().dates(range.first(), range.due_through);
        let hint = cx.text("workbench.dueHint");
        let head = column()
            .id("due-range")
            .child(
                div()
                    .text_size(px(15.))
                    .line_height(px(28.))
                    .font_weight(FontWeight::BOLD)
                    .child(cx.text("workbench.distribution")),
            )
            .child(
                quiet(
                    cx.text_with("workbench.dueRange", &[("dates", dates.into())]),
                    cx,
                )
                .text_color(ink.opacity(0.8)),
            )
            .tooltip(move |window, cx| {
                gpui_component::tooltip::Tooltip::new(hint.clone()).build(window, cx)
            });
        // Beside a long list it stays as high as what it shows.
        let face = card("states", cx)
            .max_h(px(340.))
            .border_color(ink.opacity(0.08))
            .bg(linear_gradient(
                160.,
                linear_color_stop(paint.chrome, 0.),
                linear_color_stop(paint.chrome_container, 1.),
            ))
            .text_color(ink)
            .child(head);
        match &self.data.tasks {
            Loaded::Waiting => return face.child(waiting_rows(2)),
            Loaded::Failed(_) => {
                let said = note(cx.text("workbench.unavailable"), cx);
                return face.child(said.text_color(ink.opacity(0.8)));
            }
            Loaded::Ready(_) => {}
        }
        let parts: Vec<_> = State::ALL
            .into_iter()
            .zip(counts)
            .filter(|(_, count)| *count > 0)
            .map(|(state, count)| (count as f32 / total as f32, color(state)))
            .collect();
        let gauge = div()
            .relative()
            .w(px(200.))
            .h(px(104.))
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| ticks(bounds, &parts, ink.opacity(0.25), window),
                )
                .size_full(),
            )
            .child(
                row()
                    .absolute()
                    .bottom_0()
                    .w_full()
                    .justify_center()
                    .text_size(px(36.))
                    .line_height(px(44.))
                    .font_weight(FontWeight::BOLD)
                    .child(grouped(total as i64)),
            );
        let face = face.child(
            row()
                .flex_1()
                .w_full()
                .justify_center()
                .py(px(12.))
                .child(gauge),
        );
        if total == 0 {
            return face.child(
                column()
                    .items_center()
                    .gap(px(8.))
                    .child(quiet(cx.text("workbench.noDue"), cx).text_color(ink.opacity(0.8)))
                    .child(
                        small_button("add-dated")
                            .ghost()
                            .bg(ink.opacity(0.14))
                            .text_color(ink)
                            .icon(glyph("add"))
                            .label(cx.text("workbench.addDated"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.add_task(true, window, cx)),
                            )
                            .named("add-dated"),
                    ),
            );
        }
        let legend = State::ALL.into_iter().zip(counts).map(|(state, count)| {
            let on = self.state == Some(state);
            let name = cx.text(&format!("workbench.state.{}", state.id()));
            let color = color(state);
            column()
                .id(state.id())
                .role(Role::Button)
                .aria_selected(on)
                .relative()
                .flex_1()
                .min_w_0()
                .items_center()
                .py(px(6.))
                .rounded(px(8.))
                .border_1()
                .border_color(gpui::transparent_black())
                .bg(if count == 0 {
                    ink.opacity(0.08)
                } else {
                    color.opacity(0.18)
                })
                .when(count > 0, |one| {
                    one.tab_index(0)
                        .cursor_pointer()
                        .hover(|one| one.bg(color.opacity(0.3)))
                        .focus_visible(|one| one.border_color(ink))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.state = (!on).then_some(state);
                            this.only = None;
                            this.task = None;
                            this.pending_limit = PENDING;
                            cx.notify();
                        }))
                })
                .when(on, |one| one.border_color(color))
                .child(
                    row()
                        .gap(px(6.))
                        .child(div().size(px(8.)).rounded_full().bg(color))
                        .child(
                            div()
                                .text_size(px(20.))
                                .line_height(px(26.))
                                .font_weight(FontWeight::BOLD)
                                .child(grouped(count as i64)),
                        ),
                )
                .child(
                    div()
                        .max_w_full()
                        .truncate()
                        .text_size(px(12.))
                        .line_height(px(18.))
                        .child(ows_ui::cut::cut(name)),
                )
                .named(format!("state {}", state.id()))
        });
        face.child(
            row()
                .flex_none()
                .w_full()
                .gap(px(8.))
                .children(legend.collect::<Vec<_>>()),
        )
    }

    /// What leads to a place that has nothing to show yet.
    pub(crate) fn draw_way(
        &self,
        name: &'static str,
        icon: &str,
        tone: gpui::Hsla,
        words: [SharedString; 2],
        to: &str,
        cx: &Context<Self>,
    ) -> gpui::Stateful<Div> {
        let [title, hint] = words;
        line(name, to, cx)
            .min_h(px(56.))
            .child(soft_tile(icon, tone, 32., cx))
            .child(copy(title, Some(hint), cx))
            .child(arrow(cx))
            .named(name)
    }
}

/// What stands before something that waits: an empty circle for a to-do, and a tick only where it is done.
fn mark(kind: Kind, is_done: bool, cx: &gpui::App) -> impl IntoElement {
    let paint = cx.paint();
    let (icon, ink) = match kind {
        Kind::Tasks if is_done => ("check_circle", paint.success),
        Kind::Tasks => ("radio_button_unchecked", paint.on_surface_variant),
        kind => (kind.icon(), paint.on_surface_variant),
    };
    symbol(icon).size(px(20.)).flex_none().text_color(ink)
}

/// A half circle of short strokes, each in the color of the share it falls into.
fn ticks(bounds: Bounds<Pixels>, parts: &[(f32, Hsla)], none: Hsla, window: &mut Window) {
    const TICKS: usize = 51;
    const LONG: f32 = 15.;
    let middle = point(bounds.center().x, bounds.bottom() - px(3.));
    let far = (bounds.size.width / 2.).as_f32() - 2.;
    for at in 0..TICKS {
        let along = at as f32 / (TICKS - 1) as f32;
        let mut end = 0.;
        let part = parts.iter().find(|(share, _)| {
            end += share;
            along <= end
        });
        let color = part.or(parts.last()).map_or(none, |(_, color)| *color);
        let turn = std::f32::consts::PI * (1. - along);
        let away = |far: f32| middle + point(px(far * turn.cos()), px(-far * turn.sin()));
        let mut path = PathBuilder::stroke(px(3.5));
        path.move_to(away(far - LONG));
        path.line_to(away(far));
        if let Ok(path) = path.build() {
            window.paint_path(path, color);
        }
    }
}
