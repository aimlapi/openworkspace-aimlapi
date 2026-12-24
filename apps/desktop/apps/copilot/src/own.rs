//! The page of the person's own agent: the conversation with it, and everything that says how it works. What it does
//! and what it waits for are parts of Copilot, as the page has them.

use crate::{
    background::Background,
    connected::{Connected, Models},
    frame::{Frame, Part, board, board_with, is_member},
    instructions::Instructions,
    memory::Memories,
    own_model::OwnModel,
    private::Private,
    profile::Profile,
    rules::Permissions,
    skills::Skills,
    tasks::{face, nobody},
    voice::Voice,
    who::Who,
};
use gpui::{
    Context, Entity, IntoElement, ParentElement, Render, Styled, Subscription, Window, div, px,
};
use ows_ui::{
    Named, Page, Route, Words, open, page,
    parts::{column, row, side, side_section},
};

const PARTS: &[Part] =
    &[Part::new("talk", "forum", "copilot.own.talk", page!(Private)).for_members()];
const SETTINGS: &[Part] = &[
    Part::new(
        "profile",
        "mood",
        "copilot.work.settings",
        board_with!(Profile::new),
    )
    .for_members(),
    Part::new(
        "instructions",
        "edit_note",
        "copilot.settings.tab.profile",
        board!(Instructions::default()),
    )
    .for_members(),
    Part::new(
        "memory",
        "psychology",
        "copilot.memory.title",
        board_with!(Memories::new),
    )
    .for_members(),
    Part::new(
        "background",
        "schedule",
        "copilot.work.title",
        board!(Background),
    )
    .for_members(),
    Part::new(
        "permissions",
        "verified_user",
        "copilot.work.myAgents",
        board!(Permissions),
    )
    .for_members(),
    Part::new("voice", "mic", "copilot.settings.tab.voice", board!(Voice)).for_members(),
    Part::new(
        "skills",
        "bolt",
        "copilot.settings.tab.skills",
        board!(Skills),
    )
    .for_members(),
    Part::new(
        "apps",
        "apps",
        "copilot.settings.tab.connected",
        board!(Connected),
    )
    .for_members(),
    Part::new("models", "tune", "copilot.keys.title", board!(Models)).for_members(),
    Part::new(
        "own-model",
        "tune",
        "copilot.keys.personal",
        page!(OwnModel),
    )
    .for_members()
    .by_address(),
];

/// How high the agent stands over the parts.
const HEAD: f32 = 64.;

pub struct Own {
    work: Frame,
    settings: Frame,
    who: Entity<Who>,
    _observed: Subscription,
}

impl Own {
    pub fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let who = Who::here(cx);
        Self {
            work: Frame::new("agent", PARTS.iter().copied()),
            settings: Frame::new("agent", SETTINGS.iter().copied()),
            _observed: cx.observe(&who, |_, _, cx| cx.notify()),
            who,
        }
    }
}

/// The address a page had before the settings were parts of one app.
fn renamed(name: &str) -> &str {
    match name {
        "agent" => "profile",
        "connectors" => "apps",
        name => name,
    }
}

impl Page for Own {
    fn go(&mut self, route: &Route, window: &mut Window, cx: &mut Context<Self>) {
        let mut route = route.clone();
        // What it does is a part of Copilot.
        match route.part(1) {
            None | Some("") => return open(Route::of(["copilot", "tasks"]), window, cx),
            Some("search" | "tasks" | "approvals") => {
                route.path[0] = "copilot".into();
                return open(route, window, cx);
            }
            _ => {}
        }
        let name = renamed(route.part(1).unwrap_or_default()).to_owned();
        match route.path.get_mut(1) {
            Some(part) => *part = name,
            None => route.path.push(name),
        }
        // One of the two lists has the part. The other has none open then.
        let worked = self.work.go(&route, window, cx);
        let set = self.settings.go(&route, window, cx);
        if !worked && !set {
            self.settings
                .go(&Route::of(["agent", "profile"]), window, cx);
        }
        cx.notify();
    }
    fn shown(&mut self, shown: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.work.shown(shown, window, cx);
        self.settings.shown(shown, window, cx);
    }
}

impl Render for Own {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !is_member(cx) {
            return nobody(cx);
        }
        let who = self.who.read(cx);
        let head = who.agent.as_ref().map(|agent| {
            let state = who.status.as_ref().map_or("idle", |status| &status.state);
            let said = cx.text(&format!("copilot.work.state.{state}"));
            row()
                .relative()
                .size_full()
                .px(px(12.))
                .gap(px(10.))
                .child(face(agent, state, 40.))
                .child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().child(ows_ui::cut::cut(agent.name.clone())))
                        .child(
                            div()
                                .text_size(px(12.))
                                .opacity(0.8)
                                .truncate()
                                .child(ows_ui::cut::cut(said)),
                        ),
                )
                .named("agent-head")
        });
        let work = self.work.rows(|_| 0, cx);
        let settings = self.settings.rows(|_| 0, cx);
        let body = self.work.view(cx).or_else(|| self.settings.view(cx));
        row()
            .size_full()
            .items_stretch()
            .child(
                side(cx)
                    // Its place is kept while it is read, or the parts would move from under the pointer.
                    .child(div().flex_none().w_full().h(px(HEAD)).children(head))
                    .child(column().flex_none().children(work))
                    .child(side_section(cx.text("copilot.own.settings")))
                    .child(column().flex_none().children(settings)),
            )
            .child(div().flex_1().min_w_0().h_full().children(body))
            .into_any_element()
    }
}
