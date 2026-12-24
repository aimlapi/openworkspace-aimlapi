//! Speaking instead of typing: a button any field can take, and what stands in its place while one speaks: how loud it
//! is, how long, the words so far, forget and stop. The workspace's speech model turns what is said into text. The page
//! can fall back on the recognizer of its browser, which has no counterpart here: without a speech model the button is
//! off and says why.

use super::{Heard, Held, Mute, RATE, silence, sound, wav};
use crate::{
    CallError, Calls, Named, Paints, Words, Workspace,
    parts::{icon_button, quiet, row, toast_note},
    when,
};
use futures_channel::mpsc;
use futures_util::StreamExt;
use gpui::{
    Context, EntityId, EventEmitter, FocusHandle, IntoElement, KeyDownEvent, ParentElement, Render,
    SharedString, Styled, Subscription, Task, Window, div, prelude::*, px, relative,
};
use gpui_component::{
    Disableable, Selectable,
    button::{Button, ButtonVariants},
};
use ows_api::models::{VoiceGet, VoiceGetInput};
use ows_client::dictation::{Asked, Session, Speaker, Told, listen};
use std::collections::VecDeque;

/// The bars of the level while one speaks, and how much sound each stands for.
const LEVELS: usize = 32;
const PIECE: usize = RATE as usize / 25;
/// What is louder than this is speech, for the silence that ends it.
const LOUD: f32 = 0.018;

pub enum Dictated {
    /// It begins or ends: whoever draws it beside other tools looks at `is_busy` again.
    Changed,
    /// What was said, for the place of the cursor: `ows_client::dictation::fitted` gives it the spaces it needs there.
    Said {
        text: String,
        language: String,
        /// The person wants it sent with what the field holds. Never so without `may_send`.
        sends: bool,
        /// The organization has what is said here tidied: `models.voice.tidy` takes the text alone.
        tidy: bool,
    },
}

/// Whether there is a speech model for this field.
enum State {
    Unknown,
    Ready { tidy: bool },
    None(SharedString),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Idle,
    /// The microphone is on its way, or the workspace gets ready while one speaks.
    Opening,
    Listening,
    /// One said all of it, and the last words are awaited.
    Last,
}

enum Came {
    Heard(Heard),
    Told(Told),
}

pub struct Dictation {
    /// The use this field's module declared, such as `chat.voice`.
    what: &'static str,
    hints: Vec<String>,
    may_send: bool,
    state: State,
    forbidden: Option<SharedString>,
    phase: Phase,
    said: Option<SharedString>,
    words: SharedString,
    session: Session,
    speaker: Option<Speaker>,
    microphone: Option<Held>,
    /// How many values were said, and what of them is in no level yet.
    spoken: usize,
    rest: Vec<i16>,
    levels: VecDeque<f32>,
    /// Where the last loud piece ended.
    loud: Option<usize>,
    sends: bool,
    full: bool,
    focus: FocusHandle,
    /// Where the keys go once it ended.
    field: Option<FocusHandle>,
    turn: Task<()>,
    _returns: Subscription,
}
impl EventEmitter<Dictated> for Dictation {}

impl Dictation {
    pub fn new(what: &'static str, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // An administrator may have changed it meanwhile.
        let returns = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() && this.phase == Phase::Idle {
                this.look(cx);
            }
        });
        let this = Self {
            what,
            hints: vec![],
            may_send: false,
            state: State::Unknown,
            forbidden: None,
            phase: Phase::Idle,
            said: None,
            words: SharedString::default(),
            session: Session::default(),
            speaker: None,
            microphone: None,
            spoken: 0,
            rest: vec![],
            levels: still(),
            loud: None,
            sends: false,
            full: false,
            focus: cx.focus_handle(),
            field: None,
            turn: Task::ready(()),
            _returns: returns,
        };
        this.look(cx);
        this
    }

    /// Whether what is said may be sent at once: there is a button for it then, and the person's own choice of what
    /// finishing does counts. Without it, what is said is only put into the field.
    pub fn may_send(mut self) -> Self {
        self.may_send = true;
        self
    }
    /// The field that is spoken into. It has the keys again once this ended, whichever way.
    pub fn into_field(mut self, field: FocusHandle) -> Self {
        self.field = Some(field);
        self
    }
    /// Names and terms that are likely to be said, such as those of the people one writes to.
    pub fn hints(&mut self, hints: impl IntoIterator<Item = String>) {
        // The workspace takes fifty of a hundred letters.
        let short = |hint: String| hint.chars().take(100).collect::<String>();
        let hints = hints.into_iter().map(short);
        self.hints = hints.filter(|hint| !hint.is_empty()).take(50).collect();
    }
    /// Turns the button off and says why, or on again.
    pub fn forbid(&mut self, why: Option<SharedString>, cx: &mut Context<Self>) {
        self.forbidden = why;
        cx.notify();
    }
    /// Whether the workspace has a speech model for this field.
    pub fn is_there(&self) -> bool {
        matches!(self.state, State::Ready { .. })
    }
    pub fn is_busy(&self) -> bool {
        self.phase != Phase::Idle
    }

    fn look(&self, cx: &mut Context<Self>) {
        if Workspace::try_of(cx).is_none() {
            return;
        }
        let input = VoiceGetInput {
            r#use: self.what.into(),
            ..Default::default()
        };
        cx.call::<VoiceGet>(input, |this, answer, cx| {
            this.state = match answer {
                // Only what the workspace itself hears works here: nothing else was offered to it.
                Ok(state)
                    if state.state == "ready" && state.engine.as_deref() == Some("server") =>
                {
                    State::Ready {
                        tidy: state.tidy == Some(true),
                    }
                }
                Ok(state) => State::None(match state.reason {
                    Some(reason) => reason.into(),
                    None => cx.text("ui.voice.noModel"),
                }),
                // What was known stays while nothing answers.
                Err(CallError::Offline) if this.is_there() => return,
                Err(error) => State::None(cx.problem(&error)),
            };
            cx.emit(Dictated::Changed);
            cx.notify();
        });
    }

    fn turn_to(&mut self, phase: Phase, cx: &mut Context<Self>) {
        self.phase = phase;
        cx.emit(Dictated::Changed);
        cx.notify();
    }
    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(field) = &self.field
            && self.focus.contains_focused(window, cx)
        {
            field.focus(window, cx);
        }
        self.turn = Task::ready(());
        self.microphone = None;
        self.speaker = None;
        self.said = None;
        self.words = SharedString::default();
        self.turn_to(Phase::Idle, cx);
    }

    /// Begins, or ends what began: what the button and a shortcut do.
    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy() {
            return self.finish(self.ends_with_sending(), window, cx);
        }
        let may = self.is_there() && self.forbidden.is_none();
        let (true, Some(sound)) = (may, sound(cx)) else {
            return;
        };
        // What plays would be heard with the voice.
        silence(cx);
        self.focus.focus(window, cx);
        (self.spoken, self.loud, self.sends, self.full) = (0, None, false, false);
        (self.rest, self.levels) = (vec![], still());
        self.session = Session::default();
        self.said = Some(cx.text("ui.voice.starting"));
        self.turn_to(Phase::Opening, cx);
        let (tell, mut came) = mpsc::unbounded();
        let heard = tell.clone();
        let opens = sound.listen(Box::new(move |what| {
            let _ = heard.unbounded_send(Came::Heard(what));
        }));
        self.turn = cx.spawn_in(window, async move |this, cx| {
            let opened = opens.await.unwrap_or(Err(Mute::Missing));
            let opened = this.update_in(cx, |this, window, cx| match opened {
                Ok(microphone) => this.ask(microphone, tell, cx),
                Err(mute) => {
                    let why = match mute {
                        Mute::Denied => "ui.voice.permission",
                        Mute::Missing | Mute::Other(_) => "ui.voice.noMicrophone",
                    };
                    this.reset(window, cx);
                    toast_note(cx.text(why), window, cx);
                }
            });
            if opened.is_err() {
                return;
            }
            while let Some(what) = came.next().await {
                let goes_on = this.update_in(cx, |this, window, cx| {
                    match what {
                        Came::Heard(heard) => this.hear(heard, window, cx),
                        Came::Told(told) => this.told(told, window, cx),
                    }
                    this.is_busy()
                });
                // What came right after the end belongs to nothing any more, and least of all to the next time.
                if !goes_on.unwrap_or_default() {
                    return;
                }
            }
        });
    }

    /// The microphone is open: the workspace is asked to listen, and hears what is said from now on.
    fn ask(&mut self, microphone: Held, tell: mpsc::UnboundedSender<Came>, cx: &mut Context<Self>) {
        let asked = Asked {
            what: self.what.into(),
            hints: self.hints.clone(),
            ..Default::default()
        };
        self.microphone = Some(microphone);
        self.speaker = Some(listen(Workspace::of(cx).api.clone(), asked, move |told| {
            let _ = tell.unbounded_send(Came::Told(told));
        }));
        self.said = Some(cx.text("ui.voice.listening"));
        cx.notify();
    }

    fn hear(&mut self, heard: Heard, window: &mut Window, cx: &mut Context<Self>) {
        if self.microphone.is_none() {
            return;
        }
        let values = match heard {
            Heard::Values(values) => values,
            Heard::Gone => return self.keep_words("ui.voice.wordsStopped", window, cx),
        };
        self.spoken += values.len();
        self.rest.extend(&values);
        let whole = self.rest.len() / PIECE * PIECE;
        for piece in self.rest.drain(..whole).as_slice().chunks(PIECE) {
            let level = wav::level(piece);
            self.levels.pop_front();
            self.levels.push_back((0.14 + level.sqrt() * 2.).min(1.));
            if level > LOUD {
                self.loud = Some(self.spoken);
            }
        }
        if let Some(speaker) = &self.speaker {
            speaker.say(values);
        }
        let seconds = |count: usize| count as f64 / f64::from(RATE);
        let (most, pause) = (self.session.max_seconds, self.session.silence_seconds);
        if most > 0. && seconds(self.spoken) >= most {
            self.full = true;
            self.finish(false, window, cx);
        } else if pause > 0.
            && self
                .loud
                .is_some_and(|last| seconds(self.spoken - last) >= pause)
        {
            self.finish(self.ends_with_sending(), window, cx);
        }
        cx.notify();
    }

    fn ends_with_sending(&self) -> bool {
        self.may_send && self.session.ending == "send"
    }

    /// The person said all of it. The last words are still to come.
    pub fn finish(&mut self, sends: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.microphone.take().is_none() {
            // Nothing was heard yet, or it ends already.
            if self.phase == Phase::Opening {
                self.reset(window, cx);
            }
            return;
        }
        if self.spoken == 0 {
            self.reset(window, cx);
            return toast_note(cx.text("ui.voice.noWords"), window, cx);
        }
        self.sends = sends;
        if let Some(speaker) = &self.speaker {
            speaker.stop(sends);
        }
        self.said = Some(cx.text("ui.voice.transcribing"));
        self.turn_to(Phase::Last, cx);
    }

    /// Forgets what was said.
    pub fn forget(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_busy() {
            self.reset(window, cx);
        }
    }

    fn told(&mut self, told: Told, window: &mut Window, cx: &mut Context<Self>) {
        match told {
            Told::Listens(session) => {
                self.session = session;
                if self.phase == Phase::Opening {
                    self.turn_to(Phase::Listening, cx);
                }
            }
            Told::Words(words) => self.words = words.into(),
            Told::Done(text) => {
                let (full, sends) = (self.full, self.sends && !self.full);
                if text.trim().is_empty() {
                    toast_note(cx.text("ui.voice.noWords"), window, cx);
                } else if full {
                    toast_note(cx.text("ui.voice.wordsLimit"), window, cx);
                }
                self.hand_over(text, sends, window, cx);
            }
            Told::Failed(CallError::Offline) => {
                self.keep_words("ui.voice.wordsLost", window, cx);
            }
            Told::Failed(error) => {
                toast_note(cx.problem(&error), window, cx);
                self.hand_over(self.words.to_string(), false, window, cx);
                self.look(cx);
            }
        }
        cx.notify();
    }

    /// It ended before its time: what was understood by then goes into the field.
    fn keep_words(&mut self, why: &str, window: &mut Window, cx: &mut Context<Self>) {
        toast_note(cx.text(why), window, cx);
        self.hand_over(self.words.to_string(), false, window, cx);
    }

    fn hand_over(
        &mut self,
        text: String,
        sends: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let language = std::mem::take(&mut self.session.language);
        self.reset(window, cx);
        if !text.trim().is_empty() {
            let tidy = matches!(self.state, State::Ready { tidy: true });
            cx.emit(Dictated::Said {
                text,
                language,
                sends,
                tidy,
            });
        }
    }

    /// Where what is said can be sent at once, the page shows the microphone.
    fn icon(&self) -> &'static str {
        if self.may_send {
            "mic"
        } else {
            "speech_to_text"
        }
    }
    fn label(&self) -> &'static str {
        if self.may_send {
            "ui.voice.start"
        } else {
            "ui.voice.dictate"
        }
    }
    fn button(&self, name: &'static str, icon: &str, text: &str, cx: &Context<Self>) -> Button {
        let id: (&'static str, EntityId) = (name, cx.entity_id());
        icon_button(id, icon, cx.text(text))
    }
}

/// The level before anything was heard.
fn still() -> VecDeque<f32> {
    VecDeque::from([0.14; LEVELS])
}

impl Render for Dictation {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let line = row().relative().track_focus(&self.focus);
        if !self.is_busy() {
            let none = sound(cx).is_none().then(|| cx.text("ui.voice.notHere"));
            let state = match &self.state {
                State::None(why) => Some(why.clone()),
                _ => None,
            };
            let why = self.forbidden.clone().or(none).or(state);
            let button = self.button("dictate", self.icon(), self.label(), cx);
            let button = match why {
                Some(why) => button.disabled(true).tooltip(why),
                None => button
                    .disabled(!self.is_there())
                    .on_click(cx.listener(|this, _, window, cx| this.toggle(window, cx))),
            };
            return line.child(button.named("dictate"));
        }
        let last = self.phase == Phase::Last;
        let microphone = self
            .button("dictate", self.icon(), "ui.voice.wordsReview", cx)
            .selected(true)
            .disabled(last)
            .on_click(cx.listener(|this, _, window, cx| {
                this.finish(this.ends_with_sending(), window, cx);
            }))
            .named("dictate");
        let bars = self.levels.iter().map(|level| {
            div()
                .flex_1()
                .h(relative(*level))
                .rounded(px(2.))
                .bg(paint.primary)
        });
        let meter = row()
            .flex_none()
            .w(px(120.))
            .h(px(32.))
            .gap(px(2.))
            .children(bars);
        let time = quiet(when::length((self.spoken / RATE as usize) as i64), cx).flex_none();
        // What was understood last matters most: what is too long loses its beginning.
        let words = if self.words.is_empty() {
            let said = self.said.clone().unwrap_or_default();
            quiet(said, cx)
                .relative()
                .flex_1()
                .min_w(px(140.))
                .named("dictate-said")
        } else {
            let words = div().flex_none().whitespace_nowrap();
            row()
                .relative()
                .flex_1()
                .min_w(px(140.))
                .overflow_hidden()
                .justify_end()
                .child(words.child(self.words.clone()))
                .named("dictate-words")
        };
        let forget = self
            .button("dictate-forget", "close", "ui.voice.forget", cx)
            .on_click(cx.listener(|this, _, window, cx| this.forget(window, cx)))
            .named("dictate-forget");
        let stop = self
            .button("dictate-stop", "stop-fill", "ui.voice.wordsReview", cx)
            .text_color(paint.error)
            .loading(last)
            .disabled(last)
            .on_click(cx.listener(|this, _, window, cx| this.finish(false, window, cx)))
            .named("dictate-stop");
        let send = self.may_send.then(|| {
            self.button("dictate-send", "send", "ui.voice.wordsSend", cx)
                .primary()
                .disabled(last)
                .on_click(cx.listener(|this, _, window, cx| this.finish(true, window, cx)))
                .named("dictate-send")
        });
        line.w_full()
            .min_w_0()
            .flex_wrap()
            .gap(px(8.))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => this.forget(window, cx),
                    "enter" => this.finish(this.may_send, window, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .child(microphone)
            .child(meter)
            .child(time)
            .child(words)
            .child(forget)
            .child(stop)
            .children(send)
    }
}
