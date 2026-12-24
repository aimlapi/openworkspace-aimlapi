//! The sections of the list: the two the chat has itself, for direct messages and for spaces, and those a person made.
//! The person's own are the workspace's, and so is their order. What belongs to the other two is kept on this computer.

use crate::book::Book;
use gpui::{Context, Window};
use ows_api::chat;
use ows_ui::{Answer, Calls, Workspace, parts::toast_problem};
use serde::{Deserialize, Serialize};

/// Where the choice of section is kept on this computer.
pub const GROUPS: &str = "chat.groups";
pub const PLACES: &str = "chat.section.places";
const BUILT: [&str; 2] = ["direct", "spaces"];

/// Where the two sections the chat has itself stand in the list.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Places {
    direct: usize,
    spaces: usize,
}
impl Default for Places {
    fn default() -> Self {
        Self {
            direct: 0,
            spaces: 1,
        }
    }
}
impl Places {
    fn of(order: &[String]) -> Self {
        let [direct, spaces] =
            BUILT.map(|id| order.iter().position(|one| one == id).unwrap_or_default());
        Self { direct, spaces }
    }
    /// All sections, with these two among the person's own.
    fn among(self, mut own: Vec<String>) -> Vec<String> {
        let mut built = [(self.direct, BUILT[0]), (self.spaces, BUILT[1])];
        built.sort_unstable();
        for (at, id) in built {
            own.insert(at.min(own.len()), id.to_owned());
        }
        own
    }
}

/// The order once a section was put where another one stands: before it, or behind it on the way down.
fn moved(mut order: Vec<String>, section: &str, to: &str) -> Vec<String> {
    let at = |id: &str| order.iter().position(|one| one == id);
    if let (Some(from), Some(to)) = (at(section), at(to)) {
        let section = order.remove(from);
        order.insert(to, section);
    }
    order
}

impl Book {
    /// The section a conversation stands in: one of the person's own by its id, or `direct` or `spaces`.
    pub fn place_of(&self, room: &str) -> String {
        let has = |section: &&chat::section_list::Section| {
            section.conversations.iter().any(|id| id == room)
        };
        if let Some(section) = self.sections.iter().find(has) {
            return section.id.clone();
        }
        let built =
            self.room(room).map_or(
                "direct",
                |room| {
                    if room.is_space() { "spaces" } else { "direct" }
                },
            );
        let kept = self.groups.get(room).cloned();
        kept.unwrap_or_else(|| built.to_owned())
    }
    /// Moves a conversation into a section.
    pub fn put(&mut self, room: &str, section: &str, window: &Window, cx: &mut Context<Self>) {
        if self.place_of(room) == section {
            return;
        }
        let built = BUILT.contains(&section);
        if built {
            self.groups.insert(room.to_owned(), section.to_owned());
            let store = &Workspace::of(cx).store;
            store.choose(GROUPS, &self.groups);
        }
        let own = self
            .sections
            .iter()
            .any(|own| own.conversations.iter().any(|id| id == room));
        for own in &mut self.sections {
            own.conversations.retain(|id| id != room);
            if own.id == section {
                own.conversations.push(room.to_owned());
            }
        }
        cx.notify();
        if own || !built {
            let input = chat::SectionAssignInput {
                conversation: room.to_owned(),
                section: (!built).then(|| section.to_owned()),
            };
            cx.call_in::<chat::SectionAssign>(window, input, Self::arranged);
        }
    }
    /// Moves one of the person's own sections up or down.
    pub fn shift(&mut self, section: &str, by: isize, window: &Window, cx: &mut Context<Self>) {
        let Some(at) = self.sections.iter().position(|own| own.id == section) else {
            return;
        };
        let to = at.saturating_add_signed(by).min(self.sections.len() - 1);
        self.sections.swap(at, to);
        self.reorder(window, cx);
    }
    /// The sections in the order of the list.
    pub fn order(&self) -> Vec<String> {
        let own = self.sections.iter().map(|own| own.id.clone());
        self.places.among(own.collect())
    }
    /// Puts a section where another one stands.
    pub fn move_section(
        &mut self,
        section: &str,
        to: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let order = moved(self.order(), section, to);
        self.places = Places::of(&order);
        Workspace::of(cx).store.choose(PLACES, &self.places);
        let at = |id: &str| order.iter().position(|one| one == id);
        let before = self.sections.clone();
        self.sections.sort_by_key(|own| at(&own.id));
        if self.sections != before {
            self.reorder(window, cx);
        }
        cx.notify();
    }
    fn reorder(&mut self, window: &Window, cx: &mut Context<Self>) {
        cx.notify();
        let sections = self.sections.iter().map(|own| own.id.clone()).collect();
        let input = chat::SectionReorderInput { sections };
        cx.call_in::<chat::SectionReorder>(window, input, Self::arranged);
    }
    /// Opens or closes one of the person's own sections.
    pub fn fold(&mut self, section: &str, closed: bool, window: &Window, cx: &mut Context<Self>) {
        if let Some(own) = self.sections.iter_mut().find(|own| own.id == section) {
            own.collapsed = closed;
        }
        cx.notify();
        let input = chat::SectionUpdateInput {
            section: section.to_owned(),
            name: None,
            collapsed: Some(closed),
        };
        cx.call_in::<chat::SectionUpdate>(window, input, Self::arranged);
    }

    /// Runs a change of sections and reads them again.
    pub fn arranged<T>(&mut self, answer: Answer<T>, window: &mut Window, cx: &mut Context<Self>) {
        if let Err(error) = answer {
            toast_problem(&error, window, cx);
        }
        self.read_sections(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_section_is_put_where_another_one_stands() {
        let own = || vec!["one".to_owned(), "two".to_owned()];
        let order = Places::default().among(own());
        assert_eq!(order, ["direct", "spaces", "one", "two"]);
        let down = moved(order.clone(), "direct", "one");
        assert_eq!(down, ["spaces", "one", "direct", "two"]);
        assert_eq!(Places::of(&down).among(own()), down);
        let up = moved(down, "two", "spaces");
        assert_eq!(up, ["two", "spaces", "one", "direct"]);
        assert_eq!(moved(up.clone(), "gone", "one"), up);
        // Sections that were taken away leave the two at the end.
        assert_eq!(Places::of(&up).among(vec![]), ["spaces", "direct"]);
    }
}
