//! What is spoken in a conversation: the messages a person says to their agent, and the answers that are read to them.
//! One answer is read at a time. Reading ends once the person writes, asks something new or leaves the conversation.

use crate::{
    mode::Mode,
    on_call::on_call,
    talk::{Row, Talk, Talked},
};
use gpui::{
    AnyElement, AnyView, AppContext, Context, Entity, IntoElement, ParentElement, SharedString,
    Subscription, prelude::*, px,
};
use gpui_component::{Disableable, Sizable};
use ows_api::{
    copilot::{
        AgentVoiceGet, AgentVoiceGetInput, AgentVoiceSend, AgentVoiceSendInput, RunSpeak,
        RunSpeakInput, SpeechGet as ChoiceGet, SpeechGetInput as ChoiceGetInput,
    },
    models::{SpeechGet, SpeechGetInput, SpeechGetOutput},
};
use ows_client::Api;
use ows_ui::{
    Answer, Calls, Named, Route, Words,
    parts::{column, icon_button, quiet, toast},
    voice::{Clip, Player},
    workspace::open_in_browser,
};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

/// `COPILOT_SPEECH_USE` of platform/core/src/voice.ts.
pub const USE: &str = concat!("copilot.", "speech");

/// Who reads answers here, and the answer that is read.
#[derive(Default)]
pub struct Aloud {
    /// None until the workspace has said it.
    reader: Option<SpeechGetOutput>,
    reading: Option<Reading>,
    /// Whether the person has the conversation in front of them. Nothing begins to speak behind their back.
    attended: bool,
}

struct Reading {
    run: String,
    /// What is read. An answer changes when its sources do, and is not read on then.
    answer: String,
    player: Entity<Player>,
    /// Whether the workspace read only the beginning of a long answer.
    part: Arc<AtomicBool>,
    _changed: Subscription,
}

/// Who reads, and whether the person wants each new answer read.
fn asked(api: &Api) -> Answer<(SpeechGetOutput, bool)> {
    let input = SpeechGetInput {
        r#use: USE.into(),
        voices: None,
    };
    let reader = api.call::<SpeechGet>(&input)?;
    let choice = api.call::<ChoiceGet>(&ChoiceGetInput::default())?;
    Ok((reader, choice.read_aloud))
}

/// The voice of a device is the browser's: the client has none of its own.
fn only_in_browser(reader: &SpeechGetOutput) -> bool {
    let other = |engine: &String| engine != "server";
    reader.engine.as_deref() != Some("server") && reader.engines.iter().any(other)
}

impl Talk {
    /// Asks the workspace who reads answers here.
    pub fn ask_who_reads(&mut self, cx: &mut Context<Self>) {
        cx.work(
            |api| asked(&api),
            |this, answer, cx| {
                if let Ok((reader, _)) = answer {
                    this.aloud.reader = Some(reader);
                    cx.notify();
                }
            },
        );
    }

    /// The person came to the conversation, or left it.
    pub fn attend(&mut self, here: bool, cx: &mut Context<Self>) {
        self.aloud.attended = here;
        if !here {
            self.stop_reading(cx);
        }
    }

    pub fn stop_reading(&mut self, cx: &mut Context<Self>) {
        if let Some(reading) = self.aloud.reading.take() {
            reading.player.update(cx, Player::stop);
            self.remeasure(&reading.run);
            cx.notify();
        }
    }

    /// Reading ends where the answer that is read is not there any more, or says something else.
    pub fn check_reading(&mut self, cx: &mut Context<Self>) {
        let Some(reading) = &self.aloud.reading else {
            return;
        };
        let same =
            |row: &Row| row.turn.run.id == reading.run && row.turn.run.answer == reading.answer;
        if !self.rows.iter().any(same) {
            self.stop_reading(cx);
        }
    }

    /// An answer has come. It is read by itself where the person wants that and has the conversation in front of them.
    /// While they are on a call with their agent, the call reads.
    pub fn answer_came(&mut self, run: String, cx: &mut Context<Self>) {
        if !self.aloud.attended || on_call(cx) {
            return;
        }
        // What the person chose may have changed since the conversation was opened, here or in the browser.
        cx.work(
            |api| asked(&api),
            move |this, answer, cx| {
                let Ok((reader, always)) = answer else { return };
                let reads = reader.engine.as_deref() == Some("server");
                this.aloud.reader = Some(reader);
                if always && reads && this.aloud.attended {
                    this.read_aloud(&run, cx);
                }
            },
        );
    }

    fn read_aloud(&mut self, run: &str, cx: &mut Context<Self>) {
        let Some(row) = self.rows.iter().find(|row| row.turn.run.id == run) else {
            return;
        };
        let answer = row.turn.run.answer.clone();
        if answer.trim().is_empty() {
            return;
        }
        self.stop_reading(cx);
        let part = Arc::new(AtomicBool::new(false));
        let (id, is_part) = (run.to_owned(), part.clone());
        let place = self.in_browser();
        let player = cx.new(|cx| {
            let fetch = move |api: &Api| {
                let spoken = api.call::<RunSpeak>(&RunSpeakInput { id: id.clone() })?;
                is_part.store(!spoken.complete, Ordering::Relaxed);
                Ok((spoken.audio, spoken.media_type))
            };
            Player::new(None, vec![], fetch, cx).or_in_browser(place)
        });
        let read = run.to_owned();
        let changed = cx.observe(&player, move |this, player, cx| {
            let player = player.read(cx);
            let stays = player.plays() || player.is_busy() || player.is_paused();
            if !stays && player.problem().is_none() {
                // It was read to its end.
                return this.stop_reading(cx);
            }
            // It is as high as what it says: how it goes, or why it does not.
            this.remeasure(&read);
            cx.notify();
        });
        player.update(cx, Player::play);
        self.aloud.reading = Some(Reading {
            run: run.to_owned(),
            answer,
            player,
            part,
            _changed: changed,
        });
        self.remeasure(run);
        cx.notify();
    }

    /// Where the page has this conversation.
    pub fn in_browser(&self) -> Route {
        match self.mode {
            Mode::Private => Route::of(["chat", "agent"]),
            _ => Route::of(["copilot"]),
        }
    }

    /// The button that reads an answer aloud, and stops.
    pub fn reads(&self, at: usize, cx: &mut Context<Self>) -> AnyElement {
        let run = self.rows[at].turn.run.id.clone();
        let reader = self.aloud.reader.as_ref();
        if reader.is_some_and(only_in_browser) {
            let place = self.in_browser();
            let button = icon_button(("aloud", at), "volume_up", cx.text("copilot.readInBrowser"));
            let button = button.small().on_click(move |_, window, cx| {
                toast(cx.text("copilot.voiceOpened"), window, cx);
                open_in_browser(&place, cx);
            });
            return button.named("read-aloud").into_any_element();
        }
        let reading = self.aloud.reading.as_ref();
        let reading = reading.filter(|reading| reading.run == run);
        if reading.is_some_and(|reading| reading.player.read(cx).plays()) {
            let button = icon_button(("aloud", at), "stop", cx.text("copilot.read.stop"));
            let button = button
                .small()
                .on_click(cx.listener(|this, _, _, cx| this.stop_reading(cx)));
            return button.named("stop-reading").into_any_element();
        }
        // A reason stands in place of what the button does, and turns it off.
        let none = reader.filter(|reader| reader.state != "ready");
        let none = none.map(|reader| match &reader.reason {
            Some(reason) => SharedString::from(reason),
            None => cx.text("copilot.read.unavailable"),
        });
        let off = none.is_some();
        let words = none.unwrap_or_else(|| cx.text("copilot.read.start"));
        icon_button(("aloud", at), "volume_up", words)
            .small()
            .disabled(off)
            .on_click(cx.listener(move |this, _, _, cx| this.read_aloud(&run, cx)))
            .named("read-aloud")
            .into_any_element()
    }

    /// How far the reading of an answer is, while it is read.
    pub fn read_of(&self, at: usize, cx: &Context<Self>) -> Option<AnyElement> {
        let reading = self.aloud.reading.as_ref()?;
        if reading.run != self.rows[at].turn.run.id {
            return None;
        }
        let part = reading.part.load(Ordering::Relaxed).then(|| {
            let how = [("how", cx.text("copilot.read.speaking").into())];
            quiet(cx.text_with("copilot.read.partial", &how), cx)
        });
        let read = column().relative().gap(px(4.));
        let read = read.child(reading.player.clone()).children(part);
        Some(read.named("reading").into_any_element())
    }

    /// Sends what the person said to their agent. The words are taken from the recording, and asked like others.
    pub fn say_aloud(&mut self, clip: &Clip, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        self.stop_reading(cx);
        self.problem = None;
        let composer = self.composer.read(cx);
        let sources = composer.sources.iter();
        let sources: Vec<_> = sources.map(|source| source.selection("")).collect();
        let input = AgentVoiceSendInput {
            id: clip.id.clone(),
            session: session.clone(),
            generation: self.generation,
            source_selection: (!sources.is_empty()).then_some(sources),
            media_type: Clip::KIND.into(),
            audio: clip.base64(),
            language: composer.language().map(str::to_owned),
        };
        cx.call::<AgentVoiceSend>(input, move |this, answer, cx| {
            let trouble = match answer {
                Ok(run) => {
                    if this.session.as_ref() == Some(&session) {
                        this.takes(run, cx);
                    }
                    None
                }
                Err(error) => Some(error),
            };
            this.composer
                .update(cx, |composer, cx| composer.said(trouble, cx));
            cx.emit(Talked::Changed);
        });
    }

    /// The recording a question was said in, to hear it again.
    pub fn recording(&mut self, at: usize, cx: &mut Context<Self>) -> Option<AnyView> {
        let row = &mut self.rows[at];
        if row.turn.run.voice_message != Some(true) {
            return None;
        }
        let run = row.turn.run.id.clone();
        let make = || {
            let player = cx.new(|cx| {
                let fetch = move |api: &Api| {
                    let input = AgentVoiceGetInput { run: run.clone() };
                    let kept = api.call::<AgentVoiceGet>(&input)?;
                    Ok((kept.audio, kept.media_type))
                };
                let place = Route::of(["chat", "agent"]);
                Player::new(None, vec![], fetch, cx).or_in_browser(place)
            });
            player.into()
        };
        let view = row.views.entry("recording".into()).or_insert_with(make);
        Some(view.clone())
    }
}
