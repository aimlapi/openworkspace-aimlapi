//! Conversations with a model the person pays for themselves. How much of the workspace it may read, the organization
//! says: nothing at all, some apps, or what the person may read. The page's are `WorkspaceChat` and `TextChat` of
//! `ModelSettings.tsx`. Nothing of it is kept in the history.

use crate::{drawn::WIDTH, mode::Mode, talk::Talk};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render,
    ScrollHandle, SharedString, Styled, Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable,
    input::{InputEvent, Textarea, TextareaState},
};
use ows_api::models::{
    KeyAsk, KeyAskInput, KeyGet, KeyGetInput, KeyGetOutput, key_ask::HistoryItem,
};
use ows_ui::{
    Calls, Loaded, Named, Off, Page, Paints, Route, Words,
    board::{press, press_first},
    markdown::markdown,
    open,
    parts::{
        card, column, empty, failed, heading, main_head, quiet, row, toast_problem, waiting_rows,
    },
};

/// How many of the last questions go with the next one: the service remembers nothing itself.
const REMEMBERED: usize = 10;

pub struct OwnModel {
    key: Loaded<KeyGetOutput>,
    /// The conversation, and what it is held with.
    chat: Option<(With, Chat)>,
}
/// A key's ticket, and how much of the workspace may go with it.
type With = (String, String);
enum Chat {
    Workspace(Entity<Talk>),
    Text(Entity<TextChat>),
}

/// What the person's own model may read, in words.
pub fn reach(key: &KeyGetOutput, cx: &App) -> SharedString {
    let sources = key.sources.iter();
    let sources = sources.map(|source| cx.text(&format!("copilot.keys.{source}")).to_string());
    let sources = [("apps", sources.collect::<Vec<_>>().join(", ").into())];
    match key.mode.as_str() {
        "off" => cx.text("copilot.keys.suspended"),
        "custom" => cx.text_with("copilot.keys.custom", &sources),
        mode => cx.text(&format!("copilot.keys.{mode}")),
    }
}
/// Whose model answers, and that the person pays for it.
pub fn bound(key: &KeyGetOutput, cx: &App) -> Option<SharedString> {
    let active = key.active.as_ref()?;
    let provider = key.providers.iter().find(|one| one.id == active.preset);
    let provider = provider.map_or(&active.preset, |provider| &provider.name);
    let given = [("name", provider.into()), ("model", (&active.model).into())];
    Some(cx.text_with("copilot.keys.bound", &given))
}

impl OwnModel {
    pub fn new(_: &mut Window, _: &mut Context<Self>) -> Self {
        Self {
            key: Loaded::Waiting,
            chat: None,
        }
    }

    /// Asks whether the key still counts. No event tells of it, so this is asked when the page is opened and when an
    /// answer is refused.
    fn read(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.call_in::<KeyGet>(window, KeyGetInput {}, |this, answer, window, cx| {
            this.key.take(answer);
            this.begin(false, window, cx);
        });
    }

    /// Holds the conversation the key allows. Another key, or another reach, begins another one.
    fn begin(&mut self, anew: bool, window: &mut Window, cx: &mut Context<Self>) {
        let key = self.key.ready().filter(|key| key.mode != "off");
        let with =
            key.and_then(|key| Some((key.active.as_ref()?.ticket.clone(), key.mode.clone())));
        let Some((ticket, mode)) = with else {
            self.chat = None;
            return cx.notify();
        };
        let with = (ticket.clone(), mode.clone());
        let known = self.chat.as_ref().is_some_and(|(of, _)| *of == with);
        if known && !anew {
            return cx.notify();
        }
        let chat = match mode.as_str() {
            "text" => {
                let chat = cx.new(|cx| TextChat::new(ticket, window, cx));
                cx.subscribe_in(&chat, window, |this, _, _: &Refused, window, cx| {
                    this.read(window, cx);
                })
                .detach();
                Chat::Text(chat)
            }
            _ => Chat::Workspace(cx.new(|cx| Talk::new(Mode::Own(ticket), window, cx))),
        };
        self.chat = Some((with, chat));
        cx.notify();
    }
}

impl Page for OwnModel {
    fn go(&mut self, _: &Route, window: &mut Window, cx: &mut Context<Self>) {
        self.read(window, cx);
    }
    fn shown(&mut self, shown: bool, _: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, Chat::Workspace(talk))) = &self.chat {
            talk.update(cx, |talk, cx| talk.attend(shown, cx));
        }
    }
}

impl Render for OwnModel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = press("own-settings", "copilot.keys.back", cx)
            .on_click(|_, window, cx| open(Route::of(["agent", "models"]), window, cx));
        let body = match (&self.key, &self.chat) {
            (Loaded::Waiting, _) => waiting_rows(4).into_any_element(),
            (Loaded::Failed(error), _) => {
                let again = cx.listener(|this, _, window, cx| this.read(window, cx));
                failed(error, again, cx).into_any_element()
            }
            (_, Some((_, Chat::Workspace(talk)))) => talk.clone().into_any_element(),
            (_, Some((_, Chat::Text(chat)))) => chat.clone().into_any_element(),
            (Loaded::Ready(_), None) => {
                let none = cx.text("copilot.ownModel.none");
                empty("tune", none, None, cx).into_any_element()
            }
        };
        let key = self.key.ready();
        let about = key.filter(|_| self.chat.is_some()).map(|key| {
            column()
                .flex_none()
                .relative()
                .px(px(20.))
                .py(px(8.))
                .children(bound(key, cx))
                .child(quiet(reach(key, cx), cx))
                .named("own-model")
        });
        let new = self.chat.is_some().then(|| {
            press("new-own-chat", "copilot.keys.start", cx)
                .on_click(cx.listener(|this, _, window, cx| this.begin(true, window, cx)))
        });
        column()
            .size_full()
            .child(
                main_head(cx)
                    .child(heading(cx.text("copilot.keys.personal")).flex_1())
                    .children(new)
                    .child(settings),
            )
            .children(about)
            .child(div().flex_1().min_h_0().child(body))
    }
}

/// The provider or the organization did not let the model answer.
struct Refused;
impl EventEmitter<Refused> for TextChat {}

/// Words alone, with nothing of the workspace. It is gone when the page is.
struct TextChat {
    ticket: String,
    turns: Vec<HistoryItem>,
    field: Entity<TextareaState>,
    busy: bool,
    scroll: ScrollHandle,
}

impl TextChat {
    fn new(ticket: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = cx.text("copilot.keys.write");
        let field = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 8)
                .submit_on_enter(true)
                .placeholder(hint)
        });
        cx.subscribe_in(&field, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { shift: false, .. }) {
                this.ask(window, cx);
            }
        })
        .detach();
        Self {
            ticket,
            turns: vec![],
            field,
            busy: false,
            scroll: ScrollHandle::new(),
        }
    }

    fn ask(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = self.field.read(cx).value().trim().to_owned();
        if self.busy || prompt.is_empty() {
            return;
        }
        self.busy = true;
        let from = self.turns.len().saturating_sub(REMEMBERED);
        let input = KeyAskInput {
            ticket: self.ticket.clone(),
            prompt: prompt.clone(),
            history: self.turns[from..].to_vec(),
        };
        cx.call_in::<KeyAsk>(window, input, move |this, answer, window, cx| {
            this.busy = false;
            match answer {
                Ok(answer) => {
                    let answer = answer.text;
                    this.turns.push(HistoryItem { prompt, answer });
                    let field = this.field.clone();
                    field.update(cx, |field, cx| field.set_value("", window, cx));
                    this.scroll.scroll_to_bottom();
                }
                Err(error) => {
                    toast_problem(&error, window, cx);
                    cx.emit(Refused);
                }
            }
        });
        cx.notify();
    }

    fn turn(&self, at: usize, cx: &App) -> AnyElement {
        let turn = &self.turns[at];
        let paint = cx.paint();
        let asked = row().w_full().justify_end().child(
            div()
                .max_w(px(560.))
                .px(px(14.))
                .py(px(8.))
                .rounded(px(16.))
                .bg(paint.primary_container)
                .text_color(paint.on_primary_container)
                .child(SharedString::from(&turn.prompt)),
        );
        let text = markdown(("own-answer", at), turn.answer.clone(), cx);
        let answer = card(cx).relative().p(px(14.)).child(text);
        column()
            .w_full()
            .gap(px(10.))
            .child(asked)
            .child(answer.named("own-answer"))
            .into_any_element()
    }
}

impl Render for TextChat {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let turns = (0..self.turns.len()).map(|at| self.turn(at, cx));
        let turns: Vec<_> = turns.collect();
        let field = Textarea::new(&self.field)
            .aria_label(cx.text("copilot.keys.write"))
            .off(self.busy, cx);
        let send = press_first("ask-own", "copilot.keys.send", cx)
            .loading(self.busy)
            .disabled(self.busy)
            .on_click(cx.listener(|this, _, window, cx| this.ask(window, cx)));
        let width = |part: gpui::Div| part.w_full().max_w(px(WIDTH)).mx_auto();
        column()
            .size_full()
            .child(
                div()
                    .id("own-turns")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p(px(20.))
                    .child(width(column()).gap(px(20.)).children(turns)),
            )
            .child(
                div().flex_none().px(px(20.)).pb(px(16.)).child(
                    width(column())
                        .gap(px(8.))
                        .child(div().relative().w_full().child(field).named("field"))
                        .child(row().justify_end().child(send)),
                ),
            )
    }
}
