//! A message as evidence in a project: the project keeps what the message says and where it was said. Every app adds
//! what was said through the same dialog; here stands which messages are offered, and what is handed over.

use crate::{timeline::Timeline, wire::Post};
use gpui::{Context, Window};
use ows_ui::{
    Workspace, collect,
    passage::{Passage, Resource},
};
use serde_json::json;

fn passage(post: &Post, workspace: String) -> Passage {
    let mut said = json!({
        "kind": "message", "conversation": post.conversation, "quote": { "exact": post.text.trim() },
    });
    if let Some(thread) = &post.thread {
        said["thread"] = thread.clone().into();
    }
    Passage {
        resource: Resource {
            kind: "chat.message".into(),
            id: post.id.clone(),
            workspace,
        },
        anchor: said.as_object().cloned().unwrap_or_default(),
        // Which state of the text it was: a message can be changed later.
        revision: post.edited.unwrap_or(post.sent_at).to_string(),
        ..Default::default()
    }
}

impl Timeline {
    /// Whether a message can be added to a project: one that disappears by itself cannot.
    pub fn is_evidence(&self, post: &Post, cx: &Context<Self>) -> bool {
        let stays = self.room.kind() != "ephemeral" && post.expires_at.is_none();
        self.book.read(cx).collects && stays && post.is_whole() && !post.text.trim().is_empty()
    }

    /// Asks for the project, and adds the message to it.
    pub fn add_to_project(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(post) = self.post(id) else {
            return;
        };
        let workspace = Workspace::of(cx).me.workspace.clone().unwrap_or_default();
        collect::collect(passage(post, workspace.id), window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_is_given_the_text_where_it_was_said_and_which_state_of_it() {
        let mut post = Post::default();
        post.message.id = "m".into();
        post.message.conversation = "c".into();
        post.message.text = " The crane comes at ten. ".into();
        post.message.sent_at = 7;
        let given = passage(&post, "w".into());
        assert_eq!(given.revision, "7");
        assert_eq!(
            (&*given.resource.id, &*given.resource.workspace),
            ("m", "w")
        );
        let said = json!({
            "kind": "message", "conversation": "c", "quote": { "exact": "The crane comes at ten." },
        });
        assert_eq!(Some(&given.anchor), said.as_object());
        post.message.thread = Some("t".into());
        post.message.edited = Some(9);
        let given = passage(&post, "w".into());
        assert_eq!(
            (given.anchor["thread"].as_str(), &*given.revision),
            (Some("t"), "9")
        );
    }
}
