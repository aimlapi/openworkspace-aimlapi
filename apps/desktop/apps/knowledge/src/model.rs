//! What the workspace answers to searches, as far as it is drawn here: `platform/core/src/knowledge.ts`.

use ows_api::{
    Capability,
    knowledge::{Answer as Ask, ExpertiseMine, ExpertiseSearch, PassageGet, Search},
};
use ows_client::{Api, CallError};
use ows_ui::{
    Answer,
    cited::Answered,
    passage::{Passage, Resource},
};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

/// Calls a capability whose answer is read here, where only a part of it is drawn.
pub fn ask<T: DeserializeOwned>(api: &Api, id: &str, input: &Value) -> Answer<T> {
    let answer = api.call_value(id, input)?;
    serde_json::from_value(answer).map_err(|error| CallError::Unreadable(error.to_string()))
}

/// One page of what a search found.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Page {
    pub passages: Vec<Passage>,
    pub next_cursor: Option<String>,
    /// Apps that did not answer this time.
    pub unavailable_modules: Vec<String>,
}
pub fn search(api: &Api, input: &Value) -> Answer<Page> {
    ask(api, Search::ID, input)
}
/// An answer to the words of a search, from what it found.
pub fn answer(api: &Api, input: &Value) -> Answer<Answered> {
    ask(api, Ask::ID, input)
}

/// What someone wrote or said that suggests them to colleagues who look for the subject.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Contribution {
    /// Names the entry when it is hidden or shown again.
    pub relation: String,
    pub subject: String,
    pub role: String,
    pub hidden: bool,
    pub person: Someone,
    pub source: From,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Someone {
    pub id: String,
    pub name: String,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct From {
    pub resource: Resource,
    pub passage: Option<Value>,
}
impl Contribution {
    /// The passage it comes from, for the way there. The workspace names its resource beside it.
    pub fn passage(&self) -> Passage {
        let anchor = self.source.passage.as_ref().map(|it| it["anchor"].clone());
        Passage {
            resource: self.source.resource.clone(),
            anchor: anchor
                .and_then(|anchor| serde_json::from_value(anchor).ok())
                .unwrap_or_default(),
            ..Passage::default()
        }
    }
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Contributions {
    pub enabled: bool,
    pub entries: Vec<Contribution>,
    pub next_cursor: Option<String>,
}
pub fn contributions(api: &Api, cursor: Option<&str>) -> Answer<Contributions> {
    let input = cursor.map_or(json!({}), |cursor| json!({ "cursor": cursor }));
    ask(api, ExpertiseMine::ID, &input).map(|page| with_subjects(api, page))
}
pub fn colleagues(api: &Api, about: &str) -> Answer<Contributions> {
    let found = ask(api, ExpertiseSearch::ID, &json!({ "query": about }))?;
    Ok(with_subjects(api, found))
}

/// What the workspace calls a source that has no name of its own.
const NAMELESS: [&str; 5] = ["Document", "Message", "Todo", "ActionItem", "Project"];

/// Names the sources without a name by what they say: that it is a to-do tells nobody what someone knows about.
fn with_subjects(api: &Api, mut page: Contributions) -> Contributions {
    for entry in &mut page.entries {
        let id = entry.source.passage.as_ref().map(|passage| &passage["id"]);
        let (true, Some(id)) = (NAMELESS.contains(&entry.subject.as_str()), id) else {
            continue;
        };
        // One that cannot be read any more keeps the word it has.
        let input = json!({ "id": id });
        if let Ok(passage) = ask::<Passage>(api, PassageGet::ID, &input) {
            let words: Vec<_> = passage.text.split_whitespace().collect();
            entry.subject = words.join(" ");
        }
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_contribution_leads_to_the_message_it_was_said_in() {
        let entry: Contribution = serde_json::from_value(json!({
            "relation": "r1", "subject": "Solar roofs", "role": "author", "hidden": false,
            "person": { "id": "p1", "name": "Ada" },
            "source": {
                "resource": { "type": "chat.message", "id": "m1", "workspace": "w" },
                "origin": "author",
                "passage": { "id": "x", "anchor": { "kind": "message", "conversation": "c1" } },
            },
        }))
        .unwrap();
        let route = entry.passage().route().unwrap();
        assert_eq!(route.path, ["chat", "c", "c1", "m", "m1"]);
    }
}
