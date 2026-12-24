//! A message as evidence in a project: the project keeps what the message says and where it was said. Projects has the
//! rules for who may add it and who sees it.

use crate::{form::Form, timeline::Timeline, wire::Post};
use gpui::{Context, Window};
use ows_api::projects::{
    IdentityMe, IdentityMeInput, IdentityMeOutput, ProjectBind, ProjectBindInput,
    identity_me::{ActiveGoal, BindingTarget},
    project_bind::{Communication, Quote, Resource},
};
use ows_ui::{
    Calls, Route, Words, Workspace, open,
    parts::{confirm, toast_problem, toast_with},
};

/// As much of a text as a project keeps.
const LONGEST: usize = 4000;

/// The projects a message can be added to, and the one its conversation belongs to.
fn choice(me: IdentityMeOutput) -> (Vec<ActiveGoal>, Option<String>) {
    let goals = me.active_goals;
    let mut bound = goals.iter().filter(|goal| !goal.bound_resources.is_empty());
    let one = bound.next().filter(|_| bound.next().is_none());
    let one = one.map(|goal| goal.id.clone());
    let open = |goal: &ActiveGoal| goal.state == "active" && goal.can_collect_evidence;
    let open: Vec<_> = goals.into_iter().filter(open).collect();
    let one = one.filter(|id| open.iter().any(|goal| goal.id == *id));
    (open, one)
}

fn said(post: &Post) -> String {
    post.text.trim().chars().take(LONGEST).collect()
}

fn binding(post: &Post, workspace: String, project: String) -> ProjectBindInput {
    let quote = Quote {
        exact: said(post),
        ..Default::default()
    };
    let communication = Communication {
        kind: "message".into(),
        conversation: Some(post.conversation.clone()),
        thread: post.thread.clone(),
        quote: Some(quote),
        ..Default::default()
    };
    ProjectBindInput {
        project_id: project,
        resource: Resource {
            workspace: Some(workspace),
            r#type: "chat.message".into(),
            id: post.id.clone(),
        },
        communication: Some(communication),
        binding_role: "supporting".into(),
        // Which state of the text it was: a message can be changed later.
        pinned_revision: Some(post.edited.unwrap_or(post.sent_at).to_string()),
        ..Default::default()
    }
}

impl Timeline {
    /// Whether a message can be added to a project.
    pub fn is_evidence(&self, post: &Post, cx: &Context<Self>) -> bool {
        let stays = self.room.kind() != "ephemeral" && post.expires_at.is_none();
        self.book.read(cx).collects && stays && post.is_whole() && !post.text.trim().is_empty()
    }

    /// Asks for the project, and adds the message to it.
    pub fn add_to_project(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(post) = self.post(id).cloned() else {
            return;
        };
        let place = BindingTarget {
            r#type: "chat.conversation".into(),
            id: post.conversation.clone(),
        };
        let input = IdentityMeInput {
            binding_targets: Some(vec![place]),
        };
        cx.call_in::<IdentityMe>(window, input, move |_, me, window, cx| {
            let me = match me {
                Ok(me) => me,
                Err(error) => return toast_problem(&error, window, cx),
            };
            let workspace = Workspace::of(cx).me.workspace.clone().unwrap_or_default();
            let (projects, chosen) = choice(me);
            let title = cx.text("chat.evidence.add");
            if projects.is_empty() {
                let (none, browse) = (
                    cx.text("chat.evidence.none"),
                    cx.text("chat.evidence.browse"),
                );
                let there = |window: &mut Window, cx: &mut gpui::App| {
                    open(Route::of(["projects"]), window, cx);
                };
                return confirm(title, none, browse, false, there, window, cx);
            }
            let names = projects.iter();
            let names = names.map(|goal| (goal.id.clone(), goal.title.clone().into()));
            let mut names: Vec<_> = names.collect();
            if chosen.is_none() {
                names.insert(0, (String::new(), cx.text("chat.evidence.choose")));
            }
            Form::new()
                .quote(said(&post).into())
                .choice(
                    "project",
                    cx.text("chat.evidence.project"),
                    &chosen.unwrap_or_default(),
                    names,
                )
                .note(cx.text("chat.evidence.privacy"))
                .open(
                    title.clone(),
                    title,
                    move |form, window, cx| {
                        let project = form.text("project", cx);
                        let Some(goal) = projects.iter().find(|goal| goal.id == project) else {
                            return form.refuse(cx.text("chat.evidence.choose"), cx);
                        };
                        let named = goal.title.clone();
                        let input = binding(&post, workspace.id.clone(), project);
                        let there = Route::of(["projects", "p", &goal.id]);
                        let there = there.with("section", "communication");
                        form.send::<ProjectBind>(input, window, cx, move |_, window, cx| {
                            let said = cx
                                .text_with("chat.evidence.saved", &[("project", (&named).into())]);
                            let action = cx.text("chat.evidence.open");
                            let there = move |window: &mut Window, cx: &mut gpui::App| {
                                open(there.clone(), window, cx);
                            };
                            toast_with(said, action, there, window, cx);
                        });
                    },
                    window,
                    cx,
                );
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ows_api::projects::identity_me::BoundResource;

    #[test]
    fn the_project_of_the_conversation_is_chosen() {
        let goal = |id: &str, may: bool, bound: usize| ActiveGoal {
            id: id.into(),
            state: "active".into(),
            can_collect_evidence: may,
            bound_resources: vec![BoundResource::default(); bound],
            ..Default::default()
        };
        let of = |goals| {
            choice(IdentityMeOutput {
                active_goals: goals,
                ..Default::default()
            })
        };
        let (open, one) = of(vec![goal("a", true, 0), goal("b", true, 1)]);
        assert_eq!((open.len(), one.as_deref()), (2, Some("b")));
        // Two that hold the conversation: the person says which. One they may not add to is not offered.
        let (open, one) = of(vec![goal("a", true, 1), goal("b", false, 1)]);
        assert_eq!((open.len(), one), (1, None));
        let (_, one) = of(vec![goal("a", true, 0), goal("b", false, 1)]);
        assert_eq!(one, None);
    }

    #[test]
    fn a_project_keeps_the_text_and_which_state_of_it() {
        let mut post = Post::default();
        post.message.id = "m".into();
        post.message.conversation = "c".into();
        post.message.text = format!(" {} ", "\u{e9}".repeat(LONGEST + 1));
        post.message.sent_at = 7;
        let kept = binding(&post, "w".into(), "p".into());
        assert_eq!(kept.pinned_revision.as_deref(), Some("7"));
        let said = kept.communication.unwrap().quote.unwrap().exact;
        assert_eq!(said.chars().count(), LONGEST);
        post.message.edited = Some(9);
        let kept = binding(&post, "w".into(), "p".into());
        assert_eq!(kept.pinned_revision.as_deref(), Some("9"));
    }
}
