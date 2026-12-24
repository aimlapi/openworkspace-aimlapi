//! The person's flows and those others shared with them: what starts each, how it went last, and whether it is on.

use crate::{
    catalog::{Catalog, Made, Sort},
    choose::{Offer, choose},
    draw::{head, listed, marks, searched, state},
    flow::{self, Flow, Plain},
    home, start, words,
};
use gpui::{
    App, AppContext, Context, Div, Entity, FontWeight, IntoElement, Render, SharedString,
    Subscription, Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable,
    button::ButtonVariants,
    input::{InputEvent, InputState},
};
use ows_api::automation::{FlowList, FlowTurnoff, FlowTurnon};
use ows_ui::{
    Calls, Loaded, Named, Paints, Route, When, Words, Workspace, open,
    parts::{
        column, empty, failed, icon_button, quiet, row, small_button, switch, symbol,
        toast_problem, waiting_rows,
    },
    pick::small_choice_button,
    pieces::{list_head, list_row},
};
use serde_json::{Value, json};
use std::collections::HashMap;

pub struct Mine {
    catalog: Entity<Catalog>,
    flows: Loaded<Vec<Flow>>,
    made: HashMap<String, Made>,
    search: Entity<InputState>,
    status: &'static str,
    starter: Option<crate::model::schedule::Start>,
    app: Option<SharedString>,
    sort: Option<Sort>,
    outside: bool,
    view: &'static str,
    favorites: Vec<String>,
    /// The flows whose switch was pressed and has no answer yet.
    busy: Vec<String>,
    _subscriptions: Vec<Subscription>,
}

const STATUSES: [(&str, &str); 4] = [
    ("", "flows.mine.all"),
    ("draft", "flows.versions.draft"),
    ("on", "flows.editor.on"),
    ("off", "flows.editor.off"),
];
const VIEWS: [(&str, &str); 5] = [
    ("", "flows.mine.views"),
    ("owned", "flows.mine.owned"),
    ("shared", "flows.mine.shared"),
    ("favorites", "flows.catalog.favorites"),
    ("attention", "flows.mine.attention"),
];

fn kept(cx: &App) -> String {
    format!("flows favorites {}", Workspace::of(cx).me.user.id)
}

impl Mine {
    pub fn new(catalog: Entity<Catalog>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = cx.text("flows.mine.search");
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let subscriptions = vec![
            cx.subscribe(&search, |_, _, event, cx| {
                if let InputEvent::Change = event {
                    cx.notify();
                }
            }),
            cx.observe(&catalog, |this, _, cx| this.describe(cx)),
            cx.follow(&["automation."], Self::read),
            flow::follow(None, Self::read, cx),
        ];
        let favorites = Workspace::of(cx)
            .store
            .choice(&kept(cx))
            .unwrap_or_default();
        let mut this = Self {
            catalog,
            flows: Loaded::Waiting,
            made: HashMap::new(),
            search,
            status: "",
            starter: None,
            app: None,
            sort: None,
            outside: false,
            view: "",
            favorites,
            busy: vec![],
            _subscriptions: subscriptions,
        };
        this.read(cx);
        this
    }
    fn read(&mut self, cx: &mut Context<Self>) {
        let input = json!({ "format": "document" });
        cx.read::<Plain<FlowList>>("", input, |this, answer, cx| {
            this.flows.take(answer.map(Flow::list));
            this.describe(cx);
        });
    }
    fn describe(&mut self, cx: &mut Context<Self>) {
        let catalog = self.catalog.read(cx);
        let flows = self.flows.ready().into_iter().flatten();
        self.made = flows
            .map(|flow| (flow.id.clone(), Made::of(&flow.definition, catalog, cx)))
            .collect();
        cx.notify();
    }

    fn fits(&self, flow: &Flow, query: &str, cx: &App) -> bool {
        let me = &Workspace::of(cx).me.user.id;
        let in_view = match self.view {
            "owned" => flow.owner.id == *me,
            "shared" => flow.shared == Some(true),
            "favorites" => self.favorites.contains(&flow.id),
            "attention" => flow.needs_attention(),
            _ => true,
        };
        let Some(made) = self.made.get(&flow.id) else {
            return in_view;
        };
        let catalog = self.catalog.read(cx);
        in_view
            && (self.status.is_empty() || flow.state() == self.status)
            && self.starter.is_none_or(|starter| made.start == starter)
            && self.app.as_ref().is_none_or(|app| made.apps.contains(app))
            && self.sort.is_none_or(|sort| made.sorts.contains(&sort))
            && (!self.outside
                || made
                    .calls
                    .iter()
                    .any(|id| catalog.effect(id) == Some("external")))
            && made.has(&flow.name, query)
    }
    fn is_filtered(&self) -> bool {
        self.starter.is_some()
            || self.app.is_some()
            || self.sort.is_some()
            || self.outside
            || !self.view.is_empty()
            || !self.status.is_empty()
    }
    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.starter, self.app, self.sort) = (None, None, None);
        (self.outside, self.view, self.status) = (false, "", "");
        self.search
            .update(cx, |search, cx| search.set_value("", window, cx));
        cx.notify();
    }

    fn mark(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.favorites.iter().any(|one| one == id) {
            self.favorites.retain(|one| one != id);
        } else {
            self.favorites.push(id.to_owned());
        }
        Workspace::of(cx).store.choose(&kept(cx), &self.favorites);
        cx.notify();
    }

    fn switch(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let flows = self.flows.ready().into_iter().flatten();
        let Some(flow) = flows.into_iter().find(|flow| flow.id == id) else {
            return;
        };
        if !flow.enabled && flow.is_reviewed() {
            return open(Route::of(["flows", "f", id]), window, cx);
        }
        let (on, revision) = (!flow.enabled, flow.draft_revision);
        self.busy.push(id.to_owned());
        cx.notify();
        let done = {
            let id = id.to_owned();
            move |this: &mut Self,
                  answer: ows_ui::Answer<Value>,
                  window: &mut Window,
                  cx: &mut Context<Self>| {
                this.busy.retain(|busy| *busy != id);
                if let Err(error) = answer {
                    // Why it cannot be on is in its checks, which the flow itself shows.
                    toast_problem(&error, window, cx);
                }
                this.read(cx);
                cx.notify();
            }
        };
        if on {
            let input = json!({ "id": id, "revision": revision });
            cx.call_in::<Plain<FlowTurnon>>(window, input, done);
        } else {
            cx.call_in::<Plain<FlowTurnoff>>(window, json!({ "id": id }), done);
        }
    }

    fn line(&self, flow: &Flow, cx: &mut Context<Self>) -> Div {
        let id = flow.id.clone();
        let clock = cx.clock();
        let marked = self.favorites.contains(&id);
        let catalog = self.catalog.read(cx);
        let event = catalog.starts(&flow.definition).cloned();
        let starter = words::starter(
            &flow.definition,
            event.as_ref().map(|event| event.description.as_str()),
            cx,
        );
        let next = flow
            .schedule
            .as_ref()
            .and_then(|schedule| schedule.next.as_ref());
        let next = next.filter(|_| flow.enabled).and_then(|next| {
            let at: jiff::Timestamp = next.at.parse().ok()?;
            let when = clock.long(at.as_millisecond());
            Some(cx.text_with("flows.schedule.nextRow", &[("when", when.into())]))
        });
        let mine = flow.enabled_by.as_ref().map(|by| &by.id) == Some(&Workspace::of(cx).me.user.id);
        let runs = flow.by_hand() && flow.enabled && flow.service.is_none() && mine;
        let name = flow.name.clone();
        let last = flow.last_run.as_ref().map(|run| {
            let route = Route::of(["flows", "r", &run.id]);
            column()
                .id(SharedString::from(format!("last {id}")))
                .relative()
                .items_start()
                .gap(px(1.))
                .cursor_pointer()
                .child(state(&run.state, cx))
                .child(quiet(clock.short(run.at as i64), cx))
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    open(route.clone(), window, cx);
                })
                .named(format!("last {name}"))
        });
        let favorite = cx.text_with("flows.catalog.favorite", &[("name", (&flow.name).into())]);
        let star = icon_button(
            SharedString::from(format!("star {id}")),
            if marked { "star-fill" } else { "star" },
            favorite,
        )
        .on_click(cx.listener({
            let id = id.clone();
            move |this, _, _, cx| {
                cx.stop_propagation();
                this.mark(&id, cx);
            }
        }))
        .named(format!("star {}", flow.name));
        let shared = (flow.shared == Some(true)).then(|| {
            let by = cx.text_with(
                "flows.mine.sharedBy",
                &[("name", (&flow.owner.name).into())],
            );
            quiet(by, cx)
        });
        let on = cx.text_with("flows.mine.toggle", &[("name", (&flow.name).into())]);
        let switch = div()
            .relative()
            .child(
                switch(SharedString::from(format!("on {id}")), cx)
                    .checked(flow.enabled)
                    .accessibility_label(on)
                    .disabled(
                        flow.can_edit != Some(true)
                            || flow.is_reviewed()
                            || self.busy.contains(&id),
                    )
                    .on_click(cx.listener({
                        let id = id.clone();
                        move |this, _: &bool, window, cx| {
                            cx.stop_propagation();
                            this.switch(&id, window, cx);
                        }
                    })),
            )
            .named(format!("on {}", flow.name));
        let run = runs.then(|| {
            let label = cx.text_with("flows.mine.run", &[("name", (&flow.name).into())]);
            let (flow, flow_name) = (flow.clone(), flow.name.clone());
            icon_button(SharedString::from(format!("run {id}")), "play_arrow", label)
                .on_click(move |_, window, cx| {
                    cx.stop_propagation();
                    start::run(&flow, window, cx);
                })
                .named(format!("run {}", flow_name))
        });
        let route = Route::of(["flows", "f", &flow.id]);
        div().child(
            list_row(SharedString::from(format!("flow {}", flow.id)), cx)
                .group("flow")
                .min_h(px(56.))
                .on_click(move |_, window, cx| open(route.clone(), window, cx))
                .child(
                    row()
                        .flex_1()
                        .min_w_0()
                        .gap(px(12.))
                        .child(row().w(px(132.)).child(marks(&flow.definition, 3, 28., cx)))
                        .child(
                            column()
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(ows_ui::cut::cut(flow.name.clone())),
                                )
                                .children(shared),
                        )
                        .child(
                            div()
                                .when(!marked, |star| {
                                    star.opacity(0.)
                                        .group_hover("flow", |star| star.opacity(1.))
                                })
                                .child(star),
                        ),
                )
                .child(
                    column()
                        .w(px(250.))
                        .min_w_0()
                        .child(div().truncate().child(ows_ui::cut::cut(starter)))
                        .children(next.map(|next| quiet(next, cx))),
                )
                .child(div().w(px(130.)).children(last))
                .child(
                    row()
                        .w(px(150.))
                        .justify_end()
                        .gap(px(8.))
                        .child(quiet(cx.text(flow.state_words()), cx))
                        .children(run)
                        .child(switch),
                )
                .named(format!("flow {}", flow.name)),
        )
    }

    fn notices(&self, cx: &App) -> Vec<Div> {
        let paint = cx.paint();
        let flows = self.flows.ready().into_iter().flatten();
        flows
            .filter_map(|flow| {
                let name = (&flow.name).into();
                let said = if let Some(paused) = &flow.paused {
                    let reason = (&paused.reason).into();
                    cx.text_with("flows.mine.paused", &[("name", name), ("reason", reason)])
                } else {
                    let failing = flow.failing.as_ref()?;
                    let message = failing.error.as_ref().map(|error| error.message.clone());
                    cx.text_with(
                        "flows.mine.failing",
                        &[
                            ("name", name),
                            ("count", failing.runs.into()),
                            ("message", message.unwrap_or_default().into()),
                        ],
                    )
                };
                let route = Route::of(["flows", "f", &flow.id]);
                Some(
                    row()
                        .gap(px(10.))
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(8.))
                        .bg(paint.error_container)
                        .text_color(paint.on_error_container)
                        .child(symbol("error").size(px(18.)))
                        .child(div().flex_1().min_w_0().child(said))
                        .child(
                            small_button(SharedString::from(format!("attend {}", flow.id)))
                                .label(cx.text("flows.mine.open"))
                                .on_click(move |_, window, cx| open(route.clone(), window, cx)),
                        ),
                )
            })
            .collect()
    }

    fn filters(&self, cx: &mut Context<Self>) -> Div {
        use crate::model::schedule::Start;
        let this = cx.entity();
        let named = |all: &[(&'static str, &str)]| -> Vec<(&'static str, SharedString)> {
            all.iter()
                .map(|(key, label)| (*key, cx.text(label)))
                .collect()
        };
        let set = |change: fn(&mut Self, &'static str)| {
            let this = this.clone();
            move |value: &'static str, _: &mut Window, cx: &mut App| {
                this.update(cx, |this, cx| {
                    change(this, value);
                    cx.notify();
                });
            }
        };
        let mut starters = vec![(None, cx.text("flows.mine.starters"))];
        starters.extend(Start::ALL.map(|start| (Some(start), cx.text(start.label()))));
        let mut sorts = vec![((None, false), cx.text("flows.mine.steps"))];
        let kinds = Sort::ALL.into_iter().filter(|sort| *sort != Sort::Event);
        sorts.extend(kinds.map(|sort| ((Some(sort), false), cx.text(sort.label()))));
        sorts.push(((None, true), cx.text("flows.mine.external")));
        let mut apps: Vec<_> = self
            .made
            .values()
            .flat_map(|made| made.apps.iter().cloned())
            .collect();
        apps.sort();
        apps.dedup();
        let shown = self
            .app
            .clone()
            .unwrap_or_else(|| cx.text("flows.catalog.apps"));
        let (starter, sort) = (this.clone(), this.clone());
        row()
            .child(small_choice_button(
                "filter-status",
                &self.status,
                named(&STATUSES),
                set(|this, value| this.status = value),
            ))
            .child(small_choice_button(
                "filter-starter",
                &self.starter,
                starters,
                move |value, _, cx| {
                    starter.update(cx, |this, cx| {
                        this.starter = value;
                        cx.notify();
                    });
                },
            ))
            .child(
                small_button("filter-app")
                    .dropdown_caret(true)
                    .label(shown)
                    .on_click(move |_, window, cx| {
                        let title = cx.text("flows.catalog.apps");
                        let mut offers = vec![Offer::new("", title.clone())];
                        offers.extend(
                            apps.iter()
                                .map(|app| Offer::new(app.to_string(), app.clone())),
                        );
                        let this = this.clone();
                        choose(
                            title,
                            cx.text("flows.choose.search"),
                            offers,
                            move |app, _, cx| {
                                this.update(cx, |this, cx| {
                                    this.app = (!app.is_empty()).then(|| app.into());
                                    cx.notify();
                                });
                            },
                            window,
                            cx,
                        );
                    })
                    .named("filter-app"),
            )
            .child(small_choice_button(
                "filter-step",
                &(self.sort, self.outside),
                sorts,
                move |value, _, cx| {
                    sort.update(cx, |this, cx| {
                        (this.sort, this.outside) = value;
                        cx.notify();
                    });
                },
            ))
            .child(small_choice_button(
                "filter-view",
                &self.view,
                named(&VIEWS),
                {
                    let this = cx.entity();
                    move |value, _, cx: &mut App| {
                        this.update(cx, |this, cx| {
                            this.view = value;
                            cx.notify();
                        });
                    }
                },
            ))
            .when(self.is_filtered(), |filters| {
                filters.child(
                    small_button("clear-filters")
                        .ghost()
                        .label(cx.text("flows.activity.clearFilters"))
                        .on_click(cx.listener(|this, _, window, cx| this.clear(window, cx)))
                        .named("clear-filters"),
                )
            })
    }
}

impl Render for Mine {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let head = head(
            cx.text("flows.nav.mine"),
            vec![
                searched("search-flows", &self.search, cx).into_any_element(),
                home::begins(cx).into_any_element(),
            ],
            cx,
        );
        let query = self.search.read(cx).value().to_string();
        let mut narrows = None;
        let body = match &self.flows {
            Loaded::Waiting => waiting_rows(6).into_any_element(),
            Loaded::Failed(error) => {
                failed(error, cx.listener(|this, _, _, cx| this.read(cx)), cx).into_any_element()
            }
            Loaded::Ready(flows) if flows.is_empty() => empty(
                "account_tree",
                cx.text("flows.mine.empty"),
                Some(cx.text("flows.mine.emptyHint")),
                cx,
            )
            .into_any_element(),
            Loaded::Ready(flows) => {
                let shown: Vec<_> = flows
                    .iter()
                    .filter(|flow| self.fits(flow, &query, cx))
                    .cloned()
                    .collect();
                narrows = Some(self.filters(cx));
                let heads = list_head(cx)
                    .child(div().flex_1().child(cx.text("flows.mine.name")))
                    .child(div().w(px(250.)).child(cx.text("flows.mine.starter")))
                    .child(div().w(px(130.)).child(cx.text("flows.mine.lastRun")))
                    .child(
                        div()
                            .w(px(150.))
                            .text_right()
                            .child(cx.text("flows.activity.state")),
                    );
                let notices = self.notices(cx);
                let notices = (!notices.is_empty()).then(|| {
                    column()
                        .px(px(16.))
                        .pb(px(12.))
                        .gap(px(8.))
                        .children(notices)
                });
                let list = if shown.is_empty() {
                    let none = cx.text("flows.catalog.empty");
                    empty("search", none, None, cx).into_any_element()
                } else {
                    let lines: Vec<_> = shown.iter().map(|flow| self.line(flow, cx)).collect();
                    column().child(heads).children(lines).into_any_element()
                };
                column().children(notices).child(list).into_any_element()
            }
        };
        listed(head, narrows, body)
    }
}
