//! What the person answers for: the resources they own or manage in every app, and what waits for them there.

use crate::{
    held::{Duty, Held, Source, read},
    rows::{arrow, card, copy, head, line, note, way},
};
use gpui::{
    App, AppContext, Context, Div, Entity, FocusHandle, KeyDownEvent, ScrollHandle, SharedString,
    Stateful, Subscription, Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable,
    button::ButtonVariants,
    input::{InputEvent, InputState},
    menu::{DropdownMenu, PopupMenuItem},
    scroll::ScrollableElement,
};
use ows_ui::{
    Calls, Loaded, Named, Paints, Route, Words, Workspace, open,
    parts::{column, heading, icon_button, main_head, quiet, row, small_button, waiting_rows},
    pieces::{app_color, finder, page, soft_tile},
    texts::grouped,
};

const PAGE: usize = 20;

pub struct Duties {
    focus: FocusHandle,
    scroll: ScrollHandle,
    held: [Loaded<Held>; Source::ALL.len()],
    chosen: Option<Source>,
    limit: usize,
    query: Entity<InputState>,
    turn: usize,
    reading: usize,
    _heard: Vec<Subscription>,
}

impl Duties {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = cx.text("workbench.manage.search");
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let heard = vec![
            cx.subscribe(&query, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.limit = PAGE;
                    cx.notify();
                }
            }),
            cx.follow(
                &[
                    "workspace.request.",
                    "admin.",
                    "organization.",
                    "identity.",
                    "chat.member.",
                ],
                Self::read,
            ),
        ];
        let mut this = Self {
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            held: Default::default(),
            chosen: None,
            limit: PAGE,
            query,
            turn: 0,
            reading: 0,
            _heard: heard,
        };
        this.read(cx);
        this
    }

    pub fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn sources(cx: &App) -> Vec<Source> {
        let mut sources = Source::ALL.to_vec();
        sources.retain(|source| Workspace::of(cx).has(source.face().3));
        sources
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        self.turn += 1;
        let turn = self.turn;
        let me = Workspace::of(cx).me.user.id.clone();
        let sources = Self::sources(cx);
        self.reading = sources.len();
        for source in sources {
            let me = me.clone();
            cx.work(
                move |api| read(source, &me, &api),
                move |this, answer, _| {
                    if this.turn == turn {
                        this.reading -= 1;
                        this.held[source as usize].take(answer);
                    }
                },
            );
        }
        cx.notify();
    }

    fn of(&self, source: Source) -> Option<&Held> {
        self.held[source as usize].ready()
    }

    fn draw_duty(source: Source, duty: &Duty, cx: &App) -> impl IntoElement + use<> {
        let (id, icon, color, _) = source.face();
        let app = cx.text(&format!("workbench.manage.{id}"));
        let under = match (source, duty.detail.is_empty()) {
            (Source::Requests, _) => duty.detail.clone(),
            (_, true) => app.to_string(),
            (_, false) => format!("{app} \u{b7} {}", duty.detail),
        };
        let role = cx.text_with(
            &format!("workbench.manage.{}", duty.role),
            &[("count", duty.count.into())],
        );
        let title = if duty.title.is_empty() {
            cx.text("workbench.untitled")
        } else {
            duty.title.clone().into()
        };
        line(SharedString::from(duty.link.clone()), &duty.link, cx)
            .min_h(px(48.))
            .child(soft_tile(icon, color, 32., cx))
            .child(copy(title.clone(), Some(under.into()), cx))
            .child(quiet(role, cx).flex_none())
            .child(arrow(cx))
            .named(format!("duty {title}"))
    }

    fn draw_filter(&self, shown: &[(Source, usize)], cx: &mut Context<Self>) -> Div {
        let this = cx.entity();
        let chosen = self.chosen;
        let name = |source: Source, cx: &App| cx.text(&format!("workbench.manage.{}", source.id()));
        let label = match chosen {
            Some(source) => name(source, cx),
            None => cx.text("workbench.manage.all"),
        };
        let options: Vec<_> = std::iter::once((None, cx.text("workbench.manage.all")))
            .chain(shown.iter().map(|(source, count)| {
                let app = name(*source, cx);
                let given = [("app", app.to_string().into()), ("count", (*count).into())];
                let label = cx.text_with("workbench.manage.appCount", &given);
                (Some(*source), label)
            }))
            .collect();
        div().relative().named("duty-filter").child(
            small_button("duty-filter")
                .ghost()
                .label(label)
                .accessibility_label(cx.text("workbench.manage.filter"))
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, _| {
                    options.iter().fold(menu, |menu, (source, label)| {
                        let (this, source) = (this.clone(), *source);
                        let (label, read) = (label.clone(), label.clone());
                        let name = format!("app {}", source.map_or("all", Source::id));
                        menu.item(
                            PopupMenuItem::element(move |_, _| {
                                div().relative().child(label.clone()).named(name.clone())
                            })
                            .accessibility_label(read)
                            .checked(source == chosen)
                            .on_click(move |_, _, cx| {
                                this.update(cx, |this, cx| {
                                    this.chosen = source;
                                    this.limit = PAGE;
                                    cx.notify();
                                })
                            }),
                        )
                    })
                }),
        )
    }

    fn draw_resources(&self, sources: &[Source], cx: &mut Context<Self>) -> Stateful<Div> {
        let shown: Vec<_> = sources
            .iter()
            .filter_map(|source| Some((*source, self.of(*source)?.rows.len())))
            .filter(|(_, count)| *count > 0)
            .collect();
        let chosen = self
            .chosen
            .filter(|chosen| shown.iter().any(|(source, _)| source == chosen));
        let words = self.query.read(cx).value().trim().to_lowercase();
        let total: usize = shown.iter().map(|(_, count)| count).sum();
        let mut rows: Vec<(Source, &Duty)> = vec![];
        for (source, _) in &shown {
            if chosen.is_some_and(|chosen| chosen != *source) {
                continue;
            }
            let app = cx.text(&format!("workbench.manage.{}", source.id()));
            let held = self.of(*source).expect("it was counted");
            rows.extend(held.rows.iter().filter_map(|duty| {
                let has = |text: &str| text.to_lowercase().contains(&words);
                let fits = has(&duty.title) || has(&duty.detail) || has(&app);
                fits.then_some((*source, duty))
            }));
        }
        let missing: Vec<_> = sources
            .iter()
            .filter(|source| matches!(self.held[**source as usize], Loaded::Failed(_)))
            .map(|source| {
                cx.text(&format!("workbench.manage.{}", source.id()))
                    .to_string()
            })
            .collect();
        let waits = self.reading > 0;
        let lines: Vec<_> = rows
            .iter()
            .take(self.limit)
            .map(|(source, duty)| Self::draw_duty(*source, duty, cx))
            .collect();
        let nothing = rows.is_empty() && !waits && missing.is_empty();
        let left = rows.len() > self.limit;
        let has = |source: Source| sources.contains(&source);
        let more = self
            .of(Source::Projects)
            .is_some_and(|projects| projects.more);
        card("resources", cx)
            .child(
                head(
                    cx.text("workbench.manage.resources"),
                    (!waits && total > 0).then(|| grouped(total as i64)),
                    cx,
                )
                .children((shown.len() > 1).then(|| self.draw_filter(&shown, cx))),
            )
            .child(column().children(lines))
            .children(left.then(|| {
                row().ml(px(-10.)).child(
                    small_button("duties-more")
                        .ghost()
                        .label(cx.text("workbench.loadMore"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.limit += PAGE;
                            cx.notify();
                        }))
                        .named("duties-more"),
                )
            }))
            .children((waits && rows.is_empty()).then(|| waiting_rows(4)))
            .children(nothing.then(|| {
                let none = column().w_full().items_center().py(px(32.)).gap(px(12.));
                let none = none.child(soft_tile("assignment", cx.paint().primary, 48., cx));
                if words.is_empty() {
                    none.child(quiet(cx.text("workbench.manage.empty"), cx))
                        .child(
                            row()
                                .gap(px(8.))
                                .children(has(Source::Groups).then(|| {
                                    let label = cx.text("workbench.manage.openGroups");
                                    way("browse-groups", label, "#/groups", cx)
                                }))
                                .children(has(Source::Projects).then(|| {
                                    let label = cx.text("workbench.manage.openProjects");
                                    way("browse-projects", label, "#/projects", cx)
                                })),
                        )
                } else {
                    none.child(quiet(cx.text("workbench.manage.noMatch"), cx))
                        .child(
                            small_button("clear-filters")
                                .label(cx.text("workbench.manage.reset"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.chosen = None;
                                    this.query
                                        .update(cx, |query, cx| query.set_value("", window, cx));
                                    cx.notify();
                                }))
                                .named("clear-filters"),
                        )
                }
            }))
            .children((!missing.is_empty()).then(|| {
                let apps = missing.join(" \u{b7} ");
                let said = cx.text_with("workbench.manage.failed", &[("apps", apps.into())]);
                div()
                    .relative()
                    .text_color(cx.paint().error)
                    .child(said)
                    .named("missing")
            }))
            .children(more.then(|| {
                let label = cx.text("workbench.manage.moreProjects");
                row().child(way("all-projects", label, "#/projects", cx))
            }))
    }

    fn draw_waiting(&self, sources: &[Source], cx: &mut Context<Self>) -> Div {
        let waiting = |handover: bool| -> Vec<_> {
            let held = sources
                .iter()
                .filter_map(|source| Some((*source, self.of(*source)?)));
            held.flat_map(|(source, held)| held.waiting.iter().map(move |duty| (source, duty)))
                .filter(|(_, duty)| (duty.role == "handover") == handover)
                .map(|(source, duty)| Self::draw_duty(source, duty, cx))
                .collect()
        };
        let (asked, handovers) = (waiting(false), waiting(true));
        let has = |source: Source| sources.contains(&source);
        let is_out = |source: Source| matches!(self.held[source as usize], Loaded::Failed(_));
        let more = self.of(Source::Requests).is_some_and(|held| held.more);
        let clear = self.reading == 0
            && asked.is_empty()
            && !is_out(Source::Requests)
            && !is_out(Source::Groups)
            && !more;
        let hands_over = self.of(Source::Agents).is_some_and(|held| held.hands_over);
        let admin = self.of(Source::Admin).and_then(|held| held.admin.clone());
        let paint = cx.paint();
        column()
            .w_full()
            .gap(px(16.))
            .children((has(Source::Requests) || has(Source::Groups)).then(|| {
                card("waiting", cx)
                    .child(
                        head(cx.text("workbench.manage.pending"), None, cx).children(
                            has(Source::Requests).then(|| {
                                let label = cx.text("workbench.manage.requests");
                                way("all-requests", label, "#/requests", cx)
                            }),
                        ),
                    )
                    .children((self.reading > 0 && asked.is_empty()).then(|| waiting_rows(1)))
                    .children(asked)
                    .children(clear.then(|| {
                        row()
                            .gap(px(8.))
                            .child(soft_tile("check_circle", paint.success, 28., cx))
                            .child(note(cx.text("workbench.manage.clear"), cx))
                    }))
                    .children(more.then(|| {
                        let label = cx.text("workbench.manage.moreRequests");
                        row().child(way("more-requests", label, "#/requests", cx))
                    }))
            }))
            .children(hands_over.then(|| {
                let none = handovers.is_empty();
                card("handovers", cx)
                    .child(head(cx.text("workbench.manage.transfer"), None, cx))
                    .children(handovers)
                    .children(none.then(|| note(cx.text("workbench.manage.noTransfer"), cx)))
            }))
            .children(admin.map(|admin| {
                card("to-admin", cx).py(px(8.)).child(
                    line("admin", &admin, cx)
                        .child(soft_tile(
                            "admin_panel_settings",
                            app_color("admin"),
                            28.,
                            cx,
                        ))
                        .child(copy(cx.text("workbench.manage.admin"), None, cx))
                        .child(arrow(cx))
                        .named("admin"),
                )
            }))
    }
}

impl Render for Duties {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sources = Self::sources(cx);
        let back = |window: &mut Window, cx: &mut App| {
            open(Route::of(["workbench"]), window, cx);
        };
        let top = main_head(cx)
            .child(
                icon_button("back", "arrow_back", cx.text("workbench.overview"))
                    .on_click(move |_, window, cx| back(window, cx))
                    .named("back"),
            )
            .child(heading(cx.text("workbench.manage.title")).flex_1())
            .child(
                div()
                    .relative()
                    .named("duty-search")
                    .child(finder(&self.query, cx).cleanable(true)),
            )
            .child(
                icon_button("refresh", "refresh", cx.text("workbench.refresh"))
                    .loading(self.reading > 0)
                    .disabled(self.reading > 0)
                    .on_click(cx.listener(|this, _, _, cx| this.read(cx)))
                    .named("refresh"),
            );
        let resources = self.draw_resources(&sources, cx);
        let waiting = self.draw_waiting(&sources, cx);
        let body = if window.viewport_size().width < px(940.) {
            column().gap(px(16.)).child(waiting).child(resources)
        } else {
            row()
                .items_start()
                .gap(px(16.))
                .child(div().flex_1().min_w_0().child(resources))
                .child(div().flex_none().w(gpui::relative(0.36)).child(waiting))
        };
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key != "escape" {
                    return;
                }
                cx.stop_propagation();
                if this.query.read(cx).value().is_empty() {
                    back(window, cx);
                } else {
                    this.query
                        .update(cx, |query, cx| query.set_value("", window, cx));
                    this.focus.focus(window, cx);
                }
            }))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .child(top)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .bg(cx.paint().content)
                    .child(
                        div()
                            .id("duties-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(page(1240.).child(body)),
                    )
                    .vertical_scrollbar(&self.scroll),
            )
            .named("management")
    }
}
