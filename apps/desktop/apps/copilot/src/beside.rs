//! The assistant beside whichever app is open: the conversation, what it works on, and the conversations that there
//! were. What can be asked about is what the person looks at in the app, and changes as they go on. The page's is
//! `Panel.tsx`.

use crate::{
    copilot::PLACES,
    frame::{Frame, is_member},
    mode::Mode,
    past::Past,
    set_up::{SetUp, administers},
    talk::Talk,
    welcome::Welcome,
    who::Who,
};
use gpui::{
    AnyElement, AppContext, Context, Div, Entity, FontWeight, IntoElement, ParentElement, Render,
    Role, SharedString, Styled, Subscription, Window, div, prelude::*, px,
};
use gpui_component::{
    Sizable, button::Button, menu::DropdownMenu, scroll::ScrollableElement, spinner::Spinner,
};
use ows_api::copilot::{AgentStop, AgentStopInput, session_list::Session};
use ows_ui::{
    Calls, Loaded, Named, Page, Paints, Route, When, Words, Workspace, beside, open,
    parts::{
        column, empty, failed, icon_button, main_head, menu_item, quiet, row, symbol,
        toast_problem, waiting_rows,
    },
};

/// The address in Admin that asks for help with setting the organization up.
const HELP: &str = "#/admin/p/copilot.setup";

#[derive(Clone, Copy, PartialEq)]
enum View {
    Conversation,
    History,
    SetUp,
    /// One of the parts that work with the place beside the panel.
    Part,
}

pub struct Panel {
    talk: Entity<Talk>,
    past: Entity<Past>,
    who: Entity<Who>,
    parts: Frame,
    set_up: Option<Entity<SetUp>>,
    view: View,
    shown: bool,
    /// Whether the agent is being stopped.
    stops: bool,
    _observed: [Subscription; 4],
}

impl Panel {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let talk = cx.new(|cx| Talk::new(Mode::Open, window, cx));
        let welcome = cx.new(|cx| Welcome::new(&talk, cx));
        talk.update(cx, |talk, cx| {
            talk.welcome = Some(welcome.into());
            talk.stand_beside(cx);
        });
        let past = cx.new(|cx| Past::new(&talk, cx));
        let who = Who::here(cx);
        let now = Workspace::now(cx);
        let mut this = Self {
            _observed: [
                cx.observe(&past, |_, _, cx| cx.notify()),
                cx.observe(&who, |_, _, cx| cx.notify()),
                cx.observe(&talk, |_, _, cx| cx.notify()),
                cx.observe_in(&now, window, |this, _, window, cx| {
                    this.arrived(window, cx);
                }),
            ],
            talk,
            past,
            who,
            parts: Frame::new("copilot", PLACES),
            set_up: None,
            view: View::Conversation,
            shown: false,
            stops: false,
        };
        this.arrived(window, cx);
        this
    }

    /// Whether an administrator is in Admin, where the assistant also sets the organization up with them.
    fn in_admin(cx: &gpui::App) -> bool {
        let at = Workspace::at(cx);
        at.is_some_and(|at| at.part(0) == Some("admin")) && administers(cx)
    }

    /// The person went somewhere else in the workspace.
    fn arrived(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let help = Workspace::at(cx).is_some_and(|at| at.to_string().starts_with(HELP));
        if help && self.shown && administers(cx) {
            self.look(View::SetUp, window, cx);
        } else if self.view == View::SetUp && !Self::in_admin(cx) {
            self.look(View::Conversation, window, cx);
        }
        cx.notify();
    }

    fn look(&mut self, view: View, window: &mut Window, cx: &mut Context<Self>) {
        self.attend(false, window, cx);
        self.view = view;
        if view == View::SetUp && self.set_up.is_none() {
            self.set_up = Some(cx.new(|cx| SetUp::beside(window, cx)));
        }
        self.attend(self.shown, window, cx);
        if view == View::Conversation {
            let composer = self.talk.read(cx).composer.clone();
            composer.update(cx, |composer, cx| composer.focus(window, cx));
        }
        cx.notify();
    }

    /// Tells what is on screen that somebody looks at it, or that they no longer do.
    fn attend(&self, here: bool, window: &mut Window, cx: &mut Context<Self>) {
        match self.view {
            View::Conversation => self.talk.update(cx, |talk, cx| talk.attend(here, cx)),
            View::Part => self.parts.shown(here, window, cx),
            View::SetUp => {
                if let Some(set_up) = &self.set_up {
                    set_up.update(cx, |set_up, cx| set_up.shown(here, window, cx));
                }
            }
            View::History => {}
        }
    }

    /// The same conversation on Copilot's own page. What was written and not yet asked goes along.
    fn widen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = Route::of(["copilot"]);
        let to = match &self.talk.read(cx).session {
            Some(session) => page.with("conversation", session),
            None => page.with("new", "1"),
        };
        let composer = self.talk.read(cx).composer.clone();
        let words = composer.read(cx).text(cx);
        let to = match words.trim() {
            "" => to,
            words => to.with("prompt", words),
        };
        composer.update(cx, |composer, cx| composer.write("", window, cx));
        beside::close(window, cx);
        open(to, window, cx);
    }

    fn head(&self, cx: &mut Context<Self>) -> Div {
        let title = match self.view {
            View::Conversation => {
                let agent = self.who.read(cx).agent.as_ref();
                let name = agent.map(|agent| SharedString::from(&agent.name));
                name.unwrap_or_else(|| cx.text("copilot.panelTitle"))
            }
            View::History => cx.text("copilot.conversations"),
            View::SetUp => cx.text("copilot.setup.help.open"),
            View::Part => cx.text(self.parts.title().unwrap_or("copilot.panelTitle")),
        };
        let talks = self.view == View::Conversation;
        let front = if talks {
            self.who.read(cx).face(24., cx)
        } else {
            icon_button("beside-back", "arrow_back", cx.text("copilot.back"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.look(View::Conversation, window, cx);
                }))
                .named("beside-back")
                .into_any_element()
        };
        let actions = talks.then(|| {
            let new = icon_button("beside-new", "add", cx.text("copilot.newConversation"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.talk.update(cx, |talk, cx| talk.show(None, window, cx));
                }))
                .named("beside-new");
            let past = icon_button(
                "beside-history",
                "history",
                cx.text("copilot.conversations"),
            )
            .on_click(cx.listener(|this, _, window, cx| {
                this.look(View::History, window, cx);
            }))
            .named("beside-history");
            let more = icon_button("beside-more", "more_vert", cx.text("copilot.tools.menu"));
            let settings = is_member(cx);
            let more = Button::dropdown_menu(more, move |menu, _, cx| {
                let to = match settings {
                    true => Route::of(["agent", "profile"]),
                    false => Route::of(["settings", "personal"]),
                };
                let words = cx.text("shell.settings");
                menu.item(menu_item("beside-settings", "settings", words).on_click(
                    move |_, window, cx| {
                        beside::close(window, cx);
                        open(to.clone(), window, cx);
                    },
                ))
            });
            let wide = icon_button(
                "beside-full",
                "open_in_full",
                cx.text("copilot.tools.openFull"),
            )
            .on_click(cx.listener(|this, _, window, cx| this.widen(window, cx)))
            .named("beside-full");
            row()
                .child(new)
                .child(past)
                .child(div().relative().child(more).named("beside-more"))
                .child(wide)
        });
        let close = icon_button("beside-close", "close", cx.text("copilot.close"))
            .on_click(|_, window, cx| beside::close(window, cx))
            .named("beside-close");
        let title = div()
            .flex_1()
            .min_w_0()
            .truncate()
            .text_size(px(15.))
            .line_height(px(22.))
            .font_weight(FontWeight::BOLD)
            .child(ows_ui::cut::cut(title));
        main_head(cx)
            .pl(px(if talks { 16. } else { 10. }))
            .pr(px(8.))
            .gap(px(8.))
            .child(front)
            .child(title)
            .child(row().flex_none().children(actions).child(close))
    }

    /// One way to the agent's own work, over the conversation. What it works on now takes the place of the shortcut.
    fn work(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let who = self.who.read(cx);
        let status = who.status.as_ref()?;
        let paint = cx.paint();
        let line = |id: &'static str| {
            row()
                .id(id)
                .relative()
                .h(px(36.))
                .mx(px(12.))
                .mt(px(8.))
                .pl(px(12.))
                .pr(px(4.))
                .gap(px(8.))
                .rounded(px(8.))
                .bg(paint.surface_container_low)
                .cursor_pointer()
                .hover(|line| line.bg(paint.state_hover))
        };
        if let Some(work) = status.current.first() {
            let given = [
                ("name", (&status.agent.name).into()),
                ("work", (&work.prompt).into()),
            ];
            let words = cx.text_with("copilot.work.background", &given);
            let stop = icon_button("beside-stop", "stop_circle", cx.text("copilot.work.stop"))
                .tooltip(cx.text("copilot.work.stopEffect"))
                .loading(self.stops)
                .on_click(cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.stop(window, cx);
                }))
                .named("beside-stop");
            let line = line("beside-work")
                .role(Role::Status)
                .child(Spinner::new().small())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(ows_ui::cut::cut(words)),
                )
                .child(stop)
                .on_click(|_, window, cx| {
                    beside::close(window, cx);
                    open(Route::of(["copilot", "tasks"]), window, cx);
                });
            return Some(line.named("beside-work").into_any_element());
        }
        if !status.proactive.on && who.waiting == 0 {
            return None;
        }
        let (icon, words, part) = match who.waiting {
            0 => ("checklist", "copilot.nav.tasks", "tasks"),
            _ => ("fact_check", "copilot.nav.approvals", "approvals"),
        };
        let given = [("count", who.waiting.into())];
        let waiting = (who.waiting > 0).then(|| {
            let words = cx.text_with("copilot.nav.waiting", &given);
            quiet(words, cx).text_color(paint.primary)
        });
        let line = line("beside-work")
            .role(Role::Button)
            .child(
                symbol(icon)
                    .size(px(18.))
                    .text_color(paint.on_surface_variant),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(ows_ui::cut::cut(cx.text(words))),
            )
            .children(waiting)
            .child(symbol("chevron_right").size(px(18.)).mr(px(4.)))
            .on_click(move |_, window, cx| {
                beside::close(window, cx);
                open(Route::of(["copilot", part]), window, cx);
            });
        Some(line.named("beside-work").into_any_element())
    }

    fn stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stops = true;
        cx.call_in::<AgentStop>(
            window,
            AgentStopInput::default(),
            |this, answer, window, cx| {
                this.stops = false;
                if let Err(error) = answer {
                    toast_problem(&error, window, cx);
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// The way to be helped with setting the organization up, while an administrator is in Admin.
    fn help(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let paint = cx.paint();
        let line = Self::in_admin(cx).then(|| {
            row()
                .id("beside-setup")
                .role(Role::Button)
                .relative()
                .h(px(36.))
                .mx(px(12.))
                .mt(px(8.))
                .px(px(12.))
                .gap(px(8.))
                .rounded(px(8.))
                .bg(paint.primary_container)
                .text_color(paint.on_primary_container)
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .child(symbol("tune").size(px(18.)))
                .child(cx.text("copilot.setup.help.open"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.look(View::SetUp, window, cx);
                }))
                .named("beside-setup")
                .into_any_element()
        });
        line
    }

    fn history(&self, cx: &mut Context<Self>) -> AnyElement {
        let sessions = match &self.past.read(cx).sessions {
            Loaded::Waiting => return waiting_rows(6).into_any_element(),
            Loaded::Failed(error) => {
                let again = cx.listener(|this, _, _, cx| this.past.update(cx, Past::read));
                return failed(error, again, cx).into_any_element();
            }
            Loaded::Ready(sessions) => sessions.clone(),
        };
        if sessions.is_empty() {
            let none = cx.text("copilot.noConversations");
            return empty("history", none, None, cx).into_any_element();
        }
        let rows = sessions.iter().enumerate();
        let rows = rows.map(|(at, session)| self.session(at, session, cx));
        let rows: Vec<_> = rows.collect();
        div()
            .size_full()
            .overflow_y_scrollbar()
            .child(column().px(px(8.)).py(px(8.)).gap(px(2.)).children(rows))
            .into_any_element()
    }

    fn session(&self, at: usize, session: &Session, cx: &mut Context<Self>) -> AnyElement {
        let paint = cx.paint();
        let title = session.title.clone();
        let is_open = self.talk.read(cx).session.as_ref() == Some(&session.id);
        let named = [("title", (&title).into())];
        let words = cx.text_with("copilot.deleteConversation", &named);
        let gone = session.clone();
        let away = icon_button(("beside-remove", at), "delete", words)
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.past
                    .update(cx, |past, cx| past.remove(&gone, window, cx));
            }))
            .named(format!("remove {title}"));
        let id = session.id.clone();
        row()
            .id(("beside-session", at))
            .role(Role::Button)
            .group("session")
            .relative()
            .min_h(px(48.))
            .pl(px(12.))
            .pr(px(8.))
            .gap(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .when(is_open, |line| line.bg(paint.item_highlight))
            .when(!is_open, |line| {
                line.hover(|line| line.bg(paint.state_hover))
            })
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(ows_ui::cut::cut(title.clone())))
                    .child(quiet(cx.clock().long(session.updated_at as i64), cx)),
            )
            .child(
                div()
                    .opacity(0.)
                    .group_hover("session", |away| away.opacity(1.))
                    .child(away),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                let id = Some(id.clone());
                this.talk.update(cx, |talk, cx| talk.show(id, window, cx));
                this.look(View::Conversation, window, cx);
            }))
            .named(format!("session {title}"))
            .into_any_element()
    }
}

impl Page for Panel {
    /// It takes the addresses of the page, and what the page has beside its conversations opens there.
    fn go(&mut self, route: &Route, window: &mut Window, cx: &mut Context<Self>) {
        match route.part(1) {
            None => {
                self.talk
                    .update(cx, |talk, cx| talk.converse(route, window, cx));
                self.look(View::Conversation, window, cx);
            }
            Some("setup") if administers(cx) => self.look(View::SetUp, window, cx),
            Some(_) if self.parts.go(route, window, cx) => self.look(View::Part, window, cx),
            Some(_) => {
                beside::close(window, cx);
                open(route.clone(), window, cx);
            }
        }
    }
    fn title(&self, cx: &gpui::App) -> Option<SharedString> {
        let who = self.who.read(cx);
        who.agent.is_some().then(|| who.asked(cx))
    }
    fn shown(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.shown = shown;
        self.attend(shown, window, cx);
        self.arrived(window, cx);
    }
}

impl Render for Panel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let talks = self.view == View::Conversation;
        let over = talks.then(|| [self.help(cx), self.work(cx)]);
        let over = over.into_iter().flatten().flatten();
        let body = match self.view {
            View::Conversation => self.talk.clone().into_any_element(),
            View::History => self.history(cx),
            View::SetUp => div()
                .size_full()
                .children(self.set_up.clone())
                .into_any_element(),
            View::Part => div()
                .size_full()
                .children(self.parts.view(cx))
                .into_any_element(),
        };
        column()
            .size_full()
            .bg(cx.paint().surface)
            .child(self.head(cx))
            .children(over)
            .child(div().flex_1().min_h_0().child(body))
    }
}
