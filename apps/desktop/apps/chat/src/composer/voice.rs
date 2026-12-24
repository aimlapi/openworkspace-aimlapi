//! Speaking instead of writing: a voice message, or words that go into the field to be read before they are sent.
//! Where the workspace has a speech model, a small menu beside the button chooses between the two.

use super::Composer;
use crate::wire::{Post, SendVoice};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, EventEmitter, FocusHandle, IntoElement,
    ParentElement, Styled, Subscription, Window, div, px,
};
use gpui_component::{
    Sizable,
    button::Button,
    menu::{DropdownMenu, PopupMenuItem},
};
use ows_api::chat;
use ows_client::dictation::fitted;
use ows_ui::{
    Calls, Named, Words, Workspace,
    parts::{column, icon_button, quiet, row, symbol},
    voice::{Clip, Dictated, Dictation, Recorded, Recorder},
};

/// Under which name the client keeps what the button does.
const MODE: &str = "chat.voiceMode";

/// A voice message that arrived.
pub struct Spoken(pub Post);
impl EventEmitter<Spoken> for Composer {}

pub struct Speech {
    recorder: Entity<Recorder>,
    dictation: Entity<Dictation>,
    /// The person would rather have words than a voice message.
    dictates: bool,
    _heard: [Subscription; 2],
}
impl Speech {
    pub fn new(field: FocusHandle, window: &mut Window, cx: &mut Context<Composer>) -> Self {
        let recorder = cx.new(Recorder::new);
        let dictation = cx.new(|cx| Dictation::new("chat.voice", window, cx).into_field(field));
        let recorded = cx.subscribe(&recorder, |this, _, event, cx| match event {
            Recorded::Changed => cx.notify(),
            Recorded::Send(clip) => this.send_voice(clip, cx),
        });
        let dictated = cx.subscribe_in(&dictation, window, |this, _, event, window, cx| {
            if let Dictated::Said { text, language, .. } = event {
                let field = this.field.read(cx);
                let (whole, at) = (field.value(), field.selected_range());
                let words = fitted(&whole[..at.start], &whole[at.end..], text, language);
                this.insert(&words, window, cx);
            }
            cx.notify();
        });
        let mode: Option<String> = Workspace::of(cx).store.choice(MODE);
        Self {
            recorder,
            dictation,
            dictates: mode.as_deref() == Some("dictate"),
            _heard: [recorded, dictated],
        }
    }
    pub fn is_busy(&self, cx: &App) -> bool {
        self.recorder.read(cx).is_busy() || self.dictation.read(cx).is_busy()
    }
}

impl Composer {
    /// Whether one may speak here, and send a voice message.
    fn speaks(&self) -> (bool, bool) {
        let room = &self.room;
        let speaks = room.kind() != "ephemeral" && !self.is_editing() && room.allows("post");
        let private = room.0.encrypted == Some(true);
        // What is said where nobody else reads along is not heard by the workspace either.
        let speaks = speaks && !private;
        (speaks, speaks && room.allows("voiceMessage"))
    }
    /// Whether the button gives words now, and whether there is a choice.
    fn mode(&self, speech: &Speech, cx: &App) -> (bool, bool) {
        let (_, records) = self.speaks();
        let hears = speech.dictation.read(cx).is_there();
        (!records || (hears && speech.dictates), records && hears)
    }

    /// The button, and the menu beside it where there is a choice. While one speaks it takes the place of all tools.
    pub fn speech(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (true, records) = self.speaks() else {
            return None;
        };
        let speech = self.speech.as_ref()?;
        let (dictates, choice) = self.mode(speech, cx);
        let (recorder, dictation) = (&speech.recorder, &speech.dictation);
        if speech.is_busy(cx) {
            let busy = if recorder.read(cx).is_busy() {
                recorder.clone().into_any_element()
            } else {
                dictation.clone().into_any_element()
            };
            return Some(busy);
        }
        if dictates {
            // Without a speech model there is nothing to choose, as in the page.
            let there = dictation.read(cx).is_there();
            let hints = self.room.people().iter().map(|one| one.name.clone());
            let hints: Vec<_> = hints.collect();
            dictation.update(cx, |dictation, _| dictation.hints(hints));
            let button = there.then(|| dictation.clone().into_any_element());
            let line = row().children(button);
            return Some(
                line.children(choice.then(|| self.choice(true, cx)))
                    .into_any_element(),
            );
        }
        if let (true, Some(seconds)) = (records, self.room.0.voice_message_seconds) {
            let seconds = u32::try_from(seconds).unwrap_or(u32::MAX);
            recorder.update(cx, |recorder, _| recorder.longest(seconds));
        }
        let line = row().child(recorder.clone());
        Some(
            line.children(choice.then(|| self.choice(false, cx)))
                .into_any_element(),
        )
    }

    fn choice(&self, dictates: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let button = icon_button(
            "voice-mode",
            "arrow_drop_down",
            cx.text("chat.voice.choose"),
        );
        let menu = Button::dropdown_menu(button.small(), move |menu, _, cx| {
            let modes = [
                (
                    false,
                    "mic",
                    "chat.voice.messageMode",
                    "chat.voice.messageHelp",
                ),
                (
                    true,
                    "speech_to_text",
                    "chat.voice.dictate",
                    "chat.voice.dictateHelp",
                ),
            ];
            modes
                .into_iter()
                .fold(menu, |menu, (words, icon, label, help)| {
                    let (view, label, help) = (view.clone(), cx.text(label), cx.text(help));
                    let read = label.clone();
                    let item = PopupMenuItem::element(move |_, cx| {
                        let chosen = (words == dictates).then(|| symbol("check").size(px(18.)));
                        row()
                            .relative()
                            .gap(px(10.))
                            .py(px(4.))
                            .child(symbol(icon).size(px(20.)))
                            .child(
                                column()
                                    .flex_1()
                                    .child(label.clone())
                                    .child(quiet(help.clone(), cx)),
                            )
                            .child(div().size(px(18.)).children(chosen))
                            .named(if words { "mode-dictate" } else { "mode-record" })
                    });
                    menu.item(item.accessibility_label(read).on_click(move |_, _, cx| {
                        view.update(cx, |this, cx| this.choose_mode(words, cx));
                    }))
                })
        });
        div().relative().child(menu).named("voice-mode")
    }
    fn choose_mode(&mut self, dictates: bool, cx: &mut Context<Self>) {
        let mode = if dictates { "dictate" } else { "record" };
        Workspace::of(cx).store.choose(MODE, &mode);
        if let Some(speech) = &mut self.speech {
            speech.dictates = dictates;
        }
        cx.notify();
    }

    /// Begins to dictate or ends it, where the button does so.
    pub fn dictate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(speech) = self.speech.as_ref().filter(|_| self.speaks().0) else {
            return;
        };
        if self.mode(speech, cx).0 && !speech.recorder.read(cx).is_busy() {
            let dictation = speech.dictation.clone();
            dictation.update(cx, |dictation, cx| dictation.toggle(window, cx));
        }
    }

    /// What Enter and Escape do in the field while one dictates: all of it was said, or it is forgotten.
    pub fn ends_dictation(&self, keeps: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let dictation = self.speech.as_ref().map(|speech| speech.dictation.clone());
        let Some(dictation) = dictation.filter(|dictation| dictation.read(cx).is_busy()) else {
            return false;
        };
        dictation.update(cx, |dictation, cx| match keeps {
            true => dictation.finish(false, window, cx),
            false => dictation.forget(window, cx),
        });
        true
    }

    /// Unlike what is written, a recording is not kept for later: where it does not arrive it stays in the recorder.
    fn send_voice(&mut self, clip: &Clip, cx: &mut Context<Self>) {
        let quote = self.quote.as_ref().map(|quote| quote.id.clone());
        let input = chat::VoiceSendInput {
            conversation: self.room.id.clone(),
            audio: clip.base64(),
            media_type: Clip::KIND.into(),
            seconds: Some(clip.seconds),
            waveform: Some(clip.waveform.iter().map(|height| *height as f64).collect()),
            thread: self.thread.clone(),
            quote: quote.clone(),
            id: Some(clip.id.clone()),
            ..Default::default()
        };
        cx.call::<SendVoice>(input, move |this, answer, cx| {
            let trouble = match answer {
                Ok(post) => {
                    let quoted = this.quote.as_ref().map(|quote| &quote.id);
                    if quote.is_some() && quoted == quote.as_ref() {
                        this.quote = None;
                        this.keep(cx);
                    }
                    cx.emit(Spoken(post));
                    None
                }
                Err(error) => Some(error),
            };
            if let Some(speech) = &this.speech {
                let recorder = speech.recorder.clone();
                recorder.update(cx, |recorder, cx| recorder.sent(trouble, cx));
            }
            cx.notify();
        });
    }
}
