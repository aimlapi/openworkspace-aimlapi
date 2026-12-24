//! What a new conversation begins with: a greeting, and what can be asked first, by what the person had open.

use crate::{
    composer::{Action, Composer},
    drawn::WIDTH,
    mode::Mode,
    on_screen::{self, OnScreen},
    profile::whose,
    talk::Talk,
    who::Who,
};
use gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, FontWeight, IntoElement, ParentElement,
    Render, Role, SharedString, Stateful, Styled, Window, div, prelude::*, px,
};
use gpui_component::tooltip::Tooltip;
use ows_ui::{
    Named, Paints, Route, Words, Workspace, beside,
    parts::{column, quiet, row, symbol},
    pieces::tile,
};
use std::rc::Rc;

/// The page's `suggestionsFor`, for what this client can say of a place: what is selected in an editor it does not know.
fn suggested(about: Option<&OnScreen>) -> Vec<(&'static str, Option<Action>)> {
    let provider = about.map(|about| about.context.provider_id.as_str());
    match provider {
        Some("projects.project") => vec![
            ("summarizeProject", None),
            ("projectChanges", None),
            ("projectRisks", None),
            ("projectReview", None),
        ],
        Some("chat.conversation") => vec![
            ("summarizeChat", Some(Action::Chat("summarizeChat"))),
            (
                "summarizeChatWithDocuments",
                Some(Action::Chat("summarizeChatWithDocuments")),
            ),
            ("draftChatReply", Some(Action::Chat("draftChatReply"))),
        ],
        Some("mail.thread") => vec![
            (
                "summarizeConversation",
                Some(Action::Mail("summarizeConversation")),
            ),
            ("draftReply", Some(Action::Mail("draftReply"))),
        ],
        Some("office.sheet") => vec![("summarizeSheet", None), ("totalRow", None)],
        Some(_) => vec![("summarizeFile", None)],
        None => vec![],
    }
}

/// The parts of Copilot that work with the place the person comes from, each with its icon and its name.
fn parts(composer: &Composer) -> Vec<(Route, &'static str, &'static str)> {
    let Some((left, seen)) = &composer.before else {
        return vec![];
    };
    let of_pdf = |seen: &OnScreen| seen.context.provider_id == "drive.pdf";
    let path: Vec<_> = left.path.iter().map(String::as_str).collect();
    let organize = Route::of(["copilot", "organize"]);
    let to = match path[..] {
        ["folder", id] => (organize.with("folder", id), "drive_file_move", ORGANIZE),
        ["drive"] | ["files"] => (organize, "drive_file_move", ORGANIZE),
        ["mail", mailbox, ..] if mailbox.contains('@') => {
            let to = Route::of(["copilot", "mailbox", mailbox]);
            (to, "mail", "copilot.mail.history")
        }
        _ => match (on_screen::file_of(left), seen.as_ref().is_some_and(of_pdf)) {
            (Some(id), true) => {
                let to = Route::of(["copilot", "pdf", id]);
                (to, "picture_as_pdf", "copilot.drivePdf.askStart")
            }
            _ => return vec![],
        },
    };
    vec![to]
}
const ORGANIZE: &str = "copilot.driveOrganize.start";

pub struct Welcome {
    talk: Entity<Talk>,
    who: Entity<Who>,
}

/// Something to begin with: its icon, what it says, a word on it, and what it does.
struct Start {
    /// What a tour calls it.
    name: SharedString,
    icon: Option<&'static str>,
    words: SharedString,
    lead: SharedString,
    press: Rc<Press>,
}
type Press = dyn Fn(&mut Window, &mut App);

/// Something that can be said without writing it: a suggestion, a reply.
pub fn begin(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    let paint = cx.paint();
    row()
        .id(id)
        .role(Role::Button)
        .tab_index(0)
        .relative()
        .min_h(px(32.))
        .max_w_full()
        .px(px(14.))
        .gap(px(8.))
        .bg(paint.card)
        .border_1()
        .border_color(paint.soft_line())
        .rounded(px(16.))
        .cursor_pointer()
        .hover(|start| start.bg(paint.card_hover))
        .focus_visible(|start| start.border_color(paint.focus_ring))
}

impl Welcome {
    pub fn new(talk: &Entity<Talk>, cx: &mut Context<Self>) -> Self {
        cx.observe(talk, |_, _, cx| cx.notify()).detach();
        let composer = talk.read(cx).composer.clone();
        cx.observe(&composer, |_, _, cx| cx.notify()).detach();
        let who = Who::here(cx);
        cx.observe(&who, |_, _, cx| cx.notify()).detach();
        let talk = talk.clone();
        Self { talk, who }
    }

    fn ask(&self, id: &str, about: Option<OnScreen>, action: Option<Action>, cx: &App) -> Start {
        let words = cx.text(&format!("copilot.suggest.{id}"));
        let (talk, said) = (self.talk.clone(), words.to_string());
        let ask = move |window: &mut Window, cx: &mut App| {
            talk.update(cx, |talk, cx| {
                talk.suggest(said.clone(), about.clone(), action, window, cx);
            });
        };
        Start {
            name: SharedString::from(id),
            icon: None,
            words,
            lead: SharedString::default(),
            press: Rc::new(ask),
        }
    }

    /// What can be asked first, and what the parts of Copilot do with the place the person comes from.
    fn starts(&self, cx: &App) -> Vec<Start> {
        if self.talk.read(cx).mode == Mode::SetUp {
            let all = ["setupSite", "setupGroups", "setupPolicy"];
            return all.map(|id| self.ask(id, None, None, cx)).into();
        }
        let composer = self.talk.read(cx).composer.read(cx);
        let seen = composer.seen().cloned();
        let about = suggested(seen.as_ref()).into_iter();
        let mut starts: Vec<_> = about
            .map(|(id, action)| self.ask(id, seen.clone(), action, cx))
            .collect();
        starts.extend(parts(composer).into_iter().map(|(to, icon, name)| {
            let part = SharedString::from(to.part(1).unwrap_or_default());
            // Beside the place it stays beside it.
            let go = move |window: &mut Window, cx: &mut App| beside::ask(to.clone(), window, cx);
            Start {
                name: part,
                icon: Some(icon),
                words: cx.text(name),
                lead: SharedString::default(),
                press: Rc::new(go),
            }
        }));
        // What can always be asked is not about what was open.
        let general: &[&str] = match starts.is_empty() {
            true => &["whatCanYouDo", "recentFiles", "newSheet"],
            false => &["whatCanYouDo"],
        };
        starts.extend(general.iter().map(|id| self.ask(id, None, None, cx)));
        starts
    }

    /// A skill is named in the field, for the person to say what it is used on.
    fn skills(&self, cx: &App) -> Vec<Start> {
        let talk = self.talk.read(cx);
        if talk.mode == Mode::SetUp {
            return vec![];
        }
        let skills = talk.composer.read(cx).skills().iter().take(2);
        let skills = skills.map(|skill| {
            let (talk, said) = (self.talk.clone(), format!("@{} ", skill.name));
            let write = move |window: &mut Window, cx: &mut App| {
                let composer = talk.read(cx).composer.clone();
                composer.update(cx, |one, cx| one.write(&said, window, cx));
            };
            Start {
                name: (&skill.name).into(),
                icon: Some("bolt"),
                words: (&skill.name).into(),
                lead: (&skill.description).into(),
                press: Rc::new(write),
            }
        });
        skills.collect()
    }
}

fn greeting(cx: &App) -> SharedString {
    let name = Workspace::of(cx).me.user.name.clone();
    let first = name.split_whitespace().next().unwrap_or(&name).to_owned();
    cx.text_with("copilot.greeting", &[("name", first.into())])
}

/// Who one talks with, and the first words.
fn hello(face: AnyElement, title: SharedString, lead: SharedString, beside: bool, cx: &App) -> Div {
    let (size, line) = if beside { (22., 28.) } else { (28., 36.) };
    column()
        .items_center()
        .text_center()
        .child(face)
        .child(
            div()
                .pt(px(12.))
                .text_size(px(size))
                .line_height(px(line))
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .pt(px(4.))
                .text_color(cx.paint().on_surface_variant)
                .child(lead),
        )
}

/// What the conversation with one's own agent begins with, before either said anything.
pub struct Hello {
    who: Entity<Who>,
}
impl Hello {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let who = Who::here(cx);
        cx.observe(&who, |_, _, cx| cx.notify()).detach();
        Self { who }
    }
}
impl Render for Hello {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let face = self.who.read(cx).face(56., cx);
        hello(
            face,
            greeting(cx),
            cx.text("copilot.howCanIHelp"),
            false,
            cx,
        )
        .relative()
        .named("hello")
    }
}

/// One of the things to begin with, as a button.
fn draw(start: Start, id: SharedString, cx: &App) -> Stateful<Div> {
    let paint = cx.paint();
    let (press, lead) = (start.press, start.lead);
    begin(id, cx)
        .children(start.icon.map(|icon| {
            symbol(icon)
                .size(px(16.))
                .flex_none()
                .text_color(paint.primary)
        }))
        .child(div().min_w_0().child(start.words))
        .when(!lead.is_empty(), |start| {
            start.tooltip(move |window, cx| Tooltip::new(lead.clone()).build(window, cx))
        })
        .on_click(move |_, window, cx| press(window, cx))
}

impl Render for Welcome {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let talk = self.talk.read(cx);
        let (beside, sets_up) = (talk.beside, talk.mode == Mode::SetUp);
        let size = if beside { 44. } else { 56. };
        let (face, title, lead) = if sets_up {
            (
                tile("settings", paint.primary, size).into_any_element(),
                cx.text("copilot.setup.help.open"),
                cx.text("copilot.setup.help.intro"),
            )
        } else {
            let who = self.who.read(cx);
            let label = who.agent.as_ref().map(|agent| whose(agent, cx));
            let face = column()
                .items_center()
                .gap(px(8.))
                .child(who.face(size, cx))
                .children(label.map(|label| quiet(label, cx)));
            let face = face.into_any_element();
            (face, greeting(cx), cx.text("copilot.howCanIHelp"))
        };
        let named = |start: &Start| SharedString::from(format!("suggest {}", start.name));
        let starts = self.starts(cx).into_iter().map(|start| {
            let name = named(&start);
            let start = draw(start, name.clone(), cx);
            // One under the other they are as wide as the field under them.
            let start = start.min_h(px(36.)).when(beside, |start| {
                start.w_full().rounded(px(8.)).py(px(7.)).min_h(px(40.))
            });
            start
                .when(!beside, |start| start.rounded_full())
                .named(name)
        });
        let starts: Vec<_> = starts.collect();
        let starts = match beside {
            true => column().w_full().gap(px(8.)).children(starts),
            false => row()
                .w_full()
                .flex_wrap()
                .justify_center()
                .gap(px(8.))
                .children(starts),
        };
        let skills = self.skills(cx).into_iter().map(|start| {
            let name = named(&start);
            draw(start, name.clone(), cx)
                .min_h(px(28.))
                .px(px(10.))
                .text_size(px(13.))
                .border_color(gpui::transparent_black())
                .bg(paint.primary_container)
                .text_color(paint.on_primary_container)
                .rounded_full()
                .named(name)
        });
        let skills: Vec<_> = skills.collect();
        let skills = (!skills.is_empty()).then(|| {
            let label = quiet(cx.text("copilot.skills.starterLabel"), cx);
            let skills = row()
                .flex_wrap()
                .justify_center()
                .gap(px(8.))
                .children(skills);
            column()
                .items_center()
                .gap(px(8.))
                .child(label)
                .child(skills)
        });
        let begins = column()
            .relative()
            .w_full()
            .max_w(px(WIDTH))
            .gap(px(20.))
            .child(hello(face, title, lead, beside, cx))
            .child(starts)
            .children(skills)
            .named("welcome");
        // In the panel the first words stand at the top, as the page has them, and what can be asked right under them.
        column()
            .w_full()
            .items_center()
            .px(px(if beside { 16. } else { 20. }))
            .when(beside, |page| page.pt(px(24.)).pb(px(12.)))
            .child(begins)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_can_be_asked_follows_what_was_open() {
        let of = |provider: &str| {
            let mut seen = OnScreen {
                name: Ok("A".into()),
                icon: "draft",
                context: Default::default(),
            };
            seen.context.provider_id = provider.into();
            suggested(Some(&seen))
        };
        assert!(suggested(None).is_empty());
        assert_eq!(of("office.sheet")[0].0, "summarizeSheet");
        assert_eq!(of("drive.pdf"), [("summarizeFile", None)]);
        assert_eq!(of("mail.thread")[1].1, Some(Action::Mail("draftReply")));
        assert_eq!(of("chat.conversation").len(), 3);
    }
}
