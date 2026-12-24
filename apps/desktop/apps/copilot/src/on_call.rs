//! A call with one's own agent. It hears the person, asks what they said in the private chat, and says what comes back;
//! then it listens again, until one of them hangs up. The page's is `modules/copilot/client/AgentCall.tsx`, and one
//! thing differs: a browser takes the agent's voice out of what its microphone hears. This client cannot, so its
//! microphone is closed while the agent speaks, and the person ends that with a button.

use crate::{
    talk::told_by,
    turn::{Turn, ended},
};
use futures_channel::mpsc;
use futures_util::StreamExt;
use gpui::{
    AnyElement, App, AppContext, Context, Entity, Global, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Subscription, Task, WeakEntity, Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    input::{Textarea, TextareaState},
};
use ows_api::{
    copilot::{
        AgentCallSpeak, AgentCallSpeakInput, RunSpeak, RunSpeakInput, RunStart, RunStartInput,
        RunSteer, RunSteerInput, SessionRead, SessionReadInput, agent_conversation_get::Invitation,
        session_read::Turn as Run,
    },
    models::{SpeechGet, SpeechGetInput, VoiceGet, VoiceGetInput},
};
use ows_client::{
    Api,
    dictation::{Asked, Session, Speaker, Told, listen},
};
use ows_ui::{
    Answer, Calls, Named, Paints, Words, Workspace,
    parts::{column, quiet, row, symbol},
    voice::{Heard, Held, Mute, Player, RATE, level, silence, sound, speaks},
};
use std::{collections::HashSet, time::Duration};

/// What is louder than this is the person who speaks.
const LOUD: f32 = 0.018;
/// Sound is looked at in pieces of this many values: 20 ms.
const PIECE: usize = RATE as usize / 50;
/// After this many loud pieces in a row the person speaks: a door that shuts is no word.
const WORD: usize = 6;
/// The seconds of silence that end what is said, where the person has set none.
const PAUSE: f64 = 2.;

/// Why the client cannot hold a call: it hears and speaks only through models of the workspace, where a browser has
/// its own as well.
pub fn why_not(api: &Api) -> Answer<Option<Option<String>>> {
    let hears = api.call::<VoiceGet>(&VoiceGetInput {
        r#use: crate::voice::USE.into(),
        ..Default::default()
    })?;
    if hears.state != "ready" || hears.engine.as_deref() != Some("server") {
        return Ok(Some(hears.reason));
    }
    let speaks = api.call::<SpeechGet>(&SpeechGetInput {
        r#use: crate::spoken::USE.into(),
        voices: None,
    })?;
    let can = speaks.state == "ready" && speaks.engine.as_deref() == Some("server");
    Ok((!can).then_some(speaks.reason))
}

/// The call that goes on. What comes in the private chat meanwhile is said by the call, and by nothing else.
struct OnCall(WeakEntity<Live>);
impl Global for OnCall {}
pub fn on_call(cx: &App) -> bool {
    (cx.try_global::<OnCall>()).is_some_and(|call| call.0.upgrade().is_some())
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Phase {
    /// The microphone is on its way, or the workspace gets ready while the person speaks already.
    #[default]
    Opening,
    Listening,
    /// The person said all of it, and the words are awaited.
    Last,
}

/// What the person says at once, from the open microphone to its words.
#[derive(Default)]
struct Ear {
    phase: Phase,
    microphone: Option<Held>,
    speaker: Option<Speaker>,
    session: Session,
    /// How many values were heard, and what of them makes no whole piece yet.
    heard: usize,
    rest: Vec<i16>,
    /// Where the last loud piece ended, and how many were loud in a row.
    loud: Option<usize>,
    row: usize,
    /// Whether they speak, or have.
    speaks: bool,
    /// Whether they spoke for as long as the workspace listens.
    full: bool,
}

/// What is to be done after a piece of sound.
#[derive(Debug, PartialEq, Eq)]
enum Next {
    Listen,
    Paused,
    Full,
}

impl Ear {
    fn hear(&mut self, values: &[i16]) -> Next {
        self.heard += values.len();
        self.rest.extend(values);
        let whole = self.rest.len() / PIECE * PIECE;
        for piece in self.rest.drain(..whole).as_slice().chunks(PIECE) {
            let loud = level(piece) > LOUD;
            self.row = if loud { self.row + 1 } else { 0 };
            self.speaks |= self.row >= WORD;
            if loud {
                self.loud = Some(self.heard);
            }
        }
        let seconds = |count: usize| count as f64 / f64::from(RATE);
        let set = self.session.silence_seconds;
        let pause = if set > 0. { set } else { PAUSE };
        let most = self.session.max_seconds;
        if most > 0. && seconds(self.heard) >= most {
            Next::Full
        } else if (self.loud).is_some_and(|last| seconds(self.heard - last) >= pause) {
            Next::Paused
        } else {
            Next::Listen
        }
    }
}

enum Came {
    Heard(Heard),
    Told(Told),
}

/// A call the person took here.
pub struct Live {
    pub id: String,
    session: String,
    /// The last turn of the private chat, whoever began it.
    turn: Option<Turn>,
    /// The answers that were there before the call or were said in it. None is said again.
    said: Option<HashSet<String>>,
    /// The question that is on its way, and what was said meanwhile.
    asking: bool,
    unasked: Vec<String>,
    ear: Option<Ear>,
    /// How often the microphone was opened: what an earlier one still tells is not taken for what is said now.
    ears: usize,
    muted: bool,
    words: SharedString,
    /// What was understood but not asked: the person looks at it first. The number tells one from the next.
    draft: Option<(usize, SharedString)>,
    drafts: usize,
    problem: Option<SharedString>,
    /// Whether the private chat could not be read.
    lost: bool,
    voice: Option<(Entity<Player>, Subscription)>,
    listens: Task<()>,
    /// The run that goes on, while what it tells is heard.
    follows: Option<(String, Task<()>)>,
    _changed: Subscription,
}

impl Live {
    pub fn new(call: &Invitation, cx: &mut Context<Self>) -> Self {
        let this = cx.weak_entity();
        cx.set_global(OnCall(this));
        let changed = cx.follow(&["copilot.run.", "copilot.session."], Self::look);
        let mut this = Self {
            id: call.id.clone(),
            session: call.session.clone(),
            turn: None,
            said: None,
            asking: false,
            unasked: vec![],
            ear: None,
            ears: 0,
            muted: false,
            words: SharedString::default(),
            draft: None,
            drafts: 0,
            problem: None,
            lost: false,
            voice: None,
            listens: Task::ready(()),
            follows: None,
            _changed: changed,
        };
        this.look(cx);
        this
    }

    // What is asked and answered in the private chat.

    fn look(&mut self, cx: &mut Context<Self>) {
        let input = SessionReadInput {
            id: self.session.clone(),
            defer_source_answers: None,
        };
        cx.call::<SessionRead>(input, |this, answer, cx| {
            this.lost = answer.is_err();
            match answer {
                Ok(read) => this.take(read.turns, cx),
                Err(error) => this.problem = Some(cx.problem(&error)),
            }
            cx.notify();
        });
    }

    fn take(&mut self, turns: Vec<Run>, cx: &mut Context<Self>) {
        let begins = self.said.is_none();
        if begins {
            let done = turns.iter().filter(|run| ended(run));
            self.said = Some(done.map(|run| run.id.clone()).collect());
            let id = self.id.clone();
            self.speak(
                move |api| {
                    let said =
                        api.call::<AgentCallSpeak>(&AgentCallSpeakInput { id: id.clone() })?;
                    Ok((said.audio, said.media_type))
                },
                cx,
            );
        }
        if let Some((id, _)) = &self.follows
            && turns.iter().all(|run| run.id != *id)
        {
            // It was read before that run began. Once the run ends the chat is read again.
            return;
        }
        let Some(run) = turns.into_iter().next_back() else {
            self.turn = None;
            return;
        };
        if ended(&run) {
            self.follows = None;
            self.answered(run, cx);
        } else {
            self.follow(run, cx);
        }
    }

    /// Follows a run that goes on. Where the connection broke it is read again after a moment.
    fn follow(&mut self, run: Run, cx: &mut Context<Self>) {
        if (self.follows.as_ref()).is_some_and(|(id, _)| *id == run.id) {
            return;
        }
        let known = self.turn.take().filter(|turn| turn.run.id == run.id);
        let wait = Duration::from_secs(u64::from(known.is_some()));
        let turn = known.unwrap_or_else(|| Turn::begun(run));
        let (id, after) = (turn.run.id.clone(), turn.seq);
        self.turn = Some(turn);
        let run = id.clone();
        let hears = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let Ok(mut told) = this.update(cx, |_, cx| told_by(&id, after, cx)) else {
                return;
            };
            while let Some(one) = told.next().await {
                let there = this.update(cx, |this, cx| {
                    if let Some(turn) = &mut this.turn {
                        turn.hear(one);
                    }
                    cx.notify();
                });
                if there.is_err() {
                    return;
                }
            }
            _ = this.update(cx, |this, cx| {
                this.follows = None;
                this.look(cx);
            });
        });
        self.follows = Some((run, hears));
    }

    fn answered(&mut self, run: Run, cx: &mut Context<Self>) {
        let new = (self.said.as_mut()).is_some_and(|said| said.insert(run.id.clone()));
        let says = new && run.state == "done" && !run.answer.trim().is_empty();
        let id = run.id.clone();
        self.turn = Some(Turn::kept(run));
        // Who speaks is not interrupted. The answer is in the private chat.
        if says && !self.ear.as_ref().is_some_and(|ear| ear.speaks) {
            self.speak(
                move |api| {
                    let said = api.call::<RunSpeak>(&RunSpeakInput { id: id.clone() })?;
                    Ok((said.audio, said.media_type))
                },
                cx,
            );
        }
    }

    fn ask(&mut self, text: String, cx: &mut Context<Self>) {
        if self.asking {
            return self.unasked.push(text);
        }
        self.asking = true;
        let (session, prompt) = (self.session.clone(), text.clone());
        let goes_on = self.turn.as_ref().filter(|turn| !turn.ended());
        let goes_on = goes_on.map(|turn| turn.run.id.clone());
        let input = Some("voice".to_owned());
        cx.work(
            move |api| match goes_on {
                // The run that works takes it in.
                Some(id) => api
                    .call::<RunSteer>(&RunSteerInput {
                        id,
                        text: prompt,
                        input,
                    })
                    .map(|_| None),
                None => api
                    .call::<RunStart>(&RunStartInput {
                        prompt,
                        session: Some(session),
                        input,
                        ..Default::default()
                    })
                    .map(Some),
            },
            move |this, answer: Answer<Option<Run>>, cx| {
                this.asking = false;
                match answer {
                    Ok(Some(run)) => this.follow(run, cx),
                    Ok(None) => {}
                    Err(error) => {
                        this.review(&text, cx);
                        this.problem = Some(cx.problem(&error));
                    }
                }
                if !this.unasked.is_empty() {
                    let next = this.unasked.remove(0);
                    this.ask(next, cx);
                }
                cx.notify();
            },
        );
    }

    // What the agent says.

    fn speak(
        &mut self,
        fetch: impl Fn(&Api) -> Answer<(String, String)> + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) {
        let player = cx.new(|cx| Player::new(None, vec![], fetch, cx));
        let goes = cx.observe(&player, |this, player, cx| {
            let player = player.read(cx);
            if player.plays() {
                this.close();
            } else if !player.is_busy() {
                if let Some(problem) = player.problem() {
                    this.problem = Some(problem.clone());
                }
                this.voice = None;
                this.listen(cx);
            }
            cx.notify();
        });
        player.update(cx, Player::play);
        self.voice = Some((player, goes));
    }
    fn is_speaking(&self, cx: &App) -> bool {
        (self.voice.as_ref()).is_some_and(|(player, _)| player.read(cx).plays())
    }

    fn interrupt(&mut self, cx: &mut Context<Self>) {
        self.voice = None;
        self.listen(cx);
        cx.notify();
    }

    // What the person says.

    /// Closes the microphone and forgets what was said since it was opened.
    fn close(&mut self) {
        self.ear = None;
        self.listens = Task::ready(());
        self.words = SharedString::default();
    }

    fn listen(&mut self, cx: &mut Context<Self>) {
        if self.muted || self.ear.is_some() || self.is_speaking(cx) {
            return;
        }
        let Some(devices) = sound(cx) else {
            return self.breaks(cx.text("ui.voice.notHere"), cx);
        };
        silence(cx);
        let (tell, mut came) = mpsc::unbounded();
        let heard = tell.clone();
        let opens = devices.listen(Box::new(move |what| {
            let _ = heard.unbounded_send(Came::Heard(what));
        }));
        self.ear = Some(Ear::default());
        self.ears += 1;
        let ear = self.ears;
        self.listens = cx.spawn(async move |this, cx| {
            let opened = opens.await.unwrap_or(Err(Mute::Missing));
            let there = this.update(cx, |this, cx| this.opened(opened, tell, cx));
            if there.is_err() {
                return;
            }
            while let Some(what) = came.next().await {
                let listens = this.update(cx, |this, cx| {
                    match what {
                        Came::Heard(heard) => this.hear(heard, cx),
                        Came::Told(told) => this.told(told, cx),
                    }
                    cx.notify();
                    this.ear.is_some() && this.ears == ear
                });
                // A task that ends from within itself would go on with what waits already.
                if !listens.unwrap_or_default() {
                    return;
                }
            }
        });
        cx.notify();
    }

    fn opened(
        &mut self,
        opened: Result<Held, Mute>,
        tell: mpsc::UnboundedSender<Came>,
        cx: &mut Context<Self>,
    ) {
        let microphone = match opened {
            Ok(microphone) => microphone,
            Err(Mute::Denied) => return self.breaks(cx.text("copilot.call.blocked"), cx),
            Err(_) => return self.breaks(cx.text("copilot.call.error.microphone"), cx),
        };
        let Some(ear) = &mut self.ear else { return };
        let asked = Asked {
            what: crate::voice::USE.into(),
            ..Default::default()
        };
        ear.microphone = Some(microphone);
        ear.speaker = Some(listen(Workspace::of(cx).api.clone(), asked, move |told| {
            let _ = tell.unbounded_send(Came::Told(told));
        }));
    }

    fn hear(&mut self, heard: Heard, cx: &mut Context<Self>) {
        let mut values = match heard {
            Heard::Values(values) => values,
            Heard::Gone => return self.breaks(cx.text("copilot.call.error.interrupted"), cx),
        };
        let Some(ear) = &mut self.ear else { return };
        if ear.microphone.is_none() {
            return;
        }
        // A recording the person plays meanwhile is not what they say.
        if speaks(cx) {
            values.fill(0);
        }
        let next = ear.hear(&values);
        let Some(speaker) = &ear.speaker else { return };
        speaker.say(values);
        if ear.speaks {
            // What was about to be read to them is in the private chat.
            self.voice = None;
        }
        if next != Next::Listen {
            ear.full = next == Next::Full;
            ear.phase = Phase::Last;
            ear.microphone = None;
            speaker.stop(!ear.full && ear.session.ending != "review");
        }
    }

    fn told(&mut self, told: Told, cx: &mut Context<Self>) {
        let Some(ear) = &mut self.ear else { return };
        match told {
            Told::Listens(session) => {
                ear.session = session;
                if ear.phase == Phase::Opening {
                    ear.phase = Phase::Listening;
                }
            }
            Told::Words(words) => self.words = words.into(),
            Told::Done(text) => {
                let empty = text.trim().is_empty();
                let looks = ear.full || (!empty && ear.session.ending == "review");
                self.close();
                if looks {
                    self.review(&text, cx);
                } else {
                    if !empty {
                        self.ask(text, cx);
                    }
                    self.listen(cx);
                }
            }
            Told::Failed(ows_client::CallError::Offline) => {
                self.breaks(cx.text("copilot.call.error.connection"), cx);
            }
            Told::Failed(error) => self.breaks(cx.problem(&error), cx),
        }
    }

    /// Nothing is heard any more. What was understood by then is there to be looked at.
    fn breaks(&mut self, why: SharedString, cx: &mut Context<Self>) {
        let words = self.words.clone();
        self.close();
        self.review(&words, cx);
        self.problem = Some(why);
    }

    /// The person looks at what was understood before it is asked. The microphone waits for that.
    fn review(&mut self, words: &str, cx: &mut Context<Self>) {
        self.close();
        self.muted = true;
        let words = words.trim();
        if !words.is_empty() {
            // One that is still there is not lost to the next.
            let before = self.draft.take().map(|(_, before)| format!("{before} "));
            let words = format!("{}{words}", before.unwrap_or_default());
            self.drafts += 1;
            self.draft = Some((self.drafts, words.into()));
        }
        cx.notify();
    }

    fn mute(&mut self, cx: &mut Context<Self>) {
        self.muted = !self.muted;
        self.voice = None;
        self.close();
        self.problem = None;
        self.listen(cx);
        cx.notify();
    }

    fn send(&mut self, text: &str, cx: &mut Context<Self>) {
        let text = text.trim().to_owned();
        if text.is_empty() {
            return;
        }
        self.voice = None;
        self.draft = None;
        self.problem = None;
        self.muted = false;
        self.ask(text, cx);
        self.listen(cx);
        cx.notify();
    }

    fn draw_draft(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (number, words) = self.draft.clone()?;
        let field = window.use_keyed_state(("heard-words", number), cx, |window, cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 5)
                .default_value(words)
        });
        let typed = field.clone();
        let send = Button::new("send-heard")
            .small()
            .primary()
            .label(cx.text("copilot.send"))
            .disabled(self.asking || field.read(cx).value().trim().is_empty())
            .on_click(cx.listener(move |this, _, _, cx| {
                let text = typed.read(cx).value().to_string();
                this.send(&text, cx);
            }));
        let label = cx.text("copilot.call.review");
        let draft = column()
            .relative()
            .gap(px(6.))
            .child(quiet(label.clone(), cx))
            .child(Textarea::new(&field).aria_label(label))
            .child(row().justify_end().child(send.named("send-heard")));
        Some(draft.named("heard-draft").into_any_element())
    }
}

impl Render for Live {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let speaks = self.is_speaking(cx);
        let phase = self.ear.as_ref().map(|ear| ear.phase).unwrap_or_default();
        let (name, icon, says) = match phase {
            _ if speaks => ("call-speaks", "volume_up", "copilot.call.phase.speaking"),
            _ if self.muted => ("call-muted", "mic_off", "copilot.call.phase.muted"),
            Phase::Opening => ("call-opens", "mic", "copilot.call.phase.starting"),
            Phase::Listening => ("call-listens", "mic", "copilot.call.phase.listening"),
            Phase::Last => ("call-last", "mic", "copilot.call.phase.transcribing"),
        };
        let stands = row()
            .id("call-stands")
            .role(Role::Status)
            .aria_label(cx.text(says))
            .gap(px(8.))
            .child(symbol(icon).size(px(18.)).text_color(paint.primary))
            .child(cx.text(says));
        // The line is there at all times: the buttons below it stay where they are when the agent has finished.
        let below = if speaks {
            quiet(cx.text("copilot.call.microphoneClosed"), cx).into_any_element()
        } else {
            let words = div().relative().child(self.words.clone());
            words.named("call-words").into_any_element()
        };
        let below = (speaks || !self.muted).then(|| div().min_h(px(20.)).child(below));
        let problem = self.problem.clone().map(|problem| {
            let again = self.lost.then(|| {
                Button::new("call-again")
                    .small()
                    .label(cx.text("copilot.call.retry"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.problem = None;
                        this.look(cx);
                    }))
            });
            column()
                .id("call-problem")
                .role(Role::Alert)
                .relative()
                .gap(px(6.))
                .p(px(10.))
                .rounded(px(8.))
                .bg(paint.error_container)
                .text_color(paint.on_error_container)
                .child(problem)
                .children(again)
                .named("call-problem")
        });
        let decides = self.turn.as_ref().is_some_and(|turn| turn.ask.is_some());
        let decides = decides.then(|| {
            let words = div().relative().child(cx.text("copilot.call.approval"));
            words.named("call-approval")
        });
        let label = match self.muted {
            true => "copilot.call.unmute",
            false => "copilot.call.mute",
        };
        let mute = Button::new("call-mute")
            .small()
            .icon(symbol(if self.muted { "mic" } else { "mic_off" }))
            .label(cx.text(label))
            .on_click(cx.listener(|this, _, _, cx| this.mute(cx)))
            .named("call-mute");
        let interrupt = speaks.then(|| {
            Button::new("call-interrupt")
                .small()
                .icon(symbol("stop"))
                .label(cx.text("copilot.call.interrupt"))
                .on_click(cx.listener(|this, _, _, cx| this.interrupt(cx)))
                .named("call-interrupt")
        });
        column()
            .gap(px(10.))
            .child(div().relative().child(stands).named(name))
            .children(below)
            .children(problem)
            .children(decides)
            .children(self.draw_draft(window, cx))
            .child(
                row()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(mute)
                    .children(interrupt),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `seconds` of a tone, or of nothing.
    fn sound(seconds: f64, high: f32) -> Vec<i16> {
        let count = (seconds * f64::from(RATE)) as usize;
        let value = |at: usize| ((at as f32 * 0.07).sin() * high) as i16;
        (0..count).map(value).collect()
    }

    #[test]
    fn a_pause_ends_what_is_said_and_silence_alone_does_not() {
        let mut ear = Ear::default();
        assert_eq!(ear.hear(&sound(10., 0.)), Next::Listen);
        assert!(!ear.speaks);
        // A click is loud and no word. It ends with a pause all the same, and nothing is asked then.
        ear.hear(&sound(0.04, 9_000.));
        assert!(!ear.speaks);
        ear.hear(&sound(0.5, 9_000.));
        assert!(ear.speaks);
        assert_eq!(ear.hear(&sound(1.9, 0.)), Next::Listen);
        assert_eq!(ear.hear(&sound(0.2, 0.)), Next::Paused);
    }

    #[test]
    fn the_persons_own_pause_counts_and_so_does_the_longest_one_may_speak() {
        let mut ear = Ear::default();
        ear.session.silence_seconds = 4.;
        ear.session.max_seconds = 9.;
        ear.hear(&sound(1., 9_000.));
        assert_eq!(ear.hear(&sound(3., 0.)), Next::Listen);
        assert_eq!(ear.hear(&sound(1.1, 0.)), Next::Paused);
        assert_eq!(ear.hear(&sound(4., 9_000.)), Next::Full);
    }
}
