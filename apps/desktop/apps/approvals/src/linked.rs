//! Requests that stand behind another one: finding them, and reading one without leaving where it is linked.

use crate::{
    answers,
    model::{HubItem, HubList, Request, RequestGet},
};
use gpui::{
    App, AppContext, Context, Entity, IntoElement, Render, Role, SharedString, Subscription,
    Window, div, prelude::*, px,
};
use gpui_component::{
    WindowExt,
    button::ButtonVariants,
    input::{InputEvent, InputState},
};
use ows_api::approvals as api;
use ows_ui::{
    Calls, Loaded, Named, Paints, Route, When, Words,
    money::money,
    open,
    parts::{
        Ask, Pressed, button, column, empty, failed, heading, icon_button, input, quiet, row,
        symbol, toast_problem, waiting_rows,
    },
    pick::choice_button,
};
use std::time::Duration;

const PAGE: i64 = 25;

pub struct Linked {
    input: Entity<InputState>,
    state: Option<&'static str>,
    found: Loaded<Vec<HubItem>>,
    more: bool,
    chosen: Vec<String>,
    without: Vec<String>,
    turn: usize,
    _heard: Subscription,
}

/// Asks for requests to link.
pub fn ask<V: 'static>(
    without: Vec<String>,
    window: &mut Window,
    cx: &mut Context<V>,
    then: impl Fn(&mut V, Vec<String>, &mut Context<V>) + 'static,
) {
    let list = cx.new(|cx| Linked::new(without, window, cx));
    let (shown, asked, view) = (list.clone(), list.clone(), cx.entity());
    Ask::new(
        cx.text("approvals.materials.link"),
        cx.text("approvals.materials.addLinked"),
    )
    .width(600.)
    .ready(move |cx| !asked.read(cx).chosen.is_empty())
    .open(
        move |_, _| shown.clone().into_any_element(),
        move |_, cx| {
            let chosen = list.read(cx).chosen.clone();
            view.update(cx, |view, cx| then(view, chosen, cx));
            true
        },
        window,
        cx,
    );
}

/// Shows a request over what is open, with a way to its own page.
pub fn show(request: Request, window: &mut Window, cx: &mut App) {
    let id = request.id.clone();
    Ask::new(request.title.clone(), cx.text("approvals.materials.open"))
        .width(620.)
        .open(
            move |_, cx| {
                let words = [
                    cx.text(&format!("approvals.status.{}", request.status))
                        .to_string(),
                    request.requester_name.clone(),
                    cx.clock().date(request.created_at),
                ];
                let steps = request.steps.iter().map(|step| {
                    let state = cx.text(&format!("approvals.stepStatus.{}", step.status));
                    row()
                        .gap(px(8.))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .child(ows_ui::cut::cut(step.label.clone())),
                        )
                        .child(quiet(state, cx))
                });
                column()
                    .id("linked-request")
                    .relative()
                    .gap(px(16.))
                    .max_h(px(420.))
                    .overflow_y_scroll()
                    .child(quiet(words.join(" \u{b7} "), cx))
                    .child(answers::draw(&request, None, cx))
                    .child(heading(cx.text("approvals.detail.chainHeading")))
                    .child(column().gap(px(6.)).children(steps))
                    .named("linked-request")
                    .into_any_element()
            },
            move |window, cx| {
                window.close_all_dialogs(cx);
                open(Route::of(["approvals", &id]), window, cx);
                false
            },
            window,
            cx,
        );
}

impl Linked {
    fn new(without: Vec<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = cx.text("approvals.materials.search");
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let heard = cx.subscribe(&input, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                this.look(cx);
            }
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        let mut this = Self {
            input,
            state: None,
            found: Loaded::Waiting,
            more: false,
            chosen: vec![],
            without,
            turn: 0,
            _heard: heard,
        };
        this.look(cx);
        this
    }
    fn look(&mut self, cx: &mut Context<Self>) {
        self.turn += 1;
        let turn = self.turn;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.turn == turn {
                    this.read(None, cx);
                }
            });
        })
        .detach();
    }
    fn read(&mut self, after: Option<api::hub_list::After>, cx: &mut Context<Self>) {
        let turn = self.turn;
        let words = self.input.read(cx).value().trim().to_owned();
        let on = after.is_some();
        let input = api::HubListInput {
            kind: Some("template".into()),
            state: self.state.map(str::to_owned),
            picker: Some(api::hub_list::Picker {
                query: Some(words),
                after,
            }),
            limit: Some(PAGE),
            ..Default::default()
        };
        cx.call::<HubList>(input, move |this, answer, _| {
            if this.turn != turn {
                return;
            }
            this.more = answer.as_ref().is_ok_and(|answer| answer.has_more);
            match (answer, this.found.ready_mut()) {
                (Ok(answer), Some(found)) if on => found.extend(answer.items),
                (answer, _) => this.found.take(answer.map(|answer| answer.items)),
            }
        });
    }
    /// Shows a request before it is chosen.
    fn look_into(&self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let input = api::RequestGetInput { id };
        cx.call_in::<RequestGet>(window, input, |_, answer, window, cx| match answer {
            Ok(request) => show(request, window, cx),
            Err(error) => toast_problem(&error, window, cx),
        });
    }
    fn draw_item(&self, item: &HubItem, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let paint = cx.paint();
        let on = self.chosen.contains(&item.id);
        let (id, of) = (item.id.clone(), item.id.clone());
        let mut words = vec![
            cx.text(&format!("approvals.status.{}", item.status))
                .to_string(),
            item.requester.name.clone(),
            cx.clock().date(item.created_at),
        ];
        words.extend(
            item.amount
                .map(|sum| money(sum, item.currency.as_deref(), cx).to_string()),
        );
        row()
            .id(SharedString::from(format!("link {}", item.id)))
            .role(Role::CheckBox)
            .relative()
            .flex_none()
            .gap(px(8.))
            .px(px(10.))
            .py(px(8.))
            .rounded(px(6.))
            .pressed(paint.focus_ring)
            .map(|line| {
                if on {
                    line.bg(paint.primary_container)
                        .text_color(paint.on_primary_container)
                } else {
                    line.hover(|line| line.bg(paint.surface_container))
                }
            })
            .child(symbol(if on { "check" } else { "approval" }).size(px(18.)))
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(ows_ui::cut::cut(item.title.clone())))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(12.))
                            .opacity(0.8)
                            .child(ows_ui::cut::cut(words.join(" \u{b7} "))),
                    ),
            )
            .child(
                icon_button(
                    SharedString::from(format!("look {}", item.id)),
                    "visibility",
                    cx.text_with(
                        "approvals.materials.preview",
                        &[("name", item.title.clone().into())],
                    ),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.look_into(of.clone(), window, cx);
                }))
                .named(format!("look {}", item.title)),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                match this.chosen.iter().position(|known| *known == id) {
                    Some(at) => drop(this.chosen.remove(at)),
                    None => this.chosen.push(id.clone()),
                }
                cx.notify();
            }))
            .named(format!("link {}", item.title))
    }
}
impl Render for Linked {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let list = match &self.found {
            Loaded::Waiting => waiting_rows(5).into_any_element(),
            Loaded::Failed(error) => {
                let again = cx.listener(|this, _, _, cx| this.look(cx));
                failed(error, again, cx).into_any_element()
            }
            Loaded::Ready(items) => {
                let shown = items.iter().filter(|item| !self.without.contains(&item.id));
                let lines: Vec<_> = shown.map(|item| self.draw_item(item, cx)).collect();
                if lines.is_empty() {
                    empty("approval", cx.text("approvals.materials.empty"), None, cx)
                        .into_any_element()
                } else {
                    let last = items.last().map(|item| api::hub_list::After {
                        created_at: item.created_at,
                        id: item.id.clone(),
                    });
                    let more = self.more.then(|| {
                        button("load-more")
                            .ghost()
                            .label(cx.text("approvals.materials.loadMore"))
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.read(last.clone(), cx)),
                            )
                            .named("load-more")
                    });
                    column().children(lines).children(more).into_any_element()
                }
            }
        };
        let mut states = vec![(None, cx.text("approvals.filter.all"))];
        states.extend(
            crate::filter::STATES
                .map(|state| (Some(state), cx.text(&format!("approvals.status.{state}")))),
        );
        let this = cx.entity();
        let state = choice_button("link-state", &self.state, states, move |state, _, cx| {
            this.update(cx, |this, cx| {
                this.state = state;
                this.look(cx);
            });
        });
        column()
            .gap(px(8.))
            .child(
                row()
                    .gap(px(8.))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .child(input(&self.input, cx))
                            .named("find-request"),
                    )
                    .child(state),
            )
            .child(
                div()
                    .id("requests-to-link")
                    .h(px(320.))
                    .overflow_y_scroll()
                    .child(list),
            )
    }
}
