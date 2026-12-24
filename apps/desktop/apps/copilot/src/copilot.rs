//! The assistant's page: the conversations on the left, and beside them the one that is open or another of its parts.

use crate::{
    approvals::Approvals,
    frame::{Frame, Part, board, board_with, is_member},
    mailbox::Mailbox,
    mode::Mode,
    organize::Organize,
    past::Past,
    pdf::Pdf,
    scheduled::Scheduled,
    set_up::SetUp,
    talk::Talk,
    tasks::{self, Tasks},
    welcome::Welcome,
    who::Who,
};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, div, prelude::*, px, uniform_list,
};
use ows_ui::{
    Loaded, Named, Page, Route, When, Words, Workspace, inside, open, page,
    parts::{
        column, heading, main_head, row, side, side_head, side_row, side_row_button, side_section,
        symbol, waiting_rows,
    },
    workspace::open_in_browser,
};
use std::ops::Range;

/// What the page still answers for old bookmarks and offers nowhere. A link to one leads to the page.
const LEFT: [&str; 7] = [
    "tools",
    "gems",
    "research",
    "briefing",
    "images",
    "decks",
    "notebooks",
];

const PARTS: [Part; 4] = [
    Part::new("tasks", "checklist", "copilot.nav.tasks", board!(Tasks)).for_members(),
    Part::new(
        "approvals",
        "fact_check",
        "copilot.nav.approvals",
        board!(Approvals::default()),
    )
    .for_members(),
    Part::new(
        "scheduled",
        "schedule",
        "copilot.scheduled.title",
        board!(Scheduled),
    )
    .for_members(),
    Part::new("setup", "settings", "copilot.setup.help.open", page!(SetUp)).by_address(),
];

/// What works with the place the person comes from: a PDF or a folder in Drive, a mailbox. A new conversation offers
/// them there, on the page and in the panel beside the place.
pub const PLACES: [Part; 3] = [
    Part::new(
        "pdf",
        "picture_as_pdf",
        "copilot.drivePdf.askTitle",
        board_with!(Pdf::new),
    )
    .by_address(),
    Part::new(
        "organize",
        "drive_file_move",
        "copilot.driveOrganize.title",
        board_with!(Organize::new),
    )
    .by_address(),
    Part::new(
        "mailbox",
        "mail",
        "copilot.mail.history",
        board_with!(Mailbox::new),
    )
    .by_address(),
];

/// The search of the workspace, where the module that has it is on and the crate that draws it is there.
fn search(cx: &App) -> Option<Part> {
    if !Workspace::of(cx).has("knowledge") {
        return None;
    }
    let page = inside::page("copilot", "search")?;
    Some(Part::new("search", "search", "copilot.search.title", page))
}

pub struct Copilot {
    talk: Entity<Talk>,
    past: Entity<Past>,
    who: Entity<Who>,
    /// The parts beside the conversations.
    frame: Frame,
    /// Whether a conversation is open, and none of the parts.
    talks: bool,
    _observed: [Subscription; 3],
}

/// The settings that were a part of this page before the agent had one, for the links people have kept.
fn moved(route: &Route) -> Option<Route> {
    let to = match route.part(1)? {
        "agent" => "profile",
        "profile" => "instructions",
        "connectors" => "apps",
        "skills" => "skills",
        _ => return None,
    };
    let mut path = vec!["agent".to_owned(), to.to_owned()];
    path.extend(route.path.iter().skip(2).cloned());
    let query = route.query.clone();
    Some(Route { path, query })
}

impl Copilot {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let talk = cx.new(|cx| Talk::new(Mode::Open, window, cx));
        let past = cx.new(|cx| Past::new(&talk, cx));
        let who = Who::here(cx);
        let welcome = cx.new(|cx| Welcome::new(&talk, cx));
        talk.update(cx, |talk, _| talk.welcome = Some(welcome.into()));
        let parts = search(cx).into_iter().chain(PARTS).chain(PLACES);
        Self {
            _observed: [
                cx.observe(&past, |_, _, cx| cx.notify()),
                cx.observe(&who, |_, _, cx| cx.notify()),
                // Which conversation is open shows in the list.
                cx.observe(&talk, |_, _, cx| cx.notify()),
            ],
            talk,
            past,
            who,
            frame: Frame::new("copilot", parts),
            talks: true,
        }
    }

    fn history(
        &mut self,
        range: Range<usize>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let open_now = self.talks.then(|| self.talk.read(cx).session.clone());
        let open_now = open_now.flatten();
        let sessions = self.past.read(cx).sessions.ready();
        let sessions = sessions.map(|all| all[range.start..range.end.min(all.len())].to_vec());
        let sessions = range.zip(sessions.into_iter().flatten());
        let rows = sessions.map(|(at, session)| {
            let is_open = open_now.as_ref() == Some(&session.id);
            let named = [("title", (&session.title).into())];
            let label = cx.text_with("copilot.deleteConversation", &named);
            let gone = session.clone();
            let away = side_row_button(("remove", at), "delete", label, is_open, cx)
                .size(px(24.))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.past
                        .update(cx, |past, cx| past.remove(&gone, window, cx));
                }));
            let title = session.title.clone();
            let line = side_row(("session", at), is_open, cx)
                .group("session")
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(ows_ui::cut::cut(title.clone())),
                )
                .min_h(px(32.))
                // The time gives way to what can be done with the conversation. Most are as wide as each other, so that
                // the titles end at the same place.
                .child(
                    row()
                        .justify_end()
                        .min_w(px(56.))
                        .whitespace_nowrap()
                        .text_size(px(12.))
                        .flex_none()
                        .opacity(0.8)
                        .group_hover("session", |time| time.opacity(0.))
                        .child(cx.clock().short(session.updated_at as i64)),
                )
                .child(
                    div()
                        .absolute()
                        .right(px(4.))
                        .invisible()
                        .group_hover("session", |away| away.visible())
                        .child(away.named(format!("remove {title}"))),
                )
                .on_click(move |_, window, cx| {
                    let route = Route::of(["copilot"]).with("conversation", &session.id);
                    open(route, window, cx);
                });
            let line = line.named(format!("session {title}"));
            div().w_full().child(line).into_any_element()
        });
        rows.collect()
    }

    fn side(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let list = match &self.past.read(cx).sessions {
            Loaded::Waiting => waiting_rows(6).into_any_element(),
            Loaded::Failed(error) => {
                let again = cx.listener(|this, _, _, cx| this.past.update(cx, Past::read));
                let retry = side_row_button("retry", "refresh", cx.text("ui.retry"), false, cx);
                let line = row().items_start().gap(px(8.)).px(px(16.)).py(px(8.));
                let problem = div().flex_1().min_w_0().text_size(px(13.));
                line.child(problem.child(cx.problem(error)))
                    .child(retry.on_click(again).named("retry"))
                    .into_any_element()
            }
            Loaded::Ready(sessions) if sessions.is_empty() => div()
                .px(px(16.))
                .py(px(4.))
                .text_size(px(13.))
                .opacity(0.76)
                .child(cx.text("copilot.noConversations"))
                .into_any_element(),
            Loaded::Ready(sessions) => {
                uniform_list("history", sessions.len(), cx.processor(Self::history))
                    .size_full()
                    .into_any_element()
            }
        };
        let who = self.who.read(cx);
        let (running, waiting) = (who.working(), who.waiting);
        let parts = self.frame.rows(
            |part| match part {
                "tasks" => running,
                "approvals" => waiting,
                _ => 0,
            },
            cx,
        );
        let line = |id: &'static str, icon: &str, words: &str, chosen: bool| {
            side_row(id, chosen, cx)
                .child(symbol(icon).size(px(18.)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(ows_ui::cut::cut(cx.text(words))),
                )
        };
        let begins = self.talks && self.talk.read(cx).session.is_none();
        let new = line("new", "edit_square", "copilot.newConversation", begins)
            .on_click(|_, window, cx| open(Route::of(["copilot"]).with("new", "1"), window, cx));
        // A guest has no agent whose settings these could be.
        let to = match is_member(cx) {
            true => Route::of(["agent", "profile"]),
            false => Route::of(["settings", "personal"]),
        };
        let settings = line("agent-settings", "tune", "shell.settings", false)
            .child(symbol("chevron_right").size(px(16.)).opacity(0.76))
            .on_click(move |_, window, cx| open(to.clone(), window, cx));
        side(cx)
            .child(side_head(who.asked(cx), div()))
            .child(new.named("new"))
            .child(column().flex_none().children(parts))
            .child(side_section(cx.text("copilot.nav.history")))
            .child(div().flex_1().min_h_0().child(list))
            .child(
                div()
                    .flex_none()
                    .py(px(8.))
                    .child(settings.named("agent-settings")),
            )
    }

    /// The conversation, under its title. A new one has none.
    fn conversation(&self, cx: &mut Context<Self>) -> AnyElement {
        let session = self.talk.read(cx).session.clone();
        let head = session.map(|id| {
            let title = self.past.read(cx).title(&id);
            let title = title.unwrap_or_else(|| cx.text("copilot.newConversation"));
            main_head(cx).child(heading(title).flex_1())
        });
        let status = self.who.read(cx).status.as_ref();
        let summary = status.and_then(|status| tasks::summary(status, cx));
        column()
            .size_full()
            .children(head)
            .children(summary)
            .child(div().flex_1().min_h_0().child(self.talk.clone()))
            .into_any_element()
    }
}

impl Page for Copilot {
    fn go(&mut self, route: &Route, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(to) = moved(route) {
            return open(to, window, cx);
        }
        let part = route.part(1).unwrap_or_default();
        // Which PDF is asked about is chosen in Drive.
        if LEFT.contains(&part) || (part == "pdf" && route.part(2).is_none()) {
            return open_in_browser(route, cx);
        }
        self.talks = !self.frame.go(route, window, cx);
        if self.talks {
            // Without a search its address begins a conversation.
            let new = Route::of(["copilot"]).with("new", "1");
            let route = if part == "search" { &new } else { route };
            self.talk
                .update(cx, |talk, cx| talk.converse(route, window, cx));
        }
        cx.notify();
    }
    fn shown(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.frame.shown(shown, window, cx);
        let talks = shown && self.talks;
        self.talk.update(cx, |talk, cx| talk.attend(talks, cx));
    }
}

impl Render for Copilot {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = self.frame.view(cx);
        let body = body.unwrap_or_else(|| self.conversation(cx));
        row()
            .size_full()
            .items_stretch()
            .child(self.side(cx))
            .child(div().flex_1().min_w_0().h_full().child(body))
    }
}
