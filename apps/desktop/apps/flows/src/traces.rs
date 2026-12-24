//! Traces: what one run, decision or call set off, inside the workspace and outside it, in the order it happened.

use crate::{
    draw::{code, head, searched, unread},
    record, words,
};
use gpui::{
    App, AppContext, Context, Div, Entity, FontWeight, IntoElement, Render, Role, SharedString,
    Subscription, Window, div, prelude::*, px,
};
use gpui_component::{
    button::ButtonVariants,
    input::{InputEvent, InputState},
};
use ows_api::automation::{
    TraceList, TraceListInput, TraceTimeline, TraceTimelineInput, TraceTimelineOutput,
    trace_list::Trace, trace_timeline::Span,
};
use ows_ui::{
    Calls, Loaded, Named, Paints, Route, When, Words,
    cards::block,
    open,
    parts::{card, chip, column, failed, quiet, row, small_button, symbol, waiting_rows},
    pieces::{ground, page},
    texts::grouped,
};

/// Which trace is meant: by its own id, by a correlation, or by the run it began with.
#[derive(Clone, Debug, PartialEq)]
pub enum Of {
    Trace(String),
    Correlation(String),
    Run(String),
}

pub struct Traces {
    of: Option<Of>,
    list: Loaded<Vec<Trace>>,
    timeline: Option<Loaded<TraceTimelineOutput>>,
    search: Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

/// A time in the unit it is read best in, rounded to a tenth of it as the page writes it. Nothing below a second.
fn measured(ms: i64) -> Option<(&'static str, String)> {
    let units = [("hours", 3_600_000), ("minutes", 60_000), ("seconds", 1000)];
    let (unit, whole) = units.into_iter().find(|(_, whole)| ms >= *whole)?;
    let tenths = (ms * 10 + whole / 2) / whole;
    Some((unit, format!("{}.{}", grouped(tenths / 10), tenths % 10)))
}
fn long(ms: i64, cx: &App) -> SharedString {
    match measured(ms) {
        Some((unit, count)) => {
            cx.text_with(&format!("flows.took.{unit}"), &[("count", count.into())])
        }
        None => cx.text_with("flows.took.milliseconds", &[("count", ms.into())]),
    }
}

impl Traces {
    pub fn new(of: Option<Of>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = cx.text("flows.trace.searchPlaceholder");
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let subscriptions = vec![
            cx.subscribe(&search, |this, _, event, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.find(cx);
                }
            }),
            cx.follow(&["automation."], Self::read),
        ];
        let mut this = Self {
            of,
            list: Loaded::Waiting,
            timeline: None,
            search,
            _subscriptions: subscriptions,
        };
        this.read(cx);
        this
    }
    fn read(&mut self, cx: &mut Context<Self>) {
        let input = TraceListInput {
            limit: Some(30),
            ..Default::default()
        };
        cx.read::<TraceList>("", input, |this, answer, cx| {
            this.list.take(answer.map(|answer| answer.traces));
            if this.of.is_none()
                && let Some(first) = this.list.ready().and_then(|list| list.first())
            {
                this.show(Of::Trace(first.trace_id.clone()), cx);
            }
        });
        if let Some(of) = self.of.clone() {
            self.show(of, cx);
        }
    }
    pub fn show(&mut self, of: Of, cx: &mut Context<Self>) {
        let mut input = TraceTimelineInput::default();
        match &of {
            Of::Trace(id) => input.trace_id = Some(id.clone()),
            Of::Correlation(id) => input.correlation_id = Some(id.clone()),
            Of::Run(id) => input.flow_run_id = Some(id.clone()),
        }
        if self.of.as_ref() != Some(&of) || self.timeline.is_none() {
            self.timeline = Some(Loaded::Waiting);
        }
        self.of = Some(of.clone());
        cx.call::<TraceTimeline>(input, move |this, answer, cx| {
            if this.of.as_ref() == Some(&of) {
                this.timeline.get_or_insert(Loaded::Waiting).take(answer);
                cx.notify();
            }
        });
        cx.notify();
    }
    /// A trace's id, a whole `traceparent`, or anything else as a correlation.
    fn find(&mut self, cx: &mut Context<Self>) {
        let text = self.search.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return;
        }
        let is_id =
            |text: &str| text.len() == 32 && text.chars().all(|letter| letter.is_ascii_hexdigit());
        let parts: Vec<_> = text.split('-').collect();
        let of = match &parts[..] {
            [only] if is_id(only) => Of::Trace(text),
            ["00", id, _, _] if is_id(id) => Of::Trace((*id).to_owned()),
            _ => Of::Correlation(text),
        };
        self.show(of, cx);
    }

    fn hop(&self, span: &Span, is_last: bool, cx: &Context<Self>) -> Div {
        let paint = cx.paint();
        let plain =
            |text: SharedString| chip(text, paint.surface_container_high, paint.on_surface_variant);
        let name = match span.operation_name.as_str() {
            name if name.starts_with("flow.run.started:") => cx.text("flows.trace.started"),
            name if span.channel == "flow" && name.contains(':') => words::step(name, cx),
            name => name.to_owned().into(),
        };
        let (ground, ink) = if span.status == "error" {
            (paint.error_container, paint.on_error_container)
        } else {
            (paint.success_container, paint.on_success_container)
        };
        let status = cx.text(&format!("flows.trace.status.{}", span.status));
        let class = span.stage_time_class.as_ref();
        let class = class.map(|class| plain(cx.text(&format!("flows.stages.class.{class}"))));
        let failed = span.failure_class.as_ref().map(|class| {
            let words = cx.text(&format!("flows.stages.failure.{class}"));
            chip(words, paint.error_container, paint.on_error_container)
        });
        // The hops hang on one line, in the order they happened.
        let dot = if span.status == "error" {
            paint.error
        } else {
            paint.success
        };
        let rail = column()
            .items_center()
            .w(px(12.))
            .flex_none()
            .child(div().mt(px(6.)).size(px(8.)).rounded_full().bg(dot))
            .when(!is_last, |rail| {
                rail.child(div().mt(px(4.)).w(px(1.)).flex_1().bg(paint.divider))
            });
        let said = column()
            .flex_1()
            .min_w_0()
            .gap(px(4.))
            .pb(px(if is_last { 0. } else { 16. }))
            .child(
                row()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(div().font_weight(FontWeight::MEDIUM).child(name))
                    .child(chip(status, ground, ink))
                    .children(failed)
                    .child(div().flex_1())
                    .children(span.duration_ms.map(|ms| quiet(long(ms, cx), cx))),
            )
            .child(
                row()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(quiet(cx.clock().long(span.started_at), cx))
                    .child(plain(
                        cx.text(&format!("flows.trace.direction.{}", span.direction)),
                    ))
                    .child(plain(
                        cx.text(&format!("flows.trace.channel.{}", span.channel)),
                    ))
                    .children(class)
                    .children(span.external_record.as_ref().map(|record| {
                        let place = record.connection_id.as_ref().zip(record.record_id.as_ref());
                        let place =
                            place.map(|(connection, id)| record::place(connection, id, None));
                        let line = row()
                            .id(SharedString::from(format!("hop {} record", span.id)))
                            .gap(px(4.))
                            .text_size(px(12.))
                            .child(symbol("language").size(px(16.)))
                            .child(record.label.clone());
                        match place {
                            Some(place) => line
                                .role(Role::Link)
                                .cursor_pointer()
                                .text_color(paint.primary)
                                .on_click(move |_, window, cx| open(place.clone(), window, cx)),
                            None => line,
                        }
                    })),
            );
        row().items_stretch().gap(px(12.)).child(rail).child(said)
    }

    fn timeline(&self, whole: &TraceTimelineOutput, cx: &Context<Self>) -> Div {
        let paint = cx.paint();
        let plain =
            |text: SharedString| chip(text, paint.surface_container_high, paint.on_surface_variant);
        let part = |id: &str| block(cx.text(id), None, vec![], cx);
        let hops = [("count", whole.summary.total_spans.into())];
        let hidden = whole.summary.redacted_span_count;
        let stages = whole.summary.by_stage_time_class.iter();
        let stages: Vec<_> = stages
            .filter(|stage| stage.count > 0 || stage.total_duration_ms > 0)
            .map(|stage| {
                let class = cx.text(&format!("flows.stages.class.{}", stage.stage_time_class));
                plain(format!("{class} \u{b7} {}", long(stage.total_duration_ms, cx)).into())
            })
            .collect();
        let drivers = whole.drivers.iter().map(|driver| {
            let system = driver.driver_system_name.clone();
            let system = system.unwrap_or_else(|| cx.text("flows.driver.outsideFallback").into());
            let (by, note) = if driver.driver_kind == "outside" {
                (
                    "flows.driver.drivenByOutside",
                    "flows.driver.outsideBoundaryHint",
                )
            } else {
                (
                    "flows.driver.drivenByWorkspace",
                    "flows.driver.workspaceBoundaryHint",
                )
            };
            let given = [("system", (&system).into())];
            let points = [
                ("flows.driver.startPoint", &driver.start_handover),
                ("flows.driver.endPoint", &driver.end_handover),
            ];
            column()
                .gap(px(6.))
                .px(px(12.))
                .py(px(10.))
                .rounded(px(8.))
                .bg(paint.surface_container_low)
                .child(
                    row()
                        .gap(px(8.))
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .child(cx.text_with(by, &given)),
                        )
                        .child(plain(cx.text(&format!(
                            "flows.driver.state.{}",
                            driver.handover_state
                        )))),
                )
                .child(format!(
                    "{} \u{b7} {}",
                    cx.text(&format!("flows.driver.target.{}", driver.target_kind)),
                    driver.target_id
                ))
                .child(quiet(cx.text_with(note, &given), cx))
                .children(points.into_iter().filter_map(|(label, point)| {
                    let point = point.as_ref()?;
                    Some(quiet(format!("{}: {}", cx.text(label), point.name), cx))
                }))
        });
        let drivers: Vec<_> = drivers.collect();
        let records: Vec<_> = whole
            .external_references
            .iter()
            .map(|record| {
                let field = record.field.as_deref();
                let place = record::place(&record.connection_id, &record.record_id, field);
                row()
                    .id(SharedString::from(format!("record {}", record.id)))
                    .role(Role::Link)
                    .relative()
                    .flex_wrap()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(8.))
                    .mx(px(-12.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|line| line.bg(paint.state_hover))
                    .on_click(move |_, window, cx| open(place.clone(), window, cx))
                    .child(symbol("language").size(px(18.)))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child(record.display_label.clone()),
                    )
                    .child(quiet(record.status_as_of_text.clone(), cx))
                    .named(format!("record {}", record.record_id))
            })
            .collect();
        let last = whole.spans.len().saturating_sub(1);
        let spans = whole.spans.iter().enumerate();
        let spans: Vec<_> = spans
            .map(|(at, span)| self.hop(span, at == last, cx))
            .collect();
        let summary =
            row()
                .flex_wrap()
                .gap(px(6.))
                .child(plain(cx.text_with("flows.trace.hopCount", &hops)))
                .child(plain(long(whole.summary.total_duration_ms, cx)))
                .children(whole.correlation_ids.iter().map(|id| {
                    plain(cx.text_with("flows.trace.correlationChip", &[("id", id.into())]))
                }))
                .when(hidden > 0, |chips| {
                    chips.child(plain(cx.text_with(
                        "flows.trace.redactedCount",
                        &[("count", hidden.into())],
                    )))
                });
        column()
            .relative()
            .gap(px(16.))
            .child(
                card(cx)
                    .relative()
                    .p(px(16.))
                    .gap(px(8.))
                    .child(quiet(cx.text("flows.trace.traceparentLabel"), cx))
                    .child(code(whole.traceparent.clone(), cx))
                    .child(summary)
                    .named(format!("trace {}", whole.trace_id)),
            )
            .child(
                part("flows.trace.hopsHeading")
                    .child(column().children(spans))
                    .when(whole.spans.is_empty(), |body| {
                        body.child(quiet(cx.text("flows.trace.noHops"), cx))
                    }),
            )
            .when(!stages.is_empty(), |body| {
                let stages = row().flex_wrap().gap(px(6.)).children(stages);
                body.child(part("flows.trace.stageBreakdown").child(stages))
            })
            .when(!drivers.is_empty(), |body| {
                body.child(part("flows.trace.driversHeading").children(drivers))
            })
            .when(!records.is_empty(), |body| {
                body.child(part("flows.trace.externalRefsHeading").children(records))
            })
            .named("timeline")
    }
}

impl Render for Traces {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let open_id = match &self.timeline {
            Some(Loaded::Ready(timeline)) => timeline.trace_id.clone(),
            _ => String::new(),
        };
        let recent = self.list.ready().cloned().unwrap_or_default();
        let recent: Vec<_> = recent
            .into_iter()
            .map(|trace| {
                let route = Route::of(["flows", "traces", &trace.trace_id]);
                let failed = trace.status == "error";
                let hops = [("count", trace.span_count.into())];
                let said = format!(
                    "{} \u{b7} {}",
                    cx.text_with("flows.trace.hopCount", &hops),
                    long(trace.total_duration_ms, cx)
                );
                row()
                    .id(SharedString::from(format!("trace {}", trace.trace_id)))
                    .relative()
                    .gap(px(10.))
                    .px(px(8.))
                    .min_h(px(48.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .map(|line| {
                        if trace.trace_id == open_id {
                            line.bg(paint.item_highlight)
                        } else {
                            line.hover(|line| line.bg(paint.state_hover))
                        }
                    })
                    .on_click(move |_, window, cx| open(route.clone(), window, cx))
                    .child(
                        symbol(if failed { "error" } else { "check_circle" })
                            .size(px(18.))
                            .text_color(if failed { paint.error } else { paint.success }),
                    )
                    .child(
                        column()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .child(ows_ui::cut::cut(cx.clock().long(trace.started_at))),
                            )
                            .child(quiet(said, cx)),
                    )
                    .named("trace")
            })
            .collect();
        let body = match &self.timeline {
            Some(Loaded::Ready(timeline)) => self.timeline(timeline, cx).into_any_element(),
            Some(Loaded::Waiting) => waiting_rows(5).into_any_element(),
            Some(Loaded::Failed(error)) => {
                let again = cx.listener(|this, _, _, cx| this.read(cx));
                unread(error, "flows.gone.trace", again, cx).into_any_element()
            }
            None => match &self.list {
                Loaded::Failed(error) => {
                    let again = cx.listener(|this, _, _, cx| this.read(cx));
                    failed(error, again, cx).into_any_element()
                }
                Loaded::Waiting => waiting_rows(5).into_any_element(),
                Loaded::Ready(_) => quiet(cx.text("flows.trace.empty"), cx).into_any_element(),
            },
        };
        let head = head(
            cx.text("flows.nav.traces"),
            vec![
                searched("trace-search", &self.search, cx).into_any_element(),
                small_button("open-trace")
                    .primary()
                    .label(cx.text("flows.trace.searchButton"))
                    .on_click(cx.listener(|this, _, _, cx| this.find(cx)))
                    .named("open-trace")
                    .into_any_element(),
            ],
            cx,
        );
        let list = (!recent.is_empty()).then(|| {
            column()
                .id("recent-traces")
                .w(px(272.))
                .flex_none()
                .h_full()
                .overflow_y_scroll()
                .p(px(8.))
                .gap(px(2.))
                .border_r_1()
                .border_color(paint.divider)
                .child(
                    quiet(cx.text("flows.trace.recentList"), cx)
                        .px(px(8.))
                        .py(px(6.)),
                )
                .children(recent)
        });
        let body = column()
            .gap(px(16.))
            .child(quiet(cx.text("flows.trace.lead"), cx))
            .child(body);
        column().size_full().child(head).child(
            row()
                .items_stretch()
                .flex_1()
                .min_h_0()
                .children(list)
                .child(
                    ground(cx).child(
                        div()
                            .id("page")
                            .size_full()
                            .overflow_y_scroll()
                            .child(page(760.).child(body)),
                    ),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_written_as_the_page_writes_it() {
        assert_eq!(measured(999), None);
        for (ms, unit, count) in [
            (1000, "seconds", "1.0"),
            (1249, "seconds", "1.2"),
            (1250, "seconds", "1.3"),
            (90_000, "minutes", "1.5"),
            (4_444_200_000, "hours", "1,234.5"),
        ] {
            assert_eq!(measured(ms), Some((unit, count.to_owned())), "{ms} ms");
        }
    }
}
