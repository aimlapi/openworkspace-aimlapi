//! The telephone: numbers of the organization and of the world outside, called from this computer. There is one call at
//! a time, of a telephone or of the workspace, and like those it belongs to no place in the client: `Phone` holds it,
//! the place for calls shows it (`place`), and while the person is elsewhere it rings and stays at hand (`over`).
//!
//! The server tells nobody that a telephone rings. A client that has a number asks every few seconds, as the page does
//! (`modules/meet/client/call/phone.ts`).

mod active;
mod dialer;
mod facts;
mod history;
mod keypad;
mod over;
mod place;
mod talk;

pub use over::ringing;
pub use place::Place;

use facts::{Call, Preview, Status};
use gpui::{App, AppContext, Context, Entity, Global, Subscription, Task};
use ows_api::{
    Capability,
    rtc::{PhoneControl, PhoneControlInput, PhoneStatus, PhoneStatusInput},
};
use ows_calls::{engine::Microphone, telephone::carries_tones};
use ows_client::{Api, api::Answer, new_id};
use ows_ui::{Calls as _, Workspace, work};
use std::time::{Duration, Instant};
use talk::{Order, Talk};

/// How often it is asked how things are: in a call, with a number, and without one.
const PAUSES: [Duration; 3] = [
    Duration::from_millis(900),
    Duration::from_millis(2500),
    Duration::from_secs(60),
];
/// How long a call goes on that the server says nothing of any more.
const PATIENCE: Duration = Duration::from_secs(30);

/// Why something of the telephone did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Occupied,
    Microphone,
    /// This computer has none of the formats of the line.
    Codec,
    Transfer,
    Failure,
}
impl Problem {
    pub fn text(self) -> &'static str {
        match self {
            Self::Occupied => "meet.phone.occupied",
            Self::Microphone => "meet.phone.mic",
            Self::Codec => "meet.phone.codec",
            Self::Transfer => "meet.phone.transferFailed",
            Self::Failure => "meet.phone.failure",
        }
    }
}

/// What can be done with a call that is answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Hold,
    Resume,
    /// Gives it to this member.
    Transfer(String),
}

pub struct Phone {
    /// This client among the devices of the person.
    device: String,
    pub status: Status,
    pub problem: Option<Problem>,
    /// Something was asked of the server that decides how the call goes on.
    pub busy: bool,
    pub muted: bool,
    /// The person looks at something else while the call goes on.
    pub away: bool,
    /// Whether the place for calls is what the person sees.
    pub shown: bool,
    /// The call that ended last.
    pub last: Option<String>,
    /// Raised when a call ended: there is one more to list.
    pub ended: usize,
    talk: Option<Talk>,
    heard: Instant,
    turn: usize,
    timer: Task<()>,
    _followed: Option<Subscription>,
}

struct Kept(Entity<Phone>);
impl Global for Kept {}

impl Phone {
    pub fn of(cx: &mut App) -> Entity<Self> {
        if let Some(kept) = cx.try_global::<Kept>() {
            return kept.0.clone();
        }
        let phone = cx.new(|cx| {
            cx.on_app_quit(Self::quit).detach();
            Self::new()
        });
        cx.set_global(Kept(phone.clone()));
        phone
    }

    fn new() -> Self {
        Self {
            device: new_id(),
            status: Status::default(),
            problem: None,
            busy: false,
            muted: false,
            away: false,
            shown: false,
            last: None,
            ended: 0,
            talk: None,
            heard: Instant::now(),
            turn: 0,
            timer: Task::ready(()),
            _followed: None,
        }
    }

    /// The client ends, and the call with it: the other end does not listen to silence until the server notices.
    fn quit(&mut self, cx: &mut Context<Self>) -> impl Future<Output = ()> + use<> {
        let ended = self.talk.take().map(|talk| {
            let (api, device) = (Workspace::of(cx).api.clone(), self.device.clone());
            let call = talk.id.clone();
            work::aside(move || {
                let _ = control(&api, &device, &call, "end", None);
            })
        });
        async move {
            if let Some(ended) = ended {
                let _ = ended.await;
            }
        }
    }

    /// Begins anew in a workspace that was opened. A call of the one before ends.
    fn begin(&mut self, cx: &mut Context<Self>) {
        self.release();
        *self = Self {
            turn: self.turn + 1,
            ended: self.ended + 1,
            shown: self.shown,
            ..Self::new()
        };
        if Workspace::of(cx).has("rtc") {
            self._followed = Some(cx.follow(&["rtc.phone."], Self::read));
            self.read(cx);
        }
        cx.notify();
    }

    pub fn call(&self) -> Option<&Call> {
        self.status.call.as_ref()
    }
    /// Whether this client has a telephone call, or is about to.
    pub fn talks(&self) -> bool {
        self.talk.is_some() || self.busy
    }
    /// Whether the keys of the telephone reach the other end. The library sends them as sound only.
    pub fn takes_keys(&self) -> bool {
        let format = self.talk.as_ref().and_then(|talk| talk.format.as_deref());
        format.is_some_and(carries_tones) && self.call().is_some_and(|call| !call.held)
    }
    /// The format both ends agreed on, as `pcmu`.
    pub fn format(&self) -> Option<&str> {
        self.talk.as_ref()?.format.as_deref()
    }

    pub fn read(&mut self, cx: &mut Context<Self>) {
        self.turn += 1;
        let turn = self.turn;
        let input = PhoneStatusInput {
            device: Some(self.device.clone()),
        };
        cx.work(
            move |api| ask::<PhoneStatus, Status>(&api, &input),
            move |phone, answer, cx| {
                if phone.turn != turn {
                    return;
                }
                match answer {
                    Ok(status) => phone.take(status, cx),
                    Err(_) => phone.silent(),
                }
                phone.wait(cx);
            },
        );
    }

    fn wait(&mut self, cx: &mut Context<Self>) {
        let pause = match (&self.status.call, self.status.enabled) {
            (Some(_), _) => PAUSES[0],
            (None, true) => PAUSES[1],
            (None, false) => PAUSES[2],
        };
        self.timer = cx.spawn(async move |phone, cx| {
            cx.background_executor().timer(pause).await;
            let _ = phone.update(cx, Self::read);
        });
    }

    fn take(&mut self, status: Status, cx: &mut Context<Self>) {
        self.heard = Instant::now();
        let now = status.call.as_ref().map(|call| call.id.clone());
        let talking = self.talk.as_ref().map(|talk| talk.id.clone());
        if let Some(call) = status.call.clone()
            && call.retune
            && talking == now
            && !self.busy
        {
            self.status = status;
            return self.retune(call, cx);
        }
        // A line may refuse a call before it was ever listed. What this client began says which one that was.
        let before = self.call().map(|call| call.id.clone()).or(talking.clone());
        if talking.is_some() && talking != now && !self.busy {
            self.release();
        }
        if before.is_some() && before != now {
            self.over(before);
        }
        self.status = status;
    }

    /// The server did not answer. A call goes on without it for a while.
    fn silent(&mut self) {
        if self.busy {
            return;
        }
        self.status.ready = false;
        if self.status.call.is_some() && self.heard.elapsed() > PATIENCE {
            self.release();
            let before = self.status.call.take().map(|call| call.id);
            self.over(before);
            self.problem = Some(Problem::Failure);
        }
    }

    fn over(&mut self, call: Option<String>) {
        self.last = call;
        self.away = false;
        self.ended += 1;
    }

    /// Gives the microphone and the speaker back.
    fn release(&mut self) {
        self.talk = None;
        self.muted = false;
    }

    /// Calls a number the server prepared.
    pub fn start(&mut self, number: Preview, cx: &mut Context<Self>) {
        let order = Order {
            call: number.id,
            action: "start",
            codec: number.codec,
            servers: number.ice,
        };
        self.connect(order, cx);
    }
    pub fn answer(&mut self, cx: &mut Context<Self>) {
        let Some(call) = self.call().cloned().filter(Call::rings) else {
            return;
        };
        let order = Order {
            call: call.id,
            action: "answer",
            codec: call.codec,
            servers: call.ice,
        };
        self.connect(order, cx);
    }

    fn connect(&mut self, order: Order, cx: &mut Context<Self>) {
        if self.talks() || crate::call::goes_on(cx) {
            self.problem = Some(Problem::Occupied);
            return cx.notify();
        }
        let Some(engine) = crate::call::library(cx) else {
            self.problem = Some(Problem::Codec);
            return cx.notify();
        };
        self.busy = true;
        self.problem = None;
        self.last = None;
        self.muted = false;
        self.away = false;
        cx.notify();
        let (api, device) = (Workspace::of(cx).api.clone(), self.device.clone());
        cx.spawn(async move |phone, cx| {
            let call = order.call.clone();
            let made = talk::begin(engine, api.clone(), device.clone(), order).await;
            let begun = made.is_ok();
            let kept = phone.update(cx, |phone, cx| {
                // The person signed out meanwhile, or went to another workspace.
                if phone.device != device {
                    return false;
                }
                phone.busy = false;
                match made {
                    Ok((talk, states)) => {
                        phone.listen(states, cx);
                        phone.talk = Some(talk);
                    }
                    Err(problem) => phone.problem = Some(problem),
                }
                phone.read(cx);
                cx.notify();
                true
            });
            if begun && !kept.unwrap_or(false) {
                let _ = work::aside(move || control(&api, &device, &call, "end", None)).await;
            }
        })
        .detach();
    }

    /// Ends the call when its connection cannot be made, or is lost for good.
    fn listen(&mut self, mut states: talk::States, cx: &mut Context<Self>) {
        cx.spawn(async move |phone, cx| {
            if let Some(call) = states.lost().await {
                let _ = phone.update(cx, |phone, cx| {
                    if phone.talk.as_ref().is_some_and(|talk| talk.id == call) {
                        phone.hang_up(cx);
                    }
                });
            }
        })
        .detach();
    }

    /// Describes this side once more, in the format the other end chose. The microphone stays open.
    fn retune(&mut self, call: Call, cx: &mut Context<Self>) {
        let (Some(engine), Some(talk)) = (crate::call::library(cx), &self.talk) else {
            return;
        };
        let (api, device) = (Workspace::of(cx).api.clone(), self.device.clone());
        let microphone = talk.microphone.clone();
        let order = Order {
            call: call.id.clone(),
            action: "retune",
            codec: call.codec,
            servers: call.ice,
        };
        self.busy = true;
        cx.spawn(async move |phone, cx| {
            let made = talk::again(engine, api, device, order, microphone).await;
            let _ = phone.update(cx, |phone, cx| {
                phone.busy = false;
                match (made, &mut phone.talk) {
                    (Ok((line, format, states)), Some(talk)) if talk.id == call.id => {
                        talk.turn_to(line, format);
                        phone.listen(states, cx);
                    }
                    (Err(problem), Some(_)) => {
                        phone.hang_up(cx);
                        phone.problem = Some(problem);
                    }
                    _ => {}
                }
                phone.read(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Ends the call, or refuses the one that rings.
    pub fn hang_up(&mut self, cx: &mut Context<Self>) {
        let talking = self.talk.as_ref().map(|talk| talk.id.clone());
        let action = if talking.is_some() { "end" } else { "decline" };
        let Some(call) = talking.or(self.call().map(|call| call.id.clone())) else {
            return;
        };
        if self.busy {
            return;
        }
        // It is quiet here at once, whatever the server answers.
        self.release();
        self.status.call = None;
        self.problem = None;
        self.over(Some(call.clone()));
        self.tell(call, action, None, Problem::Failure, cx);
    }

    pub fn change(&mut self, change: Change, cx: &mut Context<Self>) {
        let Some(talk) = self.talk.as_ref().filter(|_| !self.busy) else {
            return;
        };
        let call = talk.id.clone();
        self.problem = None;
        match change {
            Change::Hold => self.tell(call, "hold", None, Problem::Failure, cx),
            Change::Resume => self.tell(call, "resume", None, Problem::Failure, cx),
            Change::Transfer(to) => {
                self.tell(call, "transfer", Some(to), Problem::Transfer, cx);
            }
        }
    }

    fn tell(
        &mut self,
        call: String,
        action: &'static str,
        target: Option<String>,
        problem: Problem,
        cx: &mut Context<Self>,
    ) {
        self.busy = true;
        // What was asked before this knows nothing of it.
        self.turn += 1;
        cx.notify();
        let device = self.device.clone();
        let given_away = target.is_some();
        cx.work(
            move |api| {
                let input = PhoneControlInput {
                    action: action.into(),
                    id: call,
                    device,
                    target,
                    sdp: None,
                };
                ask::<PhoneControl, serde_json::Value>(&api, &input)
            },
            move |phone, answer, cx| {
                phone.busy = false;
                match answer {
                    // The other two go on without this side.
                    Ok(_) if given_away => {
                        phone.release();
                        let before = phone.status.call.take().map(|call| call.id);
                        phone.over(before);
                    }
                    Ok(_) => {}
                    Err(_) => phone.problem = Some(problem),
                }
                phone.read(cx);
            },
        );
    }

    pub fn mute(&mut self, cx: &mut Context<Self>) {
        if let Some(talk) = &self.talk {
            self.muted = !self.muted;
            talk.microphone.enable(!self.muted);
            cx.notify();
        }
    }

    pub fn press(&mut self, key: char, cx: &mut Context<Self>) {
        if !self.takes_keys() {
            return;
        }
        if let Some(talk) = &self.talk
            && talk.line.press(key).is_err()
        {
            self.problem = Some(Problem::Codec);
            cx.notify();
        }
    }

    pub fn look_away(&mut self, away: bool, cx: &mut Context<Self>) {
        self.away = away && self.talk.is_some();
        cx.notify();
    }

    pub fn show(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.shown != shown {
            self.shown = shown;
            cx.notify();
        }
    }

    /// The microphone and the speaker of the call, or nothing for the system's choice.
    pub fn devices(&self) -> (Option<String>, Option<String>) {
        self.talk.as_ref().map_or((None, None), |talk| {
            (talk.device.clone(), talk.speaker.clone())
        })
    }

    pub fn use_speaker(&mut self, device: Option<String>, cx: &mut Context<Self>) {
        let (Some(engine), Some(talk)) = (crate::call::library(cx), &mut self.talk) else {
            return;
        };
        match engine.speaker(device.as_deref()) {
            Ok(()) => talk.speaker = device,
            Err(_) => self.problem = Some(Problem::Failure),
        }
        cx.notify();
    }

    pub fn use_microphone(&mut self, device: Option<String>, cx: &mut Context<Self>) {
        let (Some(engine), Some(talk)) = (crate::call::library(cx), &self.talk) else {
            return;
        };
        let call = talk.id.clone();
        let wish = Microphone {
            device: device.clone(),
            quiet: true,
        };
        cx.spawn(async move |phone, cx| {
            let opened = engine.microphone(wish).await;
            let _ = phone.update(cx, |phone, cx| {
                let muted = phone.muted;
                let talk = phone.talk.as_mut().filter(|talk| talk.id == call);
                match (opened, talk) {
                    (Ok(track), Some(talk)) => {
                        track.enable(!muted);
                        if talk.speak(track, device).is_ok() {
                            phone.problem = None;
                        } else {
                            phone.problem = Some(Problem::Microphone);
                        }
                    }
                    // Whoever wanted it hung up.
                    (Ok(track), None) => track.stop(),
                    (Err(_), Some(_)) => phone.problem = Some(Problem::Microphone),
                    (Err(_), None) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// How the sound arrives and leaves, for a test.
    #[cfg(any(test, feature = "testing"))]
    pub fn line(&self) -> Option<std::sync::Arc<dyn ows_calls::telephone::Telephone>> {
        Some(self.talk.as_ref()?.line.clone())
    }
}

/// Asks for one of the telephone's capabilities, whose answers have no types of their own.
fn ask<C: Capability, T: serde::de::DeserializeOwned>(api: &Api, input: &C::Input) -> Answer<T> {
    let unreadable = |error: serde_json::Error| ows_ui::CallError::Unreadable(error.to_string());
    let input = serde_json::to_value(input).map_err(unreadable)?;
    serde_json::from_value(api.call_value(C::ID, &input)?).map_err(unreadable)
}

/// What is done with a call, and the description that goes with it or comes back.
fn control(
    api: &Api,
    device: &str,
    call: &str,
    action: &str,
    sdp: Option<String>,
) -> Answer<serde_json::Value> {
    let input = PhoneControlInput {
        action: action.into(),
        id: call.into(),
        device: device.into(),
        sdp,
        target: None,
    };
    ask::<PhoneControl, _>(api, &input)
}
