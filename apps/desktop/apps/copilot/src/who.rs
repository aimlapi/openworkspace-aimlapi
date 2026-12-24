//! The person's agent as the pages around a conversation show it: who it is, what it works on, and how many decisions
//! wait for the person.

use crate::{approvals, frame::is_member, tasks};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, Global, IntoElement, SharedString, Styled,
    Subscription, WeakEntity, div, px,
};
use ows_api::copilot::{
    AgentGet, AgentGetInput, AgentStatus, AgentStatusInput, AgentStatusOutput, agent_get::Agent,
};
use ows_ui::{Answer, Calls, Paints, Words, Workspace, pieces::tile};

pub struct Who {
    pub agent: Option<Agent>,
    pub status: Option<AgentStatusOutput>,
    pub waiting: usize,
    reads: bool,
    /// Whose agent it is.
    account: String,
    _changed: Subscription,
}

/// The one that is read already, for the next view that shows it.
struct Known(WeakEntity<Who>);
impl Global for Known {}

impl Who {
    pub fn here(cx: &mut App) -> Entity<Self> {
        let known = cx.try_global::<Known>().and_then(|known| known.0.upgrade());
        let account = Workspace::of(cx).account();
        if let Some(known) = known.filter(|known| known.read(cx).account == account) {
            return known;
        }
        let who = cx.new(Self::new);
        cx.set_global(Known(who.downgrade()));
        who
    }

    fn new(cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            agent: None,
            status: None,
            waiting: 0,
            reads: false,
            account: Workspace::of(cx).account(),
            _changed: cx.follow(&["copilot.", "workspace.request."], Self::read),
        };
        this.read(cx);
        this
    }

    /// What happens while it is read is read once more by the next event.
    fn read(&mut self, cx: &mut Context<Self>) {
        if self.reads || !is_member(cx) {
            return;
        }
        self.reads = true;
        cx.work(
            |api| {
                let agent = api.call::<AgentGet>(&AgentGetInput::default())?;
                let status = api.call::<AgentStatus>(&AgentStatusInput::default())?;
                let waiting = approvals::requests(&api, &agent.id)?.len();
                Ok((agent, status, waiting))
            },
            |this, answer: Answer<_>, cx| {
                this.reads = false;
                if let Ok((agent, status, waiting)) = answer {
                    (this.agent, this.status) = (Some(agent), Some(status));
                    this.waiting = waiting;
                    cx.notify();
                }
            },
        );
    }

    /// The agent's face. Guests have none and see the assistant's own sign.
    pub fn face(&self, size: f32, cx: &App) -> AnyElement {
        let state = self.status.as_ref().map_or("idle", |status| &status.state);
        match &self.agent {
            Some(agent) => tasks::face(agent, state, size).into_any_element(),
            None if is_member(cx) => div().size(px(size)).flex_none().into_any_element(),
            None => tile("smart_toy", cx.paint().primary, size).into_any_element(),
        }
    }

    /// What a button is called that opens a conversation with it.
    pub fn asked(&self, cx: &App) -> SharedString {
        match &self.agent {
            Some(agent) => cx.text_with("copilot.askNamed", &[("name", (&agent.name).into())]),
            None => cx.text("copilot.pageTitle"),
        }
    }

    /// How many things it works on now.
    pub fn working(&self) -> usize {
        let status = self.status.as_ref();
        status.map_or(0, |status| status.current.len())
    }
}
