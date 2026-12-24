//! The agent that hosts the call for a person: who it is, what it does, what it asks its person to confirm, and what it
//! did (docs/ui/meet.md, "The hosting agent"). What a host sets of it is in `agent`.

use super::{super::Room, Does, Doing, beat};
use crate::page::names::said;
use gpui::{App, Context, Entity, SharedString, Subscription, Task, Window};
use ows_api::{
    meet::{
        AgentFloor, AgentFloorInput, AgentGet, AgentGetInput, AgentGetOutput, AgentUpdate,
        AgentUpdateInput,
        agent_get::{ActivityItem, Agent3, Delegation, PendingItem},
    },
    workspace::{RequestDecide, RequestDecideInput},
};
use ows_ui::{Calls, Words, Workspace};

/// Its state is told live, and all the rest by events. This is for what both missed.
const PAUSE: u64 = 15;

pub struct Hosting {
    pub room: Entity<Room>,
    pub agent: Option<AgentGetOutput>,
    /// The last of its acts the person has read.
    read: Option<String>,
    doing: Doing,
    _beat: (Subscription, Task<()>),
}

impl Hosting {
    pub fn new(room: Entity<Room>, cx: &mut Context<Self>) -> Self {
        let kinds = &["meet.agent.", "meet.listening.", "workspace.request."];
        Self {
            room,
            agent: None,
            read: None,
            doing: Doing::default(),
            _beat: beat(kinds, PAUSE, cx, Self::read),
        }
    }

    pub fn delegation(&self) -> Option<&Delegation> {
        self.agent.as_ref()?.delegation.as_ref()
    }

    /// The call it is about, once the person is in it.
    pub fn call(&self, cx: &App) -> Option<String> {
        self.room.read(cx).id().map(str::to_owned)
    }

    /// Whether an agent hosts, and is in the call.
    pub fn is_there(&self) -> bool {
        let agent = self.agent.as_ref();
        agent.is_some_and(|it| it.delegation.is_some() && it.participant.is_some())
    }

    /// Whether it was told to stop for now.
    pub fn is_held(&self) -> bool {
        let state = self.agent.as_ref().and_then(|agent| agent.state.as_deref());
        state == Some("held")
    }

    /// Whether it hears the room.
    pub fn listens(&self) -> bool {
        let agent = self.agent.as_ref();
        let Some(own) = agent.and_then(|it| it.participant.as_ref()) else {
            return false;
        };
        let mut hears = agent.iter().flat_map(|it| it.listening.iter().flatten());
        hears.any(|it| it.participant == own.id)
    }

    /// Why the person cannot appoint one.
    pub fn refuses(&self, cx: &App) -> Option<SharedString> {
        let agent = self.agent.as_ref().filter(|it| it.delegation.is_none())?;
        let appoint = agent.appoint.as_ref().filter(|it| !it.allowed)?;
        let reason = appoint.reason.as_deref().unwrap_or("not_host");
        Some(cx.text(&format!("meet.hosting.refusal.{reason}")))
    }

    /// Whose agent it is, said with its name.
    pub fn name(&self, cx: &App) -> Option<SharedString> {
        let agent = self.agent.as_ref()?;
        let person = agent.participant.as_ref()?;
        let name = &person.user.name;
        let owner = person.agent.as_ref().and_then(|it| it.for_name.as_ref());
        let known = agent.delegation.as_ref().map(|it| &it.agent);
        let known = known.filter(|known| known.id == person.user.id);
        Some(match (known, owner) {
            (Some(known), Some(owner)) => cx.text_with(
                "meet.hosting.owner",
                &[("name", (&known.name).into()), ("owner", owner.into())],
            ),
            _ => name.clone().into(),
        })
    }

    /// Whether the person appointed it: whoever did not may only hold and stop it.
    pub fn is_mine(&self, cx: &App) -> bool {
        let me = &Workspace::of(cx).me.user.id;
        self.delegation().is_some_and(|it| it.appointed_by == *me)
    }

    /// One of the agents in the call, by its participant.
    pub fn agent(&self, participant: &str) -> Option<&Agent3> {
        let mut agents = self.agent.iter().flat_map(|it| it.agents.iter().flatten());
        agents.find(|it| it.participant.id == participant)
    }

    pub fn has_floor(&self, agent: &Agent3) -> bool {
        let floor = self.agent.as_ref().and_then(|it| it.floor.as_ref());
        floor.is_some_and(|floor| floor.delegation == agent.delegation)
    }

    /// Tells the agent that hosts now what its host decided about the minutes.
    pub fn post(&mut self, review: bool, share: String, window: &Window, cx: &mut Context<Self>) {
        let (Some(call), Some(it)) = (self.call(cx), self.delegation()) else {
            return;
        };
        let input = AgentUpdateInput {
            call,
            revision: it.revision,
            review_before_post: Some(review),
            minutes_share: Some(share),
            ..Default::default()
        };
        self.act::<AgentUpdate>(input, window, cx, |_, _, _| {});
    }

    /// Lets an agent that came for somebody speak, or takes the floor back from it.
    pub fn give_floor(&mut self, participant: &str, window: &Window, cx: &mut Context<Self>) {
        let (Some(call), Some(agent)) = (self.call(cx), self.agent(participant)) else {
            return;
        };
        let delegation = (!self.has_floor(agent)).then(|| agent.delegation.clone());
        let input = AgentFloorInput {
            call,
            delegation,
            ..Default::default()
        };
        self.act::<AgentFloor>(input, window, cx, |_, _, _| {});
    }

    /// What it asks its person before it does it.
    pub fn pending(&self) -> &[PendingItem] {
        let agent = self.agent.as_ref();
        agent.and_then(|it| it.pending.as_deref()).unwrap_or(&[])
    }

    pub fn decide(&mut self, id: String, yes: bool, window: &Window, cx: &mut Context<Self>) {
        let input = RequestDecideInput {
            id,
            decision: if yes { "approve" } else { "decline" }.into(),
            ..Default::default()
        };
        self.act::<RequestDecide>(input, window, cx, |_, _, _| {});
    }

    /// What it did last, until the person puts that away.
    pub fn news(&self) -> Option<&ActivityItem> {
        let last = self.agent.as_ref()?.activity.as_ref()?.last()?;
        (self.read.as_ref() != Some(&last.id)).then_some(last)
    }

    pub fn put_away(&mut self, cx: &mut Context<Self>) {
        self.read = self.news().map(|it| it.id.clone()).or(self.read.take());
        cx.notify();
    }

    pub fn problem(&self) -> Option<SharedString> {
        self.doing.problem.clone()
    }

    pub fn is_busy(&self) -> bool {
        self.doing.busy
    }
}

impl Does for Hosting {
    fn doing(&mut self) -> &mut Doing {
        &mut self.doing
    }
    fn read(&mut self, cx: &mut Context<Self>) {
        // Only a meeting has an agent that hosts it.
        let meets = self.room.read(cx).is_meeting();
        let Some(call) = self.call(cx).filter(|_| meets) else {
            return;
        };
        let input = AgentGetInput {
            call: Some(call),
            meeting: None,
        };
        cx.call::<AgentGet>(input, |this, answer, _| this.agent = answer.ok());
    }
}

/// What the agent did, in words.
pub fn told(act: &ActivityItem, cx: &App) -> SharedString {
    let me = &Workspace::of(cx).me.user.id;
    let own = act.recipient.as_ref() == Some(me);
    let target = act.target.as_ref();
    let target = target.and_then(|it| it.name.as_ref().or(it.user.as_ref()));
    let target = target.map_or("", String::as_str);
    let id = match act.action.as_str() {
        "mute" if own && act.reason.is_some() => "mutedYouReason",
        "mute" if own => "mutedYou",
        "mute" => "muted",
        "restrict" => "restricted",
        "admit" => "admitted",
        "remove" => "removed",
        "end" => "ended",
        "lock" => "locked",
        "unlock" => "unlocked",
        "lower_hand" => "loweredHand",
        "recording_start" => "recordingStart",
        "recording_stop" => "recordingStop",
        "attendance" => "attendance",
        _ => "generic",
    };
    let reason = act.reason.as_deref().unwrap_or_default();
    let words = [
        ("agent", said(&act.agent.name, cx).into()),
        ("target", target.into()),
        ("reason", reason.into()),
        ("capability", act.capability.as_str().into()),
    ];
    cx.text_with(&format!("meet.hosting.act.{id}"), &words)
}
