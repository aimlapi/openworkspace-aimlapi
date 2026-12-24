//! What the workspace knows, as parts of other apps: a search through everything the person can read, with answers from
//! what it found, in the assistant's app at `#/copilot/search`; and what suggests the person to colleagues, among the
//! settings of their agent. The page's `platform/client-core/src/knowledge.tsx` and `KnowledgeContributions.tsx`.

mod kind;
mod model;
mod people;
mod search;

use ows_ui::{
    inside::{self, Inside},
    page,
};

/// Offers both parts to the apps that have the places for them. There is no app of this crate's own.
pub fn offer() {
    ows_ui::texts::add(
        include_str!("../texts/en.json"),
        include_str!("../texts/zh-CN.json"),
    );
    inside::add(Inside {
        app: "copilot",
        id: "search",
        page: page!(search::Search),
    });
    inside::add(Inside {
        app: "agent",
        id: "contributions",
        page: page!(people::People),
    });
}

#[cfg(test)]
mod tests {
    /// Every text the code names is there, in both languages.
    #[test]
    fn texts_are_complete() {
        ows_ui::texts::check(
            include_str!("../texts/en.json"),
            include_str!("../texts/zh-CN.json"),
            &[
                include_str!("kind.rs"),
                include_str!("people.rs"),
                include_str!("search.rs"),
                include_str!("search/filters.rs"),
                include_str!("search/found.rs"),
            ],
            &["knowledge."],
        );
    }
}
