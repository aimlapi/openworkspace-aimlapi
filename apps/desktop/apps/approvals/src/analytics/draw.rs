//! The report itself: its controls, the numbers, the advice and the groups.

use super::{Analytics, FREQUENCIES, GROUPS, Group::*, average, label, ratio};
use crate::model::{Measure, Report};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, SharedString, div, prelude::*, px, relative,
};
use gpui_component::{
    Selectable,
    button::{Button, ButtonVariants},
    tooltip::Tooltip,
};
use jiff::{ToSpan, civil::Date};
use ows_ui::{
    Named, Paints, When, Words,
    money::number,
    parts::{banner, card, column, empty, glyph, icon_button, quiet, row, small_button},
    pick::choice_button,
    pieces::{list_head, soft_tile, tab, tabs},
};

/// How many bars the days take at most. A longer time has several days in each.
const BARS: i32 = 62;

/// How much was asked on each day of the report.
fn draw_days(report: &Report, cx: &App) -> Option<Div> {
    let paint = cx.paint();
    let day = |ms: i64| cx.clock().at(ms).date();
    let (first, last) = (day(report.date_from), day(report.date_to));
    let days = first.until(last).ok()?.get_days() + 1;
    if days < 2 || report.trend.is_empty() {
        return None;
    }
    let step = (days + BARS - 1) / BARS;
    let mut sums = vec![0; ((days + step - 1) / step) as usize];
    for one in &report.trend {
        let Ok(date) = one.id.parse::<Date>() else {
            continue;
        };
        let at = first.until(date).ok()?.get_days() / step;
        if let Some(sum) = usize::try_from(at).ok().and_then(|at| sums.get_mut(at)) {
            *sum += one.total;
        }
    }
    let most = sums.iter().copied().max().unwrap_or(0).max(1);
    let bars = sums.into_iter().enumerate().map(|(at, sum)| {
        let from = first
            .checked_add((at as i32 * step).days())
            .unwrap_or(first);
        let words = format!(
            "{} \u{b7} {}",
            cx.clock().date_of(from),
            number(sum as f64, 0)
        );
        // A day without requests keeps its place on the line.
        let bar = div()
            .w_full()
            .max_w(px(24.))
            .mx_auto()
            .rounded_t(px(4.))
            .map(|bar| {
                if sum == 0 {
                    bar.h(px(2.)).bg(paint.surface_container_highest)
                } else {
                    bar.h(relative(sum as f32 / most as f32)).bg(paint.primary)
                }
            });
        column()
            .id(("day", at))
            .flex_1()
            .min_w_0()
            .h_full()
            .justify_end()
            .rounded(px(4.))
            .hover(|day| day.bg(paint.state_hover))
            .tooltip(move |window, cx| Tooltip::new(words.clone()).build(window, cx))
            .child(bar)
    });
    let bars: Vec<_> = bars.collect();
    Some(
        card(cx)
            .p(px(16.))
            .gap(px(12.))
            .child(
                row()
                    .justify_between()
                    .child(crate::tone::group_title(cx.text("approvals.report.trend")))
                    .child(quiet(number(most as f64, 0), cx)),
            )
            .child(
                row()
                    .h(px(112.))
                    .items_stretch()
                    .gap(px(2.))
                    .border_t_1()
                    .border_b_1()
                    .border_color(paint.divider_soft)
                    .children(bars),
            )
            .child(
                row()
                    .justify_between()
                    .child(quiet(cx.clock().date_of(first), cx))
                    .child(quiet(cx.clock().date_of(last), cx)),
            ),
    )
}

impl Analytics {
    fn draw_controls(&self, report: &Report, cx: &mut Context<Self>) -> Div {
        let count = self.filter.update(cx, |filter, cx| filter.count(cx));
        let word = if count == 0 {
            cx.text("approvals.filter.toggle")
        } else {
            cx.text_with("approvals.filter.count", &[("count", count.into())])
        };
        let days = format!(
            "{} \u{2013} {}",
            cx.clock().date(report.date_from),
            cx.clock().date(report.date_to)
        );
        let presets = (!report.presets.is_empty()).then(|| {
            let mut choices = vec![(String::new(), cx.text("approvals.report.saved"))];
            choices.extend(report.presets.iter().map(|one| {
                let often = FREQUENCIES
                    .iter()
                    .find(|(id, _)| *id == one.frequency)
                    .map_or("approvals.report.off", |(_, word)| word);
                (
                    one.id.clone(),
                    SharedString::from(format!("{} \u{b7} {}", one.name, cx.text(often))),
                )
            }));
            let (this, presets) = (cx.entity(), report.presets.clone());
            let button = choice_button(
                "saved-reports",
                &self.preset,
                choices,
                move |id, window, cx| {
                    this.update(cx, |this, cx| {
                        match presets.iter().find(|one| one.id == id) {
                            Some(preset) => this.take(preset.clone(), window, cx),
                            None => this
                                .filter
                                .clone()
                                .update(cx, |filter, cx| filter.clear(window, cx)),
                        }
                    });
                },
            );
            let remove = (!self.preset.is_empty()).then(|| {
                icon_button(
                    "remove-report",
                    "delete",
                    cx.text("approvals.report.remove"),
                )
                .on_click(cx.listener(|this, _, window, cx| this.remove(window, cx)))
                .named("remove-report")
            });
            row().gap(px(4.)).child(button).children(remove)
        });
        row()
            .flex_wrap()
            .gap(px(12.))
            .child(
                small_button("report-filters")
                    .icon(glyph("filter_list"))
                    .label(word)
                    .selected(self.open)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open = !this.open;
                        cx.notify();
                    }))
                    .named("report-filters"),
            )
            .child(div().flex_1().child(quiet(days, cx)))
            .children(presets)
    }

    fn draw_numbers(&self, total: &Measure, cx: &App) -> Div {
        let paint = cx.paint();
        let count = |value: i64| SharedString::from(number(value as f64, 0));
        // What is late is red only while something is.
        let late = if total.overdue > 0 {
            paint.error
        } else {
            paint.on_surface_variant
        };
        let numbers = [
            ("total", "approval", paint.primary, count(total.total)),
            ("pending", "schedule", paint.warning, count(total.pending)),
            ("overdue", "event_busy", late, count(total.overdue)),
            ("average", "tune", paint.success, average(total, cx)),
        ];
        let cards = numbers.map(|(word, icon, color, value)| {
            card(cx)
                .flex_1()
                .min_w(px(180.))
                .flex_row()
                .items_center()
                .gap(px(12.))
                .p(px(16.))
                .child(soft_tile(icon, color, 40., cx))
                .child(
                    column()
                        .min_w_0()
                        .child(quiet(cx.text(&format!("approvals.report.{word}")), cx))
                        .child(
                            div()
                                .truncate()
                                .text_size(px(20.))
                                .line_height(px(28.))
                                .font_weight(FontWeight::BOLD)
                                .child(ows_ui::cut::cut(value)),
                        ),
                )
        });
        row()
            .items_stretch()
            .flex_wrap()
            .gap(px(16.))
            .children(cards)
    }
    /// What stands out: the step with the most that is late, and the template that comes back most.
    fn draw_advice(&self, report: &Report, cx: &App) -> Option<Div> {
        let late = report
            .stages
            .iter()
            .filter(|row| row.overdue > 0)
            .max_by_key(|row| row.overdue)
            .map(|row| {
                let step = label(row, Stages, cx);
                cx.text_with(
                    "approvals.author.backlog",
                    &[
                        ("step", step.as_ref().into()),
                        ("count", row.overdue.into()),
                    ],
                )
            });
        let back = report
            .templates
            .iter()
            .filter(|row| row.returned > 0)
            .max_by_key(|row| row.returned)
            .map(|row| {
                let template = label(row, Templates, cx);
                cx.text_with(
                    "approvals.author.returns",
                    &[
                        ("template", template.as_ref().into()),
                        ("count", row.returned.into()),
                    ],
                )
            });
        let words: Vec<_> = late.into_iter().chain(back).collect();
        (!words.is_empty()).then(|| {
            column()
                .gap(px(6.))
                .child(
                    div()
                        .font_weight(FontWeight::MEDIUM)
                        .child(cx.text("approvals.author.insights")),
                )
                .children(words.into_iter().map(|words| banner("info", words, cx)))
        })
    }

    fn draw_lines(&self, report: &Report, cx: &mut Context<Self>) -> AnyElement {
        let paint = cx.paint();
        let rows = report.group(self.group);
        if rows.is_empty() {
            return empty("bar_chart", cx.text("approvals.report.empty"), None, cx)
                .into_any_element();
        }
        let most = rows.iter().map(|row| row.total).max().unwrap_or(1).max(1);
        let cell = |text: SharedString| div().w(px(96.)).flex_none().text_right().child(text);
        let head = ["total", "pending", "rate", "returned", "average"]
            .map(|word| cell(cx.text(&format!("approvals.report.{word}"))));
        let head = list_head(cx)
            .child(div().flex_1().child(cx.text("approvals.report.name")))
            .children(head);
        let lines = rows.iter().enumerate().map(|(at, one)| {
            let name = label(one, self.group, cx);
            let share = if self.group == Categories {
                format!(" \u{b7} {}", ratio(one.total, report.total.total))
            } else {
                String::new()
            };
            let numbers: [SharedString; 5] = [
                format!("{}{share}", number(one.total as f64, 0)).into(),
                number(one.pending as f64, 0).into(),
                ratio(one.overdue, one.pending).into(),
                number(one.returned as f64, 0).into(),
                average(one, cx),
            ];
            let leads = self.group != Stages && one.total > 0;
            let title: AnyElement = if leads {
                let one = one.clone();
                row()
                    .child(
                        Button::new(("line", at))
                            .link()
                            .label(name.clone())
                            .on_click(cx.listener(move |this, _, _, cx| this.follow_line(&one, cx)))
                            .named(format!("line {name}")),
                    )
                    .into_any_element()
            } else {
                div()
                    .truncate()
                    .child(ows_ui::cut::cut(name))
                    .into_any_element()
            };
            let bar = div()
                .h(px(4.))
                .w_full()
                .max_w(px(360.))
                .rounded_full()
                .bg(paint.surface_container_high)
                .child(
                    div()
                        .h_full()
                        .rounded_full()
                        .bg(paint.primary)
                        .w(relative(one.total as f32 / most as f32)),
                );
            row()
                .gap(px(12.))
                .px(px(16.))
                .py(px(10.))
                .when(at > 0, |line| {
                    line.border_t_1().border_color(paint.divider_soft)
                })
                .hover(|line| line.bg(paint.state_hover))
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .gap(px(6.))
                        .child(title)
                        .child(bar),
                )
                .children(numbers.map(cell))
        });
        let lines: Vec<_> = lines.collect();
        column().child(head).children(lines).into_any_element()
    }

    pub(super) fn draw_report(&self, report: &Report, cx: &mut Context<Self>) -> Div {
        let groups = GROUPS.map(|(group, word)| {
            tab(word, cx.text(word), self.group == group, cx)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.group = group;
                    cx.notify();
                }))
                .named(word.trim_start_matches("approvals.report."))
        });
        let hint = if self.group == Stages {
            "approvals.report.stageHint"
        } else {
            "approvals.report.drill"
        };
        column()
            .gap(px(16.))
            .when(self.busy, |old| old.opacity(0.6))
            .child(self.draw_controls(report, cx))
            .children(self.open.then(|| self.filter.clone()))
            .child(self.draw_numbers(&report.total, cx))
            .children(self.draw_advice(report, cx))
            .children(draw_days(report, cx))
            .child(
                card(cx)
                    .overflow_hidden()
                    .child(tabs(cx).children(groups))
                    .child(self.draw_lines(report, cx))
                    .child(
                        column()
                            .px(px(16.))
                            .py(px(12.))
                            .gap(px(2.))
                            .border_t_1()
                            .border_color(cx.paint().divider_soft)
                            .child(quiet(cx.text(hint), cx))
                            .child(quiet(cx.text("approvals.report.note"), cx)),
                    ),
            )
    }
}
