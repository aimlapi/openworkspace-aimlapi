//! The conversations with the assistant that there were, the latest first, and the addresses that open one.

use crate::talk::{Talk, Talked};
use gpui::{Context, Entity, SharedString, Subscription, Window};
use ows_api::copilot::{
    SessionList, SessionListInput, SessionRemove, SessionRemoveInput, session_list::Session,
};
use ows_ui::{
    Calls, Loaded, Route, Words,
    parts::{confirm, toast_problem},
};

/// They stand beside the conversation that is open, on Copilot's own page and in its panel.
pub struct Past {
    pub sessions: Loaded<Vec<Session>>,
    talk: Entity<Talk>,
    _heard: [Subscription; 2],
}

impl Past {
    pub fn new(talk: &Entity<Talk>, cx: &mut Context<Self>) -> Self {
        let told = cx.subscribe(talk, |this, _, _: &Talked, cx| this.read(cx));
        let changed = cx.follow(&["copilot.run.", "copilot.session."], Self::read);
        let mut this = Self {
            sessions: Loaded::Waiting,
            talk: talk.clone(),
            _heard: [told, changed],
        };
        this.read(cx);
        this
    }

    /// What a conversation is called.
    pub fn title(&self, id: &str) -> Option<SharedString> {
        let mut all = self.sessions.ready()?.iter();
        let one = all.find(|session| session.id == id)?;
        Some(SharedString::from(&one.title))
    }

    pub fn read(&mut self, cx: &mut Context<Self>) {
        cx.read::<SessionList>("", SessionListInput::default(), |this, answer, cx| {
            this.sessions.take(answer);
            cx.notify();
        });
    }

    pub fn remove(&mut self, session: &Session, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        let named = [("title", (&session.title).into())];
        let id = session.id.clone();
        confirm(
            cx.text_with("copilot.deleteConversation", &named),
            cx.text("copilot.deleteConversation.lead"),
            cx.text("copilot.delete"),
            true,
            move |window, cx| {
                let id = id.clone();
                _ = view.update(cx, |_, cx| {
                    let input = SessionRemoveInput { id: id.clone() };
                    cx.call_in::<SessionRemove>(window, input, move |this, answer, window, cx| {
                        if let Err(error) = answer {
                            return toast_problem(&error, window, cx);
                        }
                        if this.talk.read(cx).session.as_ref() == Some(&id) {
                            this.talk.update(cx, |talk, cx| talk.show(None, window, cx));
                        }
                        this.read(cx);
                    });
                });
            },
            window,
            cx,
        );
    }
}

impl Talk {
    /// Opens the conversation an address is about, with what it brings: `conversation=<id>` or `new=1`, and what
    /// another app asks about: `prompt=<words>`, `project=<id>`, more than once for several, and `file=<id>`. Nothing
    /// is sent: the person changes the words, and asks.
    pub fn converse(&mut self, route: &Route, window: &mut Window, cx: &mut Context<Self>) {
        let composer = self.composer.clone();
        let projects = route.query.iter().filter(|(name, _)| name == "project");
        let projects: Vec<_> = projects.map(|(_, id)| id.clone()).collect();
        let words = route.get("prompt").unwrap_or_default().to_owned();
        let brings = !words.is_empty() || !projects.is_empty();
        // Back at an address whose words are still in the field: the person may have changed them.
        if brings && self.brought.as_ref() == Some(route) && !composer.read(cx).text(cx).is_empty()
        {
            return composer.update(cx, |composer, cx| composer.focus(window, cx));
        }
        self.brought = brings.then(|| route.clone());
        if let Some(session) = route.get("conversation") {
            self.show(Some(session.to_owned()), window, cx);
        } else if route.get("new").is_some() || !projects.is_empty() {
            self.show(None, window, cx);
        } else {
            composer.update(cx, |composer, cx| composer.focus(window, cx));
        }
        composer.update(cx, |composer, cx| {
            composer.begin(projects, words, window, cx);
            if let Some(file) = route.get("file") {
                composer.take_file(file, window, cx);
            }
        });
    }
}
