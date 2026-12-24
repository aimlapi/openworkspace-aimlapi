//! What flows ask the person to decide, and what their flows did lately.

use crate::{
    choose::{Offer, choose},
    draw::{head, listed, state},
    flow::{Flow, Plain, ended},
};
use gpui::{
    Context, Div, FontWeight, IntoElement, Render, SharedString, Subscription, Task, Window, div,
    prelude::*, px,
};
use gpui_component::{Disableable, button::ButtonVariants};
use ows_api::automation::{
    DecisionAnswer, DecisionAnswerInput, DecisionList, FlowList, RunList, decision_list::Decision,
    run_list::RunListOutputItem2 as Run,
};
use ows_ui::{
    Calls, Loaded, Named, Paints, Route, When, Words, open,
    parts::{
        chip, column, empty, failed, glyph, icon_button, quiet, row, small_button, toast_problem,
        waiting_rows,
    },
    pick::small_choice_button,
    pieces::{list_head, list_row},
};
use serde_json::json;
use std::time::Duration;

const STATES: [&str; 8] = [
    "",
    "done",
    "failed",
    "waiting",
    "running",
    "queued",
    "cancelled",
    "suppressed",
];

pub struct Activity {
    /// The one flow whose runs are shown, where the editor shows them.
    only: Option<String>,
    flows: Vec<(String, SharedString)>,
    flow: String,
    state: &'static str,
    runs: Loaded<Vec<Run>>,
    decisions: Vec<Decision>,
    answering: Option<String>,
    /// How many of the runs are drawn.
    shown: usize,
    again: Option<Task<()>>,
    _changed: Subscription,
}

impl Activity {
    pub fn new(only: Option<String>, cx: &mut Context<Self>) -> Self {
        let changed = cx.follow(&["automation."], Self::read);
        let mut this = Self {
            flow: only.clone().unwrap_or_default(),
            only,
            flows: vec![],
            state: "",
            runs: Loaded::Waiting,
            decisions: vec![],
            answering: None,
            shown: 40,
            again: None,
            _changed: changed,
        };
        this.read(cx);
        this
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let mut input = json!({ "format": "document", "limit": 100 });
        if !self.flow.is_empty() {
            input["flow"] = self.flow.clone().into();
        }
        if !self.state.is_empty() {
            input["state"] = self.state.into();
        }
        let asked = (self.flow.clone(), self.state);
        let name = format!("{} {}", asked.0, asked.1);
        cx.read::<Plain<RunList>>(&name, input, move |this, answer, cx| {
            // An answer for another choice came too late.
            if asked != (this.flow.clone(), this.state) {
                return;
            }
            let runs = answer.map(|runs| {
                let runs = runs.as_array().cloned().unwrap_or_default();
                runs.into_iter()
                    .filter_map(|run| serde_json::from_value(run).ok())
                    .collect()
            });
            this.runs.take(runs);
            this.watch(cx);
        });
        if self.only.is_some() {
            return;
        }
        cx.read::<Plain<FlowList>>("", json!({ "format": "document" }), |this, answer, _| {
            if let Ok(flows) = answer {
                let flows = Flow::list(flows).into_iter();
                this.flows = flows
                    .map(|flow| (flow.id.clone(), flow.name.clone().into()))
                    .collect();
            }
        });
        cx.read::<DecisionList>("", Default::default(), |this, answer, _| {
            if let Ok(decisions) = answer {
                this.decisions = decisions;
            }
        });
    }
    /// A run tells nothing between its steps, so what is still going is asked for again.
    fn watch(&mut self, cx: &mut Context<Self>) {
        let going = self
            .runs
            .ready()
            .into_iter()
            .flatten()
            .any(|run| !ended(&run.state));
        self.again = going.then(|| {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(2500))
                    .await;
                this.update(cx, Self::read).ok();
            })
        });
    }

    fn answer(&mut self, id: String, approved: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.answering = Some(id.clone());
        cx.notify();
        let input = DecisionAnswerInput {
            id: id.clone(),
            approved,
            note: None,
        };
        cx.call_in::<DecisionAnswer>(window, input, move |this, answer, window, cx| {
            this.answering = None;
            match answer {
                Ok(_) => this.decisions.retain(|decision| decision.id != id),
                Err(error) => toast_problem(&error, window, cx),
            }
            this.read(cx);
            cx.notify();
        });
    }

    fn decisions(&self, cx: &mut Context<Self>) -> Div {
        let (clock, paint) = (cx.clock(), cx.paint());
        let cards: Vec<_> = self
            .decisions
            .iter()
            .map(|decision| {
                let id = decision.id.clone();
                let asked = cx.text_with(
                    "flows.decision.asked",
                    &[
                        ("name", (&decision.asker.name).into()),
                        ("when", clock.long(decision.asked_at as i64).into()),
                    ],
                );
                let until = clock.long(decision.until as i64);
                let until = cx.text_with("flows.decision.until", &[("when", until.into())]);
                let flow = decision
                    .name
                    .clone()
                    .map_or_else(|| cx.text("flows.activity.deleted"), SharedString::from);
                let run = Route::of(["flows", "r", &decision.run]);
                let busy = self.answering.as_ref() == Some(&id);
                let button = |id: &str, yes: bool| {
                    let key = if yes { "approve" } else { "decline" };
                    let of = id.to_owned();
                    let button = small_button(SharedString::from(format!("{key} {id}")))
                        .icon(glyph(if yes { "check" } else { "close" }))
                        .label(cx.text(&format!("flows.decision.{key}")))
                        .disabled(busy)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.answer(of.clone(), yes, window, cx);
                        }));
                    let button = if yes { button.primary() } else { button };
                    button.named(format!("{key} {}", decision.message))
                };
                column()
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(8.))
                    .bg(paint.surface_container_low)
                    .child(
                        row()
                            .gap(px(12.))
                            .child(
                                column()
                                    .flex_1()
                                    .min_w_0()
                                    .gap(px(4.))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::MEDIUM)
                                            .child(decision.message.clone()),
                                    )
                                    .child(
                                        row()
                                            .flex_wrap()
                                            .gap(px(6.))
                                            .text_size(px(12.))
                                            .line_height(px(18.))
                                            .child(
                                                div()
                                                    .id(SharedString::from(format!("run of {id}")))
                                                    .relative()
                                                    .text_color(cx.paint().primary)
                                                    .cursor_pointer()
                                                    .child(flow)
                                                    .on_click(move |_, window, cx| {
                                                        open(run.clone(), window, cx);
                                                    })
                                                    .named("decision-run"),
                                            )
                                            .child(quiet(format!("{asked} \u{b7} {until}"), cx)),
                                    ),
                            )
                            .child(button(&id, true))
                            .child(button(&id, false)),
                    )
            })
            .collect();
        column()
            .gap(px(8.))
            .px(px(16.))
            .pb(px(16.))
            .child(
                div()
                    .text_size(px(15.))
                    .line_height(px(22.))
                    .font_weight(FontWeight::BOLD)
                    .child(cx.text("flows.decision.title")),
            )
            .children(cards)
    }

    fn filters(&self, cx: &mut Context<Self>) -> Div {
        let this = cx.entity();
        let states = STATES.map(|state| {
            let id = if state.is_empty() {
                "flows.activity.allStates".to_owned()
            } else {
                format!("flows.state.{state}")
            };
            (state, cx.text(&id))
        });
        let all = cx.text("flows.activity.allFlows");
        let chosen = self.flows.iter().find(|(id, _)| *id == self.flow);
        let chosen = chosen.map_or_else(|| all.clone(), |(_, name)| name.clone());
        let flows = self.flows.clone();
        let of = this.clone();
        row()
            .flex_wrap()
            .gap(px(8.))
            .when(self.only.is_none(), |filters| {
                filters.child(
                    small_button("activity-flow")
                        .dropdown_caret(true)
                        .label(chosen)
                        .on_click(move |_, window, cx| {
                            let mut offers = vec![Offer::new("", all.clone())];
                            offers.extend(
                                flows
                                    .iter()
                                    .map(|(id, name)| Offer::new(id.clone(), name.clone())),
                            );
                            let of = of.clone();
                            choose(
                                cx.text("flows.activity.flow"),
                                cx.text("flows.choose.search"),
                                offers,
                                move |id, _, cx| {
                                    of.update(cx, |this, cx| {
                                        this.flow = id;
                                        this.runs = Loaded::Waiting;
                                        this.read(cx);
                                        cx.notify();
                                    });
                                },
                                window,
                                cx,
                            );
                        })
                        .named("activity-flow"),
                )
            })
            .child(small_choice_button(
                "activity-state",
                &self.state,
                states.to_vec(),
                move |state, _, cx| {
                    this.update(cx, |this, cx| {
                        this.state = state;
                        this.runs = Loaded::Waiting;
                        this.read(cx);
                        cx.notify();
                    });
                },
            ))
    }
    fn again(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        icon_button("refresh", "refresh", cx.text("flows.activity.refresh"))
            .on_click(cx.listener(|this, _, _, cx| this.read(cx)))
            .named("refresh")
    }

    fn line(&self, run: &Run, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let paint = cx.paint();
        let compact = self.only.is_some();
        let known = self.flows.iter().find(|(id, _)| *id == run.flow);
        let name = run.name.clone().map(SharedString::from);
        let name = name
            .or_else(|| known.map(|(_, name)| name.clone()))
            .unwrap_or_else(|| cx.text("flows.activity.deleted"));
        let route = Route::of(["flows", "r", &run.id]);
        let why = run.error.as_ref().map(|error| error.message.clone());
        let why = why.or_else(|| run.reason.clone().filter(|_| run.state == "waiting"));
        let test = (run.mode == "test").then(|| {
            chip(
                cx.text("flows.run.test"),
                paint.surface_container_high,
                paint.on_surface_variant,
            )
        });
        let actor = run
            .actor
            .as_ref()
            .map(|actor| actor.name.clone())
            .unwrap_or_default();
        let when = cx.clock().long(run.at as i64);
        let state = state(&run.state, cx);
        list_row(SharedString::from(format!("run {}", run.id)), cx)
            .gap(px(16.))
            .on_click(move |_, window, cx| open(route.clone(), window, cx))
            .map(|line| {
                if compact {
                    line.child(state)
                        .children(test)
                        .child(quiet(when, cx).flex_1().min_w_0().truncate())
                } else {
                    line.child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .child(
                                row()
                                    .gap(px(8.))
                                    .child(div().truncate().child(ows_ui::cut::cut(name.clone())))
                                    .children(test),
                            )
                            .children(why.map(|why| quiet(why, cx).truncate())),
                    )
                    .child(row().w(px(110.)).child(state))
                    .child(quiet(actor, cx).w(px(140.)).truncate())
                    .child(quiet(when, cx).w(px(170.)).text_right())
                }
            })
            .named(format!("run {name}"))
    }

    fn body(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let filtered = self.only.is_none() && !self.flow.is_empty() || !self.state.is_empty();
        match &self.runs {
            Loaded::Waiting => waiting_rows(6).into_any_element(),
            Loaded::Failed(error) => {
                failed(error, cx.listener(|this, _, _, cx| this.read(cx)), cx).into_any_element()
            }
            Loaded::Ready(runs) if runs.is_empty() => {
                let (title, lead) = if filtered {
                    ("flows.activity.noMatches", None)
                } else {
                    (
                        "flows.activity.noActivity",
                        Some(cx.text("flows.activity.emptyHint")),
                    )
                };
                empty("history", cx.text(title), lead, cx).into_any_element()
            }
            Loaded::Ready(runs) => {
                let more = runs.len() > self.shown;
                let shown: Vec<_> = runs.iter().take(self.shown).cloned().collect();
                let lines: Vec<_> = shown.iter().map(|run| self.line(run, cx)).collect();
                let heads = self.only.is_none().then(|| {
                    let head = |id: &str| div().child(cx.text(id));
                    list_head(cx)
                        .gap(px(16.))
                        .child(head("flows.activity.flow").flex_1())
                        .child(head("flows.activity.state").w(px(110.)))
                        .child(head("flows.activity.as").w(px(140.)))
                        .child(head("flows.activity.when").w(px(170.)).text_right())
                });
                column()
                    .children(heads)
                    .children(lines)
                    .when(more, |list| {
                        list.child(
                            row().justify_center().p(px(12.)).child(
                                small_button("more-runs")
                                    .label(cx.text("flows.catalog.more"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.shown += 60;
                                        cx.notify();
                                    }))
                                    .named("more-runs"),
                            ),
                        )
                    })
                    .into_any_element()
            }
        }
    }
}

impl Render for Activity {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let filters = self.filters(cx);
        let body = self.body(cx);
        if self.only.is_some() {
            let filters = filters
                .justify_between()
                .pl(px(16.))
                .pr(px(8.))
                .py(px(8.))
                .child(Self::again(cx));
            return column().child(filters).child(body);
        }
        let asks = (!self.decisions.is_empty()).then(|| self.decisions(cx));
        let again = Self::again(cx).into_any_element();
        let head = head(cx.text("flows.nav.activity"), vec![again], cx);
        listed(head, Some(filters), column().children(asks).child(body))
    }
}
