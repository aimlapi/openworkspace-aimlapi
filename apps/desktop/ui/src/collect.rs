//! What somebody said, added to a project: a message of a chat, a comment in a file, a paragraph of a mail. The apps
//! that show these offer it, and the project shows what was added under its communication. What disappears by itself,
//! as a message that expires, is not to be offered: a project keeps what it was given.

use crate::{
    look::Paints,
    parts::{Ask, Named, chip, column, failed, quiet, row, toast_problem, toast_with, waiting},
    passage::{FILE, Passage},
    pick::choice_button,
    route::Route,
    workspace::{Calls, Loaded, Words, open},
};
use gpui::{
    App, AppContext, Context, IntoElement, ParentElement, Render, SharedString, Styled, Window,
    div, prelude::*, px,
};
use gpui_component::{
    Sizable, WindowExt,
    button::{Button, ButtonVariants},
};
use ows_api::{
    Capability, Value,
    projects::{
        IdentityMe, IdentityMeInput, IdentityMeOutput, ProjectBind,
        identity_me::{ActiveGoal, BindingTarget},
    },
};
use serde_json::{Map, json};

/// As much of a text as a project keeps.
const LONGEST: usize = 4000;

/// The capability with a value as what it takes: where something was said goes back as it came.
struct Bind;
impl Capability for Bind {
    const ID: &'static str = <ProjectBind as Capability>::ID;
    type Input = Value;
    type Output = Value;
}

/// Asks whether this person has a project that takes something, since a menu offers it only then.
pub fn ask_collects<V: 'static>(
    cx: &mut Context<V>,
    then: impl FnOnce(&mut V, bool, &mut Context<V>) + 'static,
) {
    cx.call::<IdentityMe>(IdentityMeInput::default(), |view, answer, cx| {
        let collects = answer.is_ok_and(|me| me.has_active_collector_identity);
        then(view, collects, cx);
    });
}

/// Asks for the project this is added to. The anchor of the passage says where it was said, and its `quote` what. The
/// revision of a message is the time it was changed last, or else sent: the workspace refuses one that changed since.
pub fn collect(passage: Passage, window: &mut Window, cx: &mut App) {
    let collect = cx.new(|cx| Collect::new(passage, cx));
    let (shown, asked) = (collect.clone(), collect.clone());
    let title = cx.text("ui.collect.add");
    Ask::new(title.clone(), title)
        .width(520.)
        .ready(move |cx| asked.read(cx).is_ready())
        .open(
            move |_, _| shown.clone().into_any_element(),
            move |window, cx| {
                collect.update(cx, |collect, cx| collect.add(window, cx));
                false
            },
            window,
            cx,
        );
}

struct Collect {
    passage: Passage,
    projects: Loaded<Vec<ActiveGoal>>,
    chosen: String,
    busy: bool,
}
impl Collect {
    fn new(passage: Passage, cx: &mut Context<Self>) -> Self {
        let mut collect = Self {
            passage,
            projects: Loaded::Waiting,
            chosen: String::new(),
            busy: false,
        };
        collect.read(cx);
        collect
    }
    fn is_ready(&self) -> bool {
        !self.busy && !self.chosen.is_empty() && !quote(&self.passage.anchor).is_empty()
    }
    fn read(&mut self, cx: &mut Context<Self>) {
        let input = IdentityMeInput {
            binding_targets: Some(belongs_to(&self.passage).into_iter().collect()),
        };
        cx.call::<IdentityMe>(input, |this, answer, _| {
            let here = &this.passage.resource.workspace;
            let found = answer.map(|me| takers(me, here));
            if let Ok((_, Some(chosen))) = &found {
                this.chosen.clone_from(chosen);
            }
            this.projects.take(found.map(|(projects, _)| projects));
        });
    }
    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_ready() {
            return;
        }
        self.busy = true;
        cx.notify();
        let input = binding(&self.passage, &self.chosen);
        cx.call_in::<Bind>(window, input, |this, answer, window, cx| {
            this.busy = false;
            cx.notify();
            if let Err(error) = answer {
                return toast_problem(&error, window, cx);
            }
            let all = this.projects.ready().into_iter().flatten();
            let title = all.clone().find(|one| one.id == this.chosen);
            let title = title.map(|one| one.title.clone()).unwrap_or_default();
            window.close_dialog(cx);
            let words = cx.text_with("ui.collect.added", &[("project", title.into())]);
            let there = Route::of(["projects", "p", this.chosen.as_str()]);
            let there = there.with("section", "communication");
            let look = cx.text("ui.collect.open");
            let there = move |window: &mut Window, cx: &mut App| open(there.clone(), window, cx);
            toast_with(words, look, there, window, cx);
        });
    }
}
impl Render for Collect {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let kind = match self.passage.anchor.get("kind").and_then(Value::as_str) {
            Some("comment") => "ui.collect.comment",
            Some("mailPart") => "ui.collect.mail",
            _ => "ui.collect.message",
        };
        let said = quote(&self.passage.anchor);
        let where_to = match &self.projects {
            _ if said.is_empty() => quiet(cx.text("ui.collect.nothing"), cx).into_any_element(),
            Loaded::Waiting => waiting(cx).into_any_element(),
            Loaded::Failed(error) => {
                let again = cx.listener(|this, _, _, cx| this.read(cx));
                failed(error, again, cx).into_any_element()
            }
            Loaded::Ready(projects) if projects.is_empty() => column()
                .gap(px(8.))
                .items_start()
                .child(quiet(cx.text("ui.collect.none"), cx))
                .child(
                    Button::new("to-projects")
                        .ghost()
                        .small()
                        .label(cx.text("ui.collect.projects"))
                        .on_click(|_, window, cx| {
                            window.close_dialog(cx);
                            open(Route::of(["projects"]), window, cx);
                        })
                        .named("to-projects"),
                )
                .into_any_element(),
            Loaded::Ready(projects) => {
                let mut choices: Vec<(String, SharedString)> = vec![];
                if self.chosen.is_empty() {
                    choices.push((String::new(), cx.text("ui.collect.choose")));
                }
                let all = projects.iter();
                choices.extend(all.map(|one| (one.id.clone(), one.title.clone().into())));
                let this = cx.entity();
                let choose = move |id: String, _: &mut Window, cx: &mut App| {
                    this.update(cx, |this, cx| {
                        this.chosen = id;
                        cx.notify();
                    });
                };
                row()
                    .gap(px(10.))
                    .child(cx.text("ui.collect.project"))
                    .child(choice_button("collect-into", &self.chosen, choices, choose))
                    .into_any_element()
            }
        };
        column()
            .gap(px(12.))
            .child(
                column()
                    .items_start()
                    .gap(px(8.))
                    .p(px(12.))
                    .rounded(px(8.))
                    .bg(paint.surface_container)
                    .child(chip(
                        cx.text(kind),
                        paint.secondary_container,
                        paint.on_secondary_container,
                    ))
                    .child(
                        div()
                            .id("collected")
                            .w_full()
                            .max_h(px(200.))
                            .overflow_y_scroll()
                            .child(said.clone()),
                    ),
            )
            .child(quiet(cx.text("ui.collect.privacy"), cx))
            .child(where_to)
    }
}

/// The words that were said, as far as a project keeps them.
fn quote(anchor: &Map<String, Value>) -> String {
    let quote = anchor.get("quote").and_then(|quote| quote.get("exact"));
    let mut quote = quote.and_then(Value::as_str).unwrap_or_default();
    // A paragraph of a mail begins where its anchor says, with the space that indents it in Chinese.
    if anchor.get("kind").and_then(Value::as_str) != Some("mailPart") {
        quote = quote.trim();
    }
    quote.chars().take(LONGEST).collect()
}
/// What a project may be linked with already, which says where this belongs: the conversation of a message, or the
/// file of a comment.
fn belongs_to(passage: &Passage) -> Option<BindingTarget> {
    let of = |key: &str| Some(passage.anchor.get(key)?.as_str()?.to_owned());
    let (kind, id) = match of("kind")?.as_str() {
        "message" => (concat!("chat", ".conversation"), of("conversation")?),
        "comment" => (FILE, passage.resource.id.clone()),
        _ => return None,
    };
    Some(BindingTarget {
        r#type: kind.into(),
        id,
    })
}
/// The projects that take something, and the only one it belongs to, if there is one.
fn takers(me: IdentityMeOutput, workspace: &str) -> (Vec<ActiveGoal>, Option<String>) {
    if me.workspace_id != workspace {
        return (vec![], None);
    }
    let linked = me.active_goals.iter();
    let linked = linked.filter(|one| !one.bound_resources.is_empty());
    let only = match linked.collect::<Vec<_>>()[..] {
        [one] => Some(one.id.clone()),
        _ => None,
    };
    let mut takers = me.active_goals;
    takers.retain(|one| one.state == "active" && one.can_collect_evidence);
    let only = only.filter(|id| takers.iter().any(|one| one.id == *id));
    (takers, only)
}
/// What the project keeps: where it was said, the words, and of a message the version that was shown.
fn binding(passage: &Passage, project: &str) -> Value {
    let mut said = passage.anchor.clone();
    said.insert("quote".into(), json!({ "exact": quote(&passage.anchor) }));
    let mut input = json!({
        "projectId": project, "resource": passage.resource, "bindingRole": "supporting",
        "communication": said,
    });
    let is_message = passage.anchor.get("kind").and_then(Value::as_str) == Some("message");
    if is_message && !passage.revision.is_empty() {
        input["pinnedRevision"] = passage.revision.clone().into();
    }
    input
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message() -> Passage {
        serde_json::from_value(json!({
            "resource": { "type": "chat.message", "id": "m", "workspace": "w" }, "revision": "7",
            "anchor": { "kind": "message", "conversation": "c", "message": "m",
                "quote": { "exact": "The crane comes at ten.", "prefix": "Ada: " } },
        }))
        .expect("a passage")
    }

    #[test]
    fn keeps_the_words_and_their_version() {
        let input = binding(&message(), "p");
        assert_eq!(
            input["communication"]["quote"],
            json!({ "exact": "The crane comes at ten." })
        );
        assert_eq!(input["pinnedRevision"], "7");
        assert_eq!(input["resource"]["type"], "chat.message");
        let mut long = message();
        let words = format!(" {} ", "\u{e9}".repeat(LONGEST + 1));
        long.anchor
            .insert("quote".into(), json!({ "exact": words }));
        assert_eq!(quote(&long.anchor), "\u{e9}".repeat(LONGEST));
        long.anchor.insert("kind".into(), "mailPart".into());
        assert!(quote(&long.anchor).starts_with(' '));
        let mut comment = message();
        comment.anchor.insert("kind".into(), "comment".into());
        assert_eq!(binding(&comment, "p").get("pinnedRevision"), None);
    }

    #[test]
    fn a_message_belongs_to_the_only_project_of_its_conversation() {
        let target = belongs_to(&message()).expect("a conversation");
        assert_eq!(target.id, "c");
        let goal = |id: &str, collects: bool, linked: bool| ActiveGoal {
            id: id.into(),
            state: "active".into(),
            can_collect_evidence: collects,
            bound_resources: vec![Default::default(); usize::from(linked)],
            ..ActiveGoal::default()
        };
        let me = |goals: Vec<ActiveGoal>| IdentityMeOutput {
            workspace_id: "w".into(),
            active_goals: goals,
            ..IdentityMeOutput::default()
        };
        let (all, only) = takers(me(vec![goal("a", true, false), goal("b", true, true)]), "w");
        assert_eq!((all.len(), only.as_deref()), (2, Some("b")));
        // One that only reads the project cannot add to it, and where two are linked a person chooses.
        let (all, only) = takers(
            me(vec![goal("a", true, false), goal("b", false, true)]),
            "w",
        );
        assert_eq!((all.len(), only), (1, None));
        let (_, only) = takers(me(vec![goal("a", true, true), goal("b", true, true)]), "w");
        assert_eq!(only, None);
        assert!(
            takers(me(vec![goal("a", true, true)]), "other")
                .0
                .is_empty()
        );
    }
}
