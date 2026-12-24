//! What a new conversation begins with: a greeting, and what can be asked first, by what the person had open.

use crate::{
    composer::{Action, Composer},
    drawn::WIDTH,
    mode::Mode,
    on_screen::{self, OnScreen},
    talk::Talk,
};
use gpui::{
    App, Context, Entity, FontWeight, IntoElement, ParentElement, Render, SharedString, Styled,
    Window, div, prelude::*, px,
};
use ows_ui::{
    Named, Paints, Route, Words, Workspace, open,
    parts::{column, quiet, row, symbol},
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
}

/// Something to begin with: its icon, what it says, a word on it, and what it does.
struct Card {
    /// What a tour calls it.
    name: SharedString,
    icon: &'static str,
    words: SharedString,
    lead: SharedString,
    press: Rc<Press>,
}
type Press = dyn Fn(&mut Window, &mut App);

impl Welcome {
    pub fn new(talk: Entity<Talk>, cx: &mut Context<Self>) -> Self {
        cx.observe(&talk, |_, _, cx| cx.notify()).detach();
        let composer = talk.read(cx).composer.clone();
        cx.observe(&composer, |_, _, cx| cx.notify()).detach();
        Self { talk }
    }

    fn ask(&self, id: &str, about: Option<OnScreen>, action: Option<Action>, cx: &App) -> Card {
        let words = cx.text(&format!("copilot.suggest.{id}"));
        let (talk, said) = (self.talk.clone(), words.to_string());
        let ask = move |window: &mut Window, cx: &mut App| {
            talk.update(cx, |talk, cx| {
                talk.suggest(said.clone(), about.clone(), action, window, cx);
            });
        };
        Card {
            name: SharedString::from(id),
            icon: "lightbulb",
            words,
            lead: SharedString::default(),
            press: Rc::new(ask),
        }
    }

    /// What can be asked first, and what the parts of Copilot do with the place the person comes from.
    fn cards(&self, cx: &App) -> Vec<Card> {
        if self.talk.read(cx).mode == Mode::SetUp {
            let all = ["setupSite", "setupGroups", "setupPolicy"];
            return all.map(|id| self.ask(id, None, None, cx)).into();
        }
        let composer = self.talk.read(cx).composer.read(cx);
        let seen = composer.seen().cloned();
        let about = suggested(seen.as_ref()).into_iter();
        let mut cards: Vec<_> = about
            .map(|(id, action)| self.ask(id, seen.clone(), action, cx))
            .collect();
        cards.extend(parts(composer).into_iter().map(|(to, icon, name)| {
            let part = SharedString::from(to.part(1).unwrap_or_default());
            let go = move |window: &mut Window, cx: &mut App| open(to.clone(), window, cx);
            Card {
                name: part,
                icon,
                words: cx.text(name),
                lead: SharedString::default(),
                press: Rc::new(go),
            }
        }));
        // What can always be asked is not about what was open.
        let general: &[&str] = match cards.is_empty() {
            true => &["whatCanYouDo", "recentFiles", "newSheet"],
            false => &["whatCanYouDo"],
        };
        cards.extend(general.iter().map(|id| self.ask(id, None, None, cx)));
        // A skill is named in the field, for the person to say what it is used on.
        cards.extend(composer.skills().iter().take(2).map(|skill| {
            let words = format!("@{} ", skill.name);
            let (talk, said) = (self.talk.clone(), words.clone());
            let write = move |window: &mut Window, cx: &mut App| {
                let composer = talk.read(cx).composer.clone();
                composer.update(cx, |one, cx| one.write(&said, window, cx));
            };
            Card {
                name: (&skill.name).into(),
                icon: "bolt",
                words: words.into(),
                lead: (&skill.description).into(),
                press: Rc::new(write),
            }
        }));
        cards
    }
}

fn greeting(cx: &App) -> SharedString {
    let name = Workspace::of(cx).me.user.name.clone();
    let first = name.split_whitespace().next().unwrap_or(&name).to_owned();
    cx.text_with("copilot.greeting", &[("name", first.into())])
}

/// What the conversation with one's own agent begins with, before either said anything.
pub struct Hello;
impl Render for Hello {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let greeting = div()
            .text_size(px(28.))
            .font_weight(FontWeight::MEDIUM)
            .child(greeting(cx));
        column()
            .relative()
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(8.))
            .child(greeting)
            .child(quiet(cx.text("copilot.howCanIHelp"), cx))
            .named("hello")
    }
}

impl Render for Welcome {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let greeting = match self.talk.read(cx).mode {
            Mode::SetUp => cx.text("copilot.setup.help.intro"),
            _ => greeting(cx),
        };
        let cards = self.cards(cx).into_iter().map(|card| {
            let name = format!("suggest {}", card.name);
            column()
                .id(SharedString::from(name.clone()))
                .relative()
                .w(px(230.))
                .gap(px(6.))
                .p(px(14.))
                .rounded(px(12.))
                .border_1()
                .border_color(paint.outline_variant)
                .cursor_pointer()
                .hover(|part| part.bg(paint.surface_hover))
                .child(symbol(card.icon).size(px(18.)).text_color(paint.primary))
                .child(div().child(card.words))
                .when(!card.lead.is_empty(), |part| {
                    part.child(quiet(card.lead, cx).line_clamp(2).text_ellipsis())
                })
                .on_click(move |_, window, cx| (card.press)(window, cx))
                .named(name)
        });
        let cards: Vec<_> = cards.collect();
        column()
            .size_full()
            .items_center()
            .justify_center()
            .px(px(20.))
            .child(
                column()
                    .relative()
                    .w_full()
                    .max_w(px(WIDTH))
                    .gap(px(24.))
                    .child(
                        div()
                            .text_size(px(28.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(greeting),
                    )
                    .child(
                        row()
                            .items_stretch()
                            .flex_wrap()
                            .gap(px(12.))
                            .children(cards),
                    )
                    .named("welcome"),
            )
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
