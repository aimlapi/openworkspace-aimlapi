//! What a conversation is for. Each kind has its own bounds: what may go with a question, and who answers it.

use ows_api::copilot::run_start::Context;

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Mode {
    /// An ordinary conversation with the assistant.
    #[default]
    Open,
    /// The person's own thread with their agent.
    Private,
    /// An administrator sets the organization up with the assistant, step by step.
    SetUp,
    /// Answered by the service whose key the person entered. The ticket stands for that key.
    Own(String),
}

/// How the workspace calls the conversations that set something up, as in modules/copilot/contracts/runs.ts.
const SET_UP: &str = "admin.setup";
/// Written in two: it is no text of the client.
const IDENTITY: &str = concat!("copilot.", "setup.identity");

impl Mode {
    /// Whether questions are words alone: no files, no sources and nothing of what was open goes with them.
    pub fn is_plain(&self) -> bool {
        matches!(self, Self::SetUp | Self::Own(_))
    }

    /// What a conversation that sets something up is about. One of the history stays what it began as.
    pub fn sets_up(&self, first: Option<&str>) -> Option<&'static str> {
        match (first, self) {
            (Some(SET_UP), _) => Some(SET_UP),
            (Some(IDENTITY), _) => Some(IDENTITY),
            (_, Self::SetUp) => Some(SET_UP),
            _ => None,
        }
    }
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
        assert_eq!(Mode::Open.sets_up(None), None);
        assert_eq!(Mode::Open.sets_up(Some("drive.file")), None);
        assert_eq!(Mode::Open.sets_up(Some(IDENTITY)), Some(IDENTITY));
        assert_eq!(Mode::SetUp.sets_up(None), Some(SET_UP));
        assert!(Mode::Own("ticket".into()).is_plain());
        assert!(!Mode::Private.is_plain());
    }
}
