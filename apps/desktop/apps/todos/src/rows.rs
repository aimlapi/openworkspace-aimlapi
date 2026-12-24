//! The to-dos in the middle: a line for each, with what is known of it at the right, and over them the line that adds.
//! Beside an open to-do there is less room, and what is known stands under the title.

use crate::{
    Place, Todos,
    filter::{day_of, due_text, plan_text},
};
use gpui::{
    AnyElement, App, Context, Div, Focusable, FontWeight, IntoElement, Role, SharedString, Window,
    div, prelude::*, px,
};
use gpui_component::{button::ButtonVariants, input::Input, scroll::ScrollableElement};
use ows_api::todos::{
    ItemConfirm, ItemConfirmInput, ItemDismiss, ItemDismissInput, item_list::Item,
};
use ows_ui::{
    Calls, Loaded, Named, Paints, When, Words, Workspace,
    parts::{
        SIDE, column, empty, failed, glyph, icon_button, quiet, row, small_button, symbol,
        waiting_rows,
    },
};
use std::collections::BTreeMap;

/// How wide the rail of the apps is.
const RAIL: f32 = 70.;
/// How wide the list is at least where what is known stands in columns.
const COLUMNS: f32 = 860.;
/// How wide the column of due dates is, where none has a time that is longer.
const DUE: f32 = 108.;
/// Where the titles begin: after the circle, in the list as in the line that adds.
const TITLE: f32 = 46.;

/// What is known of a to-do in the columns that all rows share, where one of them has something to say there.
#[derive(Clone, Copy, Default)]
struct Columns {
    who: bool,
    list: bool,
}

/// How a fact stands: the due date on a ground of its own, what is late in its color, and the others as words alone.
#[derive(Clone, Copy, PartialEq)]
enum Weight {
    Words,
    Date,
    Late,
}

/// Something that is known of a to-do.
fn fact(icon: &str, text: impl Into<SharedString>, weight: Weight, cx: &App) -> Div {
    let paint = cx.paint();
    row()
        .relative()
        .min_w_0()
        .h(px(20.))
        .gap(px(4.))
        .text_color(paint.on_surface_variant)
        .text_size(px(12.))
        .line_height(px(18.))
        .when(weight != Weight::Words, |fact| {
            // The same on a row that is chosen or pointed at as on one that is not.
            fact.px(px(6.))
                .rounded(px(4.))
                .bg(paint.on_surface.opacity(0.06))
        })
        .when(weight == Weight::Late, |fact| {
            fact.bg(paint.error_container)
                .text_color(paint.on_error_container)
        })
        .child(symbol(icon).size(px(14.)).flex_none())
        .child(
            div()
                .min_w_0()
                .truncate()
                .child(ows_ui::cut::cut(text.into())),
        )
}

impl Todos {
    fn due(&self, item: &Item, cx: &App) -> Option<Div> {
        let late = item.overdue && item.state != "done";
        let again = item.repeat.is_some();
        let again = again.then(|| symbol("repeat").size(px(14.)));
        let weight = if late { Weight::Late } else { Weight::Date };
        due_text(item, cx).map(|text| fact("event", text, weight, cx).children(again))
    }

    /// When it is planned, and how many of its steps are done.
    fn progress(&self, item: &Item, cx: &App) -> Vec<AnyElement> {
        let mut facts: Vec<AnyElement> = vec![];
        if let Some(text) = plan_text(item, cx) {
            let late = item.planned.as_ref().is_some_and(|plan| plan.after_due);
            let weight = if late && item.state != "done" {
                Weight::Late
            } else {
                Weight::Words
            };
            let said = cx.text_with("todos.plannedAt", &[("when", text.clone().into())]);
            facts.push(
                fact("schedule", text, weight, cx)
                    .id("plan")
                    .aria_label(said)
                    .flex_none()
                    .named(format!("plan {}", item.title))
                    .into_any_element(),
            );
        }
        if item.steps.total > 0 {
            let given = [
                ("done", item.steps.done.into()),
                ("total", item.steps.total.into()),
            ];
            let text = cx.text_with("todos.stepsDone", &given);
            let steps = fact("checklist", text, Weight::Words, cx);
            facts.push(steps.flex_none().into_any_element());
        }
        facts
    }

    /// Whose it is, or who has it now, where that is not the person alone.
    fn who(&self, item: &Item, cx: &App) -> Option<Div> {
        let mine = item.owner.id == Workspace::of(cx).me.user.id;
        let who = match (&item.assigned_by, &item.assigned_to) {
            (Some(by), _) if mine && by.id != item.owner.id => {
                by.name.as_ref().map(|name| ("todos.assignedBy", name))
            }
            (_, Some(to)) if to.id != item.owner.id => {
                to.name.as_ref().map(|name| ("todos.waitsFor", name))
            }
            _ if !mine => item.owner.name.as_ref().map(|name| ("todos.of", name)),
            _ => None,
        };
        who.map(|(text, name)| {
            let text = cx.text_with(text, &[("name", name.into())]);
            fact("person", text, Weight::Words, cx)
        })
    }

    /// The list it is in, where not only that is shown.
    fn listed(&self, item: &Item, cx: &App) -> Option<Div> {
        let listed = matches!(self.place, Place::View(_))
            .then(|| self.list(&item.list))
            .flatten();
        let listed = listed.filter(|list| !list.primary);
        listed.map(|list| fact("list_alt", list.title.clone(), Weight::Words, cx))
    }

    fn draw_tick(&self, item: &Item, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let paint = cx.paint();
        let (icon, label, ink) = if item.state == "done" {
            ("check_circle", "todos.undone", paint.primary)
        } else {
            (
                "radio_button_unchecked",
                "todos.done",
                paint.on_surface_variant,
            )
        };
        let id = item.id.clone();
        icon_button("tick", icon, cx.text(label))
            .icon(glyph(icon).text_color(ink))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.finish(&id, None, window, cx);
            }))
            .named(format!("tick {}", item.title))
    }
    fn draw_star(&self, item: &Item, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let paint = cx.paint();
        let (icon, label, name, ink) = if item.starred {
            ("star-fill", "todos.unstar", "starred", paint.warning)
        } else {
            ("star", "todos.star", "star", paint.on_surface_variant)
        };
        let item = item.clone();
        icon_button("star", icon, cx.text(label))
            .icon(glyph(icon).text_color(ink))
            .named(format!("{name} {}", item.title))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.star(&item, window, cx);
            }))
    }
    /// What somebody else gave the person to do waits until it is taken.
    fn draw_answer(&self, item: &Item, cx: &mut Context<Self>) -> Div {
        let (yes, no) = (item.id.clone(), item.id.clone());
        row()
            .flex_none()
            .gap(px(8.))
            .child(
                small_button("dismiss")
                    .label(cx.text("todos.dismiss"))
                    .on_click(cx.listener(move |_, _, window, cx| {
                        cx.stop_propagation();
                        let input = ItemDismissInput { item: no.clone() };
                        cx.call_in::<ItemDismiss>(window, input, |this, answer, window, cx| {
                            this.took(answer.map(|_| ()), Some("todos.dismissed"), window, cx);
                        });
                    }))
                    .named(format!("dismiss {}", item.title)),
            )
            .child(
                small_button("confirm-item")
                    .primary()
                    .label(cx.text("todos.confirm"))
                    .on_click(cx.listener(move |_, _, window, cx| {
                        cx.stop_propagation();
                        let input = ItemConfirmInput {
                            item: yes.clone(),
                            ..Default::default()
                        };
                        cx.call_in::<ItemConfirm>(window, input, |this, answer, window, cx| {
                            this.took(answer.map(|_| ()), Some("todos.confirmed"), window, cx);
                        });
                    }))
                    .named(format!("confirm {}", item.title)),
            )
    }

    fn draw_row(
        &self,
        item: &Item,
        step: bool,
        columns: Option<Columns>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let paint = cx.paint();
        let done = item.state == "done";
        let pending = item.state == "pending";
        let chosen = self.open.as_ref().is_some_and(|(id, _)| *id == item.id);
        let id = item.id.clone();
        let due = self.due(item, cx);
        let progress = self.progress(item, cx);
        let (who, listed) = (self.who(item, cx), self.listed(item, cx));
        let steps: Vec<_> = if step {
            vec![]
        } else {
            self.steps(&item.id)
                .iter()
                .filter(|step| step.state != "done")
                .map(|step| self.draw_row(step, true, columns, window, cx))
                .collect()
        };
        let notes = item
            .notes
            .clone()
            .filter(|notes| !step && !notes.is_empty());
        let notes = notes.map(|notes| notes.split_whitespace().collect::<Vec<_>>().join(" "));
        let notes = notes.map(|notes| quiet(notes, cx).flex_1().min_w_0().truncate());
        let title = div()
            .w_full()
            .truncate()
            .when(done, |title| {
                title.line_through().text_color(paint.on_surface_variant)
            })
            .child(ows_ui::cut::cut(item.title.clone()));
        let words = column().flex_1().min_w_0().gap(px(2.));
        let is_columns = columns.is_some();
        let (words, beside) = if let Some(columns) = columns {
            // Whose they are and where they are is each read from top to bottom, and the dates end where the stars are.
            let room = self.room(window);
            let column = |shown: bool, share: f32, fact: Option<Div>| {
                let wide = (room * share).clamp(108., 190.);
                shown.then(|| row().flex_none().w(px(wide)).children(fact))
            };
            let beside = row()
                .flex_none()
                .gap(px(16.))
                .children(progress)
                .children(column(columns.who, 0.16, who))
                .children(column(columns.list, 0.13, listed))
                .child(row().flex_none().min_w(px(DUE)).justify_end().children(due));
            let notes = notes.map(|notes| row().w_full().child(notes));
            (words.child(title).children(notes), beside)
        } else {
            let known = progress.into_iter();
            let known = known.chain(who.map(IntoElement::into_any_element));
            let known = known.chain(listed.map(IntoElement::into_any_element));
            let known: Vec<_> = known.collect();
            let known = (!known.is_empty() || notes.is_some()).then(|| {
                row()
                    .w_full()
                    .overflow_hidden()
                    .gap(px(12.))
                    .children(known)
                    .children(notes)
            });
            let beside = row().flex_none().children(due);
            (words.child(title).children(known), beside)
        };
        let label = SharedString::from(item.title.clone());
        let body = row()
            .id(SharedString::from(format!("item {}", item.id)))
            .role(Role::Button)
            .aria_label(label)
            .relative()
            .min_h(px(42.))
            // The ground of a row that is pointed at does not touch that of one that is open.
            .my(px(1.))
            .mx(px(8.))
            .pl(px(if step { 35. } else { 3. }))
            .pr(px(4.))
            .py(px(6.))
            .gap(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .map(|row| {
                if chosen {
                    row.bg(paint.primary_container.opacity(0.7))
                } else {
                    row.hover(|row| row.bg(paint.state_hover))
                }
            })
            .children((!pending).then(|| self.draw_tick(item, cx)))
            .child(words.when(pending, |words| words.pl(px(6.))))
            .child(beside)
            .children(pending.then(|| self.draw_answer(item, cx)))
            .children((!step && !pending).then(|| self.draw_star(item, cx)))
            // A step has no star, and its date stands under the others all the same.
            .children((step && is_columns).then(|| div().flex_none().w(px(28.))))
            .on_click(cx.listener(move |this, _, window, cx| this.look_at(&id, window, cx)))
            .named(format!("item {}", item.title));
        let from = if step { TITLE + 32. } else { TITLE };
        column()
            .flex_none()
            .child(body)
            .child(
                div()
                    .ml(px(if pending { 16. } else { from }))
                    .mr(px(16.))
                    .h(px(1.))
                    .bg(paint.divider_soft),
            )
            .children(steps)
            .into_any_element()
    }

    /// The line that adds one: it lies like the others, and shows a frame while it is written in.
    pub(super) fn draw_add(&self, window: &Window, cx: &Context<Self>) -> Div {
        let paint = cx.paint();
        let writes = self.composer.focus_handle(cx).is_focused(window);
        let field = Input::new(&self.composer).appearance(false);
        div().flex_none().px(px(8.)).pt(px(8.)).child(
            row()
                .id("add")
                .relative()
                .h(px(40.))
                .pl(px(7.))
                .gap(px(1.))
                .rounded(px(6.))
                .border_1()
                .map(|line| {
                    if writes {
                        line.border_color(paint.focus_ring)
                    } else {
                        // It is what is done here most: a field, though a quiet one.
                        line.border_color(gpui::transparent_black())
                            .bg(paint.surface_container)
                            .hover(|line| line.bg(paint.surface_container_high))
                    }
                })
                .child(symbol("add").size(px(20.)).text_color(paint.primary))
                .child(field.text_size(px(14.)))
                .named("add"),
        )
    }

    /// The room for the list beside the rail, the lists and an open to-do.
    fn room(&self, window: &Window) -> f32 {
        let beside = self.open.as_ref().map_or(0., |_| crate::detail::WIDE);
        f32::from(window.viewport_size().width) - RAIL - SIDE - beside
    }

    pub(super) fn draw_list(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        if let Loaded::Failed(error) = &self.items {
            return failed(error, cx.listener(|this, _, _, cx| this.read(cx)), cx)
                .into_any_element();
        }
        if self.items.ready().is_none() {
            return waiting_rows(6).into_any_element();
        }
        let (open, done) = self.shown(cx);
        if open.is_empty() && done.is_empty() {
            let lead = Some(cx.text("todos.emptyLead"));
            let adds = self.may_add().then(|| {
                small_button("empty-add")
                    .icon(symbol("add").min_size(px(16.)))
                    .label(cx.text("todos.add"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.composer.focus_handle(cx).focus(window, cx);
                    }))
                    .named("empty-add")
            });
            return empty("task_alt", cx.text("todos.empty"), lead, cx)
                .children(adds)
                .named("empty")
                .into_any_element();
        }
        let columns = (self.room(window) >= COLUMNS).then(|| {
            let all = open.iter().chain(&done).copied();
            let steps: Vec<_> = all.clone().flat_map(|item| self.steps(&item.id)).collect();
            all.chain(&steps)
                .fold(Columns::default(), |known, item| Columns {
                    who: known.who || self.who(item, cx).is_some(),
                    list: known.list || self.listed(item, cx).is_some(),
                })
        });
        // The views across lists say which day a to-do is for; a list keeps the person's own order.
        let mut groups: BTreeMap<u8, Vec<&Item>> = BTreeMap::new();
        let today = cx.clock().now().date().to_string();
        for item in open {
            let group = match (&self.place, day_of(item)) {
                (Place::View("all" | "assigned" | "shared" | "starred"), Some(day)) => {
                    match day.cmp(&today) {
                        std::cmp::Ordering::Less => 1,
                        std::cmp::Ordering::Equal => 2,
                        std::cmp::Ordering::Greater => 3,
                    }
                }
                (Place::View("all" | "assigned" | "shared" | "starred"), None) => 4,
                _ => 0,
            };
            groups.entry(group).or_default().push(item);
        }
        let mut parts: Vec<AnyElement> = vec![];
        for (group, items) in groups {
            let title = ["", "overdue", "today", "upcoming", "undated"][group as usize];
            if !title.is_empty() {
                parts.push(self.draw_group(title, items.len(), cx).into_any_element());
            }
            let rows = items.into_iter();
            parts.extend(rows.map(|item| self.draw_row(item, false, columns, window, cx)));
        }
        let only_done = self.place == Place::View("done");
        if !done.is_empty() {
            let shown = self.done_shown || only_done;
            if !only_done {
                let label = cx.text_with("todos.completedCount", &[("count", done.len().into())]);
                let arrow = if shown {
                    "keyboard_arrow_down"
                } else {
                    "chevron_right"
                };
                parts.push(
                    row()
                        .id("done")
                        .role(Role::Button)
                        .aria_expanded(shown)
                        .relative()
                        .flex_none()
                        .h(px(32.))
                        .mt(px(12.))
                        .mx(px(8.))
                        .pl(px(6.))
                        .gap(px(8.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.paint().on_surface_variant)
                        .hover(|line| line.bg(cx.paint().state_hover))
                        .child(symbol(arrow).size(px(20.)))
                        .child(label)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.done_shown = !this.done_shown;
                            cx.notify();
                        }))
                        .named("done")
                        .into_any_element(),
                );
            }
            if shown {
                let rows = done.into_iter();
                parts.extend(rows.map(|item| self.draw_row(item, false, columns, window, cx)));
            }
        }
        column()
            .size_full()
            .overflow_y_scrollbar()
            .pt(px(4.))
            .pb(px(24.))
            .children(parts)
            .into_any_element()
    }

    /// Which day the next ones are for, and how many they are.
    fn draw_group(&self, title: &str, many: usize, cx: &App) -> Div {
        let paint = cx.paint();
        let ink = if title == "overdue" {
            paint.error
        } else {
            paint.on_surface
        };
        row()
            .flex_none()
            .px(px(16.))
            .pt(px(16.))
            .pb(px(4.))
            .gap(px(8.))
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(ink)
                    .child(cx.text(&format!("todos.view.{title}"))),
            )
            .child(quiet(many.to_string(), cx))
    }
}
