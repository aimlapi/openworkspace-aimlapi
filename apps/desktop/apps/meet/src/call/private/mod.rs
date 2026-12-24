//! The person's own agent beside a call (docs/ui/meet.md, "Ask your own agent"). It hears their microphone and nobody
//! else, once they let it. Only what is said to it by its name goes on, into their private chat with it.

mod draw;
mod turns;

use super::{Room, Wish, present::wished};
use futures_channel::mpsc::unbounded;
use futures_util::StreamExt;
use gpui::{App, Context, Entity, SharedString, Subscription, Task};
use ows_api::{
    copilot::{
        AgentConversationGet, AgentConversationGetInput, AgentConversationGetOutput, AgentGet,
        MeetingAsk, MeetingAskInput, RunRead, RunReadInput, agent_get::Agent, run_read::Run,
    },
    models::{VoiceGet, VoiceGetInput, VoiceGetOutput},
};
use ows_calls::{contract::Source, engine::HEARD, local::Held};
use ows_client::new_id;
use ows_ui::{Answer, CallError, Calls, Words, Workspace, route::encode};
use serde::Deserialize;
use std::time::Duration;
use turns::{Said, Turns, addressed};

/// The use of speech the workspace sets for its assistant.
const VOICE: &str = "copilot.voice";
/// So long after its name alone, what is said next is the request.
const FOLLOWS: Duration = Duration::from_secs(10);
const WORKS: Duration = Duration::from_millis(1500);
const RESTS: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Off,
    Starting,
    Listening,
    Transcribing,
}

/// What the person asked last.
struct Asked {
    run: String,
    session: String,
    generation: i64,
    shown: bool,
    answer: Option<Run>,
    failed: bool,
}

pub(super) struct Private {
    room: Entity<Room>,
    agent: Option<Agent>,
    phase: Phase,
    problem: Option<SharedString>,
    /// Its name was said, and the request may follow.
    waits: Option<Task<()>>,
    speaks: bool,
    sends: bool,
    asked: Option<Asked>,
    /// The microphone it hears, and what ends that when it is dropped.
    hears: Option<(String, Task<()>)>,
    /// Raised by each start and stop: what an earlier one is still told is dropped.
    turn: usize,
    /// Raised by each request, for the same reason.
    request: usize,
    reads: Task<()>,
    _followed: Subscription,
}

#[derive(Deserialize)]
struct Text {
    text: String,
}

impl Private {
    pub(super) fn new(room: Entity<Room>, cx: &mut Context<Self>) -> Self {
        cx.observe(&room, |private, room, cx| private.heed(&room, cx))
            .detach();
        let followed = cx.follow(&["copilot."], Self::again);
        let mut private = Self {
            room,
            agent: None,
            phase: Phase::Off,
            problem: None,
            waits: None,
            speaks: false,
            sends: false,
            asked: None,
            hears: None,
            turn: 0,
            request: 0,
            reads: Task::ready(()),
            _followed: followed,
        };
        private.read_agent(cx);
        private
    }

    /// Whether the person has an agent that may be asked in this call.
    pub(super) fn is_offered(&self, cx: &App) -> bool {
        let room = self.room.read(cx);
        let guest = room.yourself().is_none_or(|own| own.role == "guest");
        let origin = room.roster.as_ref().map(|it| &it.call.origin.r#type);
        // A meeting, or a call of a conversation: a telephone call has nobody else's words to be asked about.
        let known = room.is_meeting() || origin.is_some_and(|it| it == "chat.conversation");
        known && !guest && self.agent.as_ref().is_some_and(|it| it.state == "active")
    }

    fn read_agent(&mut self, cx: &mut Context<Self>) {
        if !Workspace::of(cx).has("copilot") {
            return;
        }
        cx.call::<AgentGet>(Default::default(), |private, answer, cx| {
            let before = private.agent.take();
            private.agent = answer.ok();
            let name = |agent: &Option<Agent>| {
                let active = agent.as_ref().filter(|it| it.state == "active");
                active.map(|it| it.name.clone())
            };
            if private.phase != Phase::Off && name(&before) != name(&private.agent) {
                // Half a request belongs to the name it was begun with.
                private.stop();
                if name(&private.agent).is_some() {
                    private.start(cx);
                }
            }
            cx.notify();
        });
    }

    fn again(&mut self, cx: &mut Context<Self>) {
        self.read_agent(cx);
        self.verify(cx);
    }

    /// The microphone the call has open, by its track.
    fn microphone(&self, cx: &App) -> Option<String> {
        let own = &self.room.read(cx).own;
        let on = own.microphone == Held::On;
        let track = own.tracks.get(&Source::Microphone).filter(|_| on)?;
        Some(track.id())
    }

    /// It hears one microphone, as long as that is on.
    fn heed(&mut self, _: &Entity<Room>, cx: &mut Context<Self>) {
        let now = self.microphone(cx);
        let known = self.hears.as_ref().map(|(track, _)| track);
        if self.phase != Phase::Off && known != now.as_ref() {
            self.stop();
        }
        cx.notify();
    }

    pub(super) fn stop(&mut self) {
        self.turn += 1;
        self.phase = Phase::Off;
        self.waits = None;
        self.speaks = false;
        self.hears = None;
        self.sends = false;
    }

    fn fail(&mut self, problem: SharedString) {
        self.stop();
        self.problem = Some(problem);
    }

    pub(super) fn start(&mut self, cx: &mut Context<Self>) {
        let own = &self.room.read(cx).own;
        let track = own.tracks.get(&Source::Microphone).cloned();
        let (Some(track), Some(engine)) = (track, super::library(cx)) else {
            return;
        };
        self.stop();
        self.phase = Phase::Starting;
        (self.problem, self.asked) = (None, None);
        let turn = self.turn;
        let (send, mut samples) = unbounded();
        self.hears = Some((
            track.id(),
            cx.spawn(async move |private, cx| {
                let ready = Self::ready(cx.clone(), &private);
                let Some((generation, most)) = ready.await else {
                    return;
                };
                let told = Box::new(move |some| drop(send.unbounded_send(some)));
                let _heard = engine.listen(track, told);
                let mut turns = Turns::new(most);
                while let Some(some) = samples.next().await {
                    for said in turns.add(&some) {
                        let going = private.update(cx, |private, cx| {
                            private.hear(turn, generation, said, cx);
                            private.turn == turn
                        });
                        if !going.unwrap_or(false) {
                            return;
                        }
                    }
                }
            }),
        ));
        cx.notify();
    }

    /// Asks whether the workspace turns speech into text for this, and which conversation the requests go into.
    async fn ready(
        mut cx: gpui::AsyncApp,
        private: &gpui::WeakEntity<Self>,
    ) -> Option<(i64, usize)> {
        type Both = (Answer<AgentConversationGetOutput>, Answer<VoiceGetOutput>);
        let (tell, told) = futures_channel::oneshot::channel::<Both>();
        private
            .update(&mut cx, |_, cx| {
                cx.work(
                    |api| {
                        let conversation = AgentConversationGetInput {
                            include_notices: Some(false),
                        };
                        let voice = VoiceGetInput {
                            r#use: VOICE.into(),
                            recognizers: Some(vec![]),
                            ..Default::default()
                        };
                        (
                            api.call::<AgentConversationGet>(&conversation),
                            api.call::<VoiceGet>(&voice),
                        )
                    },
                    |_, answers, _| drop(tell.send(answers)),
                );
            })
            .ok()?;
        let answers = told.await.ok()?;
        let settled = private.update(&mut cx, |private, cx| {
            let ready = match answers {
                (Ok(conversation), Ok(voice)) if voice.state == "ready" => {
                    let most = usize::try_from(voice.max_seconds).unwrap_or(1);
                    Ok((conversation.generation.unwrap_or_default(), most))
                }
                (Ok(_), Ok(voice)) => Err(voice
                    .reason
                    .map_or_else(|| cx.text("meet.agent.unavailable"), Into::into)),
                (Err(error), _) | (_, Err(error)) => Err(cx.problem(&error)),
            };
            cx.notify();
            match ready {
                Ok(ready) => {
                    private.phase = Phase::Listening;
                    Some(ready)
                }
                Err(problem) => {
                    // This runs inside the task that `stop` would drop.
                    private.phase = Phase::Off;
                    private.problem = Some(problem);
                    None
                }
            }
        });
        settled.ok().flatten()
    }

    fn hear(&mut self, turn: usize, generation: i64, said: Said, cx: &mut Context<Self>) {
        if turn != self.turn {
            return;
        }
        let samples = match said {
            Said::Began => {
                self.speaks = true;
                // A request begins within ten seconds of the name. What it is may be known later.
                if self.waits.take().is_some() {
                    self.waits = Some(Task::ready(()));
                }
                return;
            }
            Said::TooLong => {
                self.speaks = false;
                self.waits = None;
                return cx.notify();
            }
            Said::Turn(samples) => samples,
        };
        self.speaks = false;
        let follows = self.waits.take().is_some();
        let Some(name) = self.agent.as_ref().map(|it| it.name.clone()) else {
            return;
        };
        self.phase = Phase::Transcribing;
        let path = format!(
            "/workspace-api/models/voice/transcriptions?use={VOICE}&ending=send&hints={}",
            encode(&name)
        );
        let kind = format!("audio/L16;rate={HEARD}");
        cx.work(
            move |api| {
                let bytes = samples.iter().flat_map(|it| it.to_le_bytes()).collect();
                api.send_bytes::<Text>(&path, &kind, bytes)
            },
            move |private, answer, cx| {
                if turn == private.turn {
                    private.phase = Phase::Listening;
                    match answer {
                        Ok(said) => private.take(&name, &said.text, follows, generation, cx),
                        Err(error) => private.fail(cx.problem(&error)),
                    }
                    cx.notify();
                }
            },
        );
        cx.notify();
    }

    fn take(
        &mut self,
        name: &str,
        said: &str,
        follows: bool,
        generation: i64,
        cx: &mut Context<Self>,
    ) {
        let addressed = addressed(name, said);
        if addressed.as_deref() == Some("") {
            if self.speaks {
                // They went on already.
                self.waits = Some(Task::ready(()));
                return;
            }
            self.waits = Some(cx.spawn(async move |private, cx| {
                cx.background_executor().timer(FOLLOWS).await;
                let _ = private.update(cx, |private: &mut Self, cx| {
                    private.waits = None;
                    cx.notify();
                });
            }));
            return;
        }
        let said = said.trim();
        let request = addressed.or_else(|| (follows && !said.is_empty()).then(|| said.to_owned()));
        if let Some(prompt) = request {
            self.ask(prompt, generation, cx);
        }
    }

    fn ask(&mut self, prompt: String, generation: i64, cx: &mut Context<Self>) {
        let room = self.room.read(cx);
        let endpoint = room.joined.as_ref().and_then(|it| it.endpoint.clone());
        let (Some(call), Some(endpoint)) = (room.id().map(str::to_owned), endpoint) else {
            return;
        };
        let hosts = room.hosts() && room.is_meeting();
        if let Some(title) = wished(&prompt).filter(|_| hosts) {
            // Which file is meant is the person's to say, and no model's.
            return self.room.update(cx, |room, cx| {
                room.wished = Some(Wish { agent: None, title });
                cx.notify();
            });
        }
        self.request += 1;
        let (turn, request) = (self.turn, self.request);
        (self.sends, self.asked) = (true, None);
        let input = MeetingAskInput {
            call,
            endpoint,
            utterance: new_id(),
            generation: Some(generation),
            prompt,
        };
        cx.call::<MeetingAsk>(input, move |private, answer, cx| {
            // A newer request stands in its place.
            if turn != private.turn || request != private.request {
                return;
            }
            private.sends = false;
            match answer {
                Ok(run) => {
                    private.asked = Some(Asked {
                        run: run.id,
                        session: run.session,
                        generation,
                        shown: false,
                        answer: None,
                        failed: false,
                    });
                }
                Err(error) => private.fail(cx.problem(&error)),
            }
            cx.notify();
        });
        cx.notify();
    }

    fn show(&mut self, shown: bool, cx: &mut Context<Self>) {
        if let Some(asked) = &mut self.asked {
            asked.shown = shown;
        }
        self.read(cx);
        cx.notify();
    }

    /// Reads the reply for as long as it is looked at: often while the agent works, and rarely after that.
    fn read(&mut self, cx: &mut Context<Self>) {
        let Some(asked) = self.asked.as_ref().filter(|asked| asked.shown) else {
            self.reads = Task::ready(());
            return;
        };
        let run = asked.run.clone();
        let input = RunReadInput {
            id: run.clone(),
            after: None,
        };
        cx.call::<RunRead>(input, move |private, answer, cx| {
            let Some(asked) = private.asked.as_mut().filter(|asked| asked.run == run) else {
                return;
            };
            match answer {
                Ok(answer) if answer.run.session != asked.session => private.asked = None,
                Ok(answer) => {
                    let works = matches!(answer.run.state.as_str(), "running" | "waiting");
                    (asked.answer, asked.failed) = (Some(answer.run), false);
                    let pause = if works { WORKS } else { RESTS };
                    private.reads = cx.spawn(async move |private, cx| {
                        cx.background_executor().timer(pause).await;
                        let _ = private.update(cx, Self::read);
                    });
                }
                Err(error) => private.refused(&error),
            }
            cx.notify();
        });
    }

    fn refused(&mut self, error: &CallError) {
        let gone = ["not_found", "forbidden", "unauthenticated", "not_enabled"];
        if gone.contains(&error.code()) {
            self.asked = None;
        } else if let Some(asked) = &mut self.asked {
            (asked.answer, asked.failed) = (None, true);
        }
    }

    /// A private chat that was cleared keeps its name and counts on: a reply from before is shown no longer.
    fn verify(&mut self, cx: &mut Context<Self>) {
        if self.asked.is_none() {
            return;
        }
        let input = AgentConversationGetInput {
            include_notices: Some(false),
        };
        cx.call::<AgentConversationGet>(input, |private, answer, cx| {
            let Some(asked) = &private.asked else { return };
            match answer {
                Ok(now) => {
                    let generation = now.generation.unwrap_or_default();
                    if now.session != asked.session || generation != asked.generation {
                        private.asked = None;
                    }
                }
                Err(error) => private.refused(&error),
            }
            private.read(cx);
            cx.notify();
        });
    }
}
