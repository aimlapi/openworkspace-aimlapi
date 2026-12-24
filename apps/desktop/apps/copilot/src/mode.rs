//! What a conversation is for. Each kind has its own bounds: what may go with a question, and who answers it.

use ows_api::copilot::run_start::Context;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Mode {
    /// An ordinary conversation with the assistant.
    #[default]
    Open,
    /// The person's own thread with their agent.
    Private,
    /// Answered by the service whose key the person entered. The ticket stands for that key.
    Own(String),
}

/// How the workspace calls the conversations that set something up, as in modules/copilot/contracts/runs.ts. The first
/// begins in Admin, on the page, and goes on here from the history.
const SET_UP: &str = "admin.setup";
/// Written in two: it is no text of the client.
const IDENTITY: &str = concat!("copilot.", "setup.identity");

impl Mode {
    /// Whether questions are words alone: no files, no sources and nothing of what was open goes with them.
    pub fn is_plain(&self) -> bool {
        matches!(self, Self::Own(_))
    }
}

/// What a conversation that sets something up is about, by what its first question said. One of the history stays what
/// it began as.
pub fn sets_up(first: Option<&str>) -> Option<&'static str> {
    [SET_UP, IDENTITY]
        .into_iter()
        .find(|one| first == Some(one))
}

/// Says with a question that it sets something up. What is open is no part of it.
pub fn context(provider: &str, workspace: &str) -> Context {
    let now = jiff::Timestamp::now().as_millisecond();
    Context {
        schema_version: 1.,
        context_id: format!("desktop-{now}"),
        workspace_id: workspace.to_owned(),
        module_id: "admin".into(),
        surface_id: "#/setup".into(),
        provider_id: provider.to_owned(),
        captured_at: now as f64,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_that_sets_up_stays_one() {
        assert_eq!(sets_up(None), None);
        assert_eq!(sets_up(Some("drive.file")), None);
        assert_eq!(sets_up(Some(IDENTITY)), Some(IDENTITY));
        assert_eq!(sets_up(Some(SET_UP)), Some(SET_UP));
        assert!(Mode::Own("ticket".into()).is_plain());
        assert!(!Mode::Private.is_plain());
    }
}
