//! What a list shows: its head, its sums, its lines and what was chosen of them.

use super::{Inbox, place, stages, state_chip};
use crate::{decide, model::HubItem, tone::due};
use gpui::{AnyElement, App, Context, Div, FontWeight, SharedString, div, prelude::*, px};
use gpui_component::{Disableable, Selectable, button::ButtonVariants, checkbox::Checkbox};
use ows_ui::{
    Loaded, Named, Paints, When, Words,
    formatted::unformatted,
    money::money,
    open,
    parts::{
        Pressed, button, column, empty, failed, glyph, heading, icon_button, main_head, quiet, row,
        small_button, symbol, waiting_rows,
    },
    people::person,
    pieces::{list_head, list_row},
};
use std::collections::BTreeSet;

/// How wide the columns of the list are.
const AMOUNT: f32 = 128.;
const DUE: f32 = 184.;
const STATE: f32 = 72.;
const CHANGED: f32 = 64.;
const DECIDES: f32 = 156.;
/// From the amounts to the times, and to the words of a time behind its icon.
const APART: f32 = 40.;
const BEHIND: f32 = 20.;

impl Inbox {
    pub(super) fn draw_head(&self, cx: &mut Context<Self>) -> Div {
        let title = if self.records {
            cx.text("approvals.records")
        } else {
            cx.text(&format!("approvals.view.{}", self.view))
        };
        let count = self.filter.update(cx, |filter, cx| filter.count(cx));
        let label = if count > 0 {
            cx.text_with("approvals.filter.count", &[("count", count.into())])
        } else {
            cx.text("approvals.filter.toggle")
        };
        let choosing = self.chosen.is_some();
        let joins = self.items().iter().any(decide::joins);
        main_head(cx)
            .child(div().flex_1().min_w_0().child(heading(title)))
            .children((joins || choosing).then(|| {
                icon_button(
                    "choose-several",
                    "checklist",
                    cx.text("approvals.batch.choose"),
                )
                .selected(choosing)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.chosen = if this.chosen.is_some() {
                        None
                    } else {
                        Some(BTreeSet::new())
                    };
                    cx.notify();
                }))
                .named("choose-several")
            }))
            .child(
                icon_button("filters", "filter_list", label)
                    .selected(self.narrowing || count > 0)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.narrowing = !this.narrowing;
                        cx.notify();
                    }))
                    .named("filters"),
            )
            // Beside an open request there is no room for it, and the plus over the lists leads there as well.
            .children((!self.records && self.open.is_none()).then(|| {
                small_button("begin-request")
                    // While several are chosen, what is done with them is the one thing to do.
                    .when(!choosing, |button| button.primary())
                    .icon(glyph("add"))
                    .label(cx.text("approvals.nav.newRequest"))
                    .on_click(|_, window, cx| open(place("new"), window, cx))
                    .named("begin-request")
            }))
    }

    /// Whether the lines differ by their state. What waits for the person is all in the same.
    fn states(&self) -> bool {
        self.records || self.view != "awaiting_me"
    }

    /// How many of each there are on this page, and how long they took.
    pub(super) fn draw_sums(&self, cx: &App) -> Option<Div> {
        let items = self.items();
        if items.is_empty() {
            return None;
        }
        let now = cx.clock().now().timestamp().as_millisecond();
        let pending = items.iter().filter(|item| item.status == "pending").count();
        let overdue =
            |item: &&HubItem| item.status == "pending" && item.due_at.is_some_and(|due| due < now);
        let overdue = items.iter().filter(overdue).count();
        let took: Vec<_> = items
            .iter()
            .filter_map(|item| Some(item.completed_at? - item.created_at))
            .collect();
        let given = [
            ("count", items.len().into()),
            ("pending", pending.into()),
            ("overdue", overdue.into()),
            ("resolved", took.len().into()),
        ];
        let average = (!took.is_empty()).then(|| {
            let minutes = took.iter().sum::<i64>() / took.len() as i64 / 60_000;
            quiet(
                cx.text_with("approvals.batch.time", &[("minutes", minutes.into())]),
                cx,
            )
        });
        let records = self
            .records
            .then(|| quiet(cx.text("approvals.recordsHint"), cx));
        Some(
            row()
                .flex_none()
                .flex_wrap()
                .min_h(px(36.))
                .gap_x(px(16.))
                .px(px(16.))
                .py(px(8.))
                .border_t_1()
                .border_color(cx.paint().divider_soft)
                .child(quiet(cx.text_with("approvals.batch.counts", &given), cx))
                .children(average)
                .children(records),
        )
    }

    pub(super) fn draw_pages(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.page == 0 && !self.more {
            return None;
        }
        let turn =
            |id: &'static str, icon, label: &str, by: i64, on: bool, cx: &mut Context<Self>| {
                icon_button(id, icon, cx.text(label))
                    .disabled(!on)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.page += by;
                        this.renew(cx);
                    }))
                    .named(id)
            };
        let number = cx.text_with("approvals.page.number", &[("page", (self.page + 1).into())]);
        Some(
            row()
                .flex_none()
                .justify_center()
                .gap(px(8.))
                .py(px(6.))
                .child(turn(
                    "page-before",
                    "chevron_left",
                    "approvals.page.previous",
                    -1,
                    self.page > 0,
                    cx,
                ))
                .child(quiet(number, cx))
                .child(turn(
                    "page-after",
                    "chevron_right",
                    "approvals.page.next",
                    1,
                    self.more,
                    cx,
                )),
        )
    }

    /// Who asks, by what, and for what is asked: what a line says under its title.
    fn words(item: &HubItem, narrow: bool, cx: &App) -> String {
        let mut words = vec![item.requester.name.clone()];
        words.extend(item.template_name.clone());
        words.extend(
            item.current_step_label
                .clone()
                .filter(|_| item.status == "pending" && !narrow),
        );
        if item.kind != "template" {
            words.push(
                cx.text(&format!("approvals.subject.{}", item.kind))
                    .to_string(),
            );
        }
        if let Some(version) = item.file_version_number {
            words.push(
                cx.text_with("approvals.fileVersion", &[("version", version.into())])
                    .to_string(),
            );
        }
        let summary = item.summary.as_deref().map(unformatted);
        words.extend(
            summary.filter(|text| !narrow && !text.is_empty() && item.template_name.is_none()),
        );
        words.join(" \u{b7} ")
    }

    /// The names over the columns.
    fn draw_columns(&self, decides: bool, cx: &App) -> Div {
        list_head(cx)
            .child(div().flex_1().child(cx.text("approvals.list.request")))
            .child(
                div()
                    .w(px(AMOUNT))
                    .text_right()
                    .child(cx.text("approvals.list.amount")),
            )
            .child(
                div()
                    .w(px(DUE))
                    .pl(px(APART + BEHIND))
                    .child(cx.text("approvals.list.due")),
            )
            .when(self.states(), |head| {
                head.child(div().w(px(STATE)).child(cx.text("approvals.filter.state")))
            })
            .child(
                div()
                    .w(px(CHANGED))
                    .text_right()
                    .child(cx.text("approvals.list.changed")),
            )
            .when(decides, |head| head.child(div().w(px(DECIDES))))
    }

    fn draw_tick(&self, item: &HubItem, cx: &mut Context<Self>) -> Option<AnyElement> {
        let chosen = self.chosen.as_ref()?;
        let (id, on) = (item.id.clone(), chosen.contains(&item.id));
        Some(
            div()
                .relative()
                .when(!decide::joins(item), |tick| tick.invisible())
                .child(Checkbox::new("choose").checked(on))
                .id("tick")
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.toggle(&id, cx);
                }))
                .named(format!("choose {}", item.title))
                .into_any_element(),
        )
    }

    /// The two answers at the end of a line, in one column: of one shape, and each in its color.
    fn draw_decides(&self, item: &HubItem, cx: &mut Context<Self>) -> Div {
        let button = |approve: bool, cx: &mut Context<Self>| {
            let (id, word) = if approve {
                ("approve", "approvals.action.approve")
            } else {
                ("decline", "approvals.action.decline")
            };
            let item = item.clone();
            let name = format!("{id} {}", item.title);
            let paint = cx.paint();
            small_button(id)
                .disabled(self.busy)
                .label(cx.text(word))
                .text_color(if approve { paint.primary } else { paint.error })
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.ask_decision(item.clone(), approve, window, cx);
                }))
                .named(name)
        };
        row()
            .flex_none()
            .w(px(DECIDES))
            .justify_end()
            .gap(px(8.))
            .when(item.can_decide && self.chosen.is_none(), |acts| {
                acts.child(button(false, cx)).child(button(true, cx))
            })
    }

    fn draw_line(&self, item: &HubItem, decides: bool, cx: &mut Context<Self>) -> AnyElement {
        let paint = cx.paint();
        // Beside an open request, and in a small window, a line has no columns.
        let beside = self.open.is_some();
        let narrow = beside || !self.roomy;
        let open = self.open.as_deref() == Some(&item.id);
        let line = list_row(SharedString::from(format!("{} {}", item.kind, item.id)), cx)
            .aria_label(item.title.clone())
            .py(px(10.))
            .when(beside, |line| {
                line.items_start()
                    .mx(px(8.))
                    .px(px(8.))
                    .gap(px(8.))
                    .rounded(px(6.))
                    .border_0()
            })
            .when(open, |line| line.bg(paint.primary_container));
        if let Some(progress) = &item.progress_only {
            // All of them have the same title, so the beginning of its number tells one from another.
            let number: String = item.id.chars().take(8).collect();
            return line
                .cursor_default()
                .child(symbol("lock").size(px(20.)))
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .gap(px(4.))
                        .child(
                            div()
                                .truncate()
                                .child(ows_ui::cut::cut(format!("{} \u{b7} {number}", item.title))),
                        )
                        .child(stages(progress, cx).max_w(px(240.)))
                        .child(quiet(cx.text("approvals.progress.private"), cx)),
                )
                .named(format!("private {}", item.title))
                .into_any_element();
        }
        // On the ground of the chosen line the quiet color is too weak to read.
        let soft = if open {
            paint.on_surface
        } else {
            paint.on_surface_variant
        };
        let small = |words: SharedString| {
            div()
                .truncate()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(soft)
                .child(ows_ui::cut::cut(words))
        };
        let waits = item.due_at.filter(|_| item.status == "pending");
        let sum = item.amount.map(|sum| {
            div()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(ows_ui::cut::cut(money(sum, item.currency.as_deref(), cx)))
        });
        let title = div()
            .min_w_0()
            .truncate()
            .font_weight(FontWeight::MEDIUM)
            .child(ows_ui::cut::cut(item.title.clone()));
        let changed = small(cx.short(item.updated_at).into()).flex_none();
        let words = small(Self::words(item, narrow, cx).into());
        let face = person(
            &item.requester.id,
            item.requester.name.clone(),
            None,
            if beside { 32. } else { 36. },
            cx,
        );
        let opened = item.clone();
        let line = line
            .pressed(paint.focus_ring)
            .children(self.draw_tick(item, cx))
            .child(face);
        let state = self.states().then(|| state_chip(&item.status, cx));
        let says = state.is_some() || sum.is_some() || waits.is_some();
        let line = if narrow {
            line.child(
                column()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(row().gap(px(8.)).child(title.flex_1()).child(changed))
                    .child(words)
                    .children(says.then(|| {
                        row()
                            .pt(px(4.))
                            .gap(px(8.))
                            .children(state)
                            .children(sum.map(|sum| sum.text_size(px(13.))))
                            .child(div().flex_1())
                            .children(waits.map(|at| {
                                let late = at < cx.clock().now().timestamp().as_millisecond();
                                due(at, true, cx)
                                    .flex_none()
                                    .when(open && !late, |due| due.text_color(soft))
                            }))
                    })),
            )
            .children((!beside && decides).then(|| self.draw_decides(item, cx)))
        } else {
            line.child(
                column()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(title)
                    .child(words),
            )
            .child(row().w(px(AMOUNT)).flex_none().justify_end().children(sum))
            .child(
                div()
                    .w(px(DUE))
                    .flex_none()
                    .pl(px(APART))
                    .children(waits.map(|at| due(at, false, cx))),
            )
            .children(self.states().then(|| {
                row()
                    .w(px(STATE))
                    .flex_none()
                    .child(state_chip(&item.status, cx))
            }))
            .child(changed.w(px(CHANGED)).text_right())
            .children(decides.then(|| self.draw_decides(item, cx)))
        };
        line.on_click(cx.listener(move |this, _, window, cx| {
            if this.chosen.is_some() && decide::joins(&opened) {
                return this.toggle(&opened.id.clone(), cx);
            }
            window.focus(&this.focus, cx);
            this.open_item(&opened, window, cx);
        }))
        .named(format!("request {}", item.title))
        .into_any_element()
    }
}

impl Inbox {
    pub(super) fn draw_list(&self, cx: &mut Context<Self>) -> AnyElement {
        match &self.items {
            Loaded::Waiting => waiting_rows(8).into_any_element(),
            Loaded::Failed(error) => {
                let again = cx.listener(|this, _, _, cx| this.renew(cx));
                failed(error, again, cx).into_any_element()
            }
            Loaded::Ready(items) if items.is_empty() => {
                let lead = cx.text("approvals.empty.body");
                empty("approval", cx.text("approvals.empty.title"), Some(lead), cx)
                    .into_any_element()
            }
            Loaded::Ready(items) => {
                let decides = items.iter().any(|item| item.can_decide);
                let lines: Vec<_> = items
                    .iter()
                    .map(|item| self.draw_line(item, decides, cx))
                    .collect();
                let beside = self.open.is_some();
                let list = column()
                    .id("requests")
                    .size_full()
                    .when(beside, |list| list.py(px(8.)).gap(px(2.)))
                    .track_scroll(&self.scroll)
                    .overflow_y_scroll()
                    .children(lines);
                let columns = !beside && self.roomy && self.chosen.is_none();
                column()
                    .size_full()
                    .children(columns.then(|| self.draw_columns(decides, cx)))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .child(list)
                            .named("requests"),
                    )
                    .into_any_element()
            }
        }
    }

    pub(super) fn draw_chosen(&self, cx: &mut Context<Self>) -> Option<Div> {
        let count = self.chosen.as_ref()?.len();
        let approve = cx.text_with("approvals.batch.approve", &[("count", count.into())]);
        Some(
            row()
                .flex_none()
                .flex_row_reverse()
                .gap(px(8.))
                .px(px(16.))
                .py(px(10.))
                .border_t_1()
                .border_color(cx.paint().outline_variant)
                .child(
                    button("approve-chosen")
                        .primary()
                        .label(approve)
                        .loading(self.busy)
                        .disabled(count == 0 || self.busy)
                        .on_click(cx.listener(|this, _, window, cx| this.ask_batch(window, cx)))
                        .named("approve-chosen"),
                )
                .child(
                    button("stop-choosing")
                        .label(cx.text("approvals.action.cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.chosen = None;
                            cx.notify();
                        }))
                        .named("stop-choosing"),
                ),
        )
    }
}
