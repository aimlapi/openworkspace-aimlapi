//! A part of an app that another crate draws, as the workspace's search stands in the assistant's app. The app that has
//! the place lists it among its own parts; the other one is no app of its own then.

use crate::workspace::Opened;
use gpui::{App, Window};
use std::sync::{Mutex, PoisonError};

/// Makes the part's page when it is opened.
pub type Page = fn(&mut Window, &mut App) -> Box<dyn Opened>;

#[derive(Clone, Copy)]
pub struct Inside {
    /// The app that has the place, by the id of its entry.
    pub app: &'static str,
    /// The part's name in the app's addresses: `search` for `#/copilot/search`.
    pub id: &'static str,
    pub page: Page,
}

static ALL: Mutex<Vec<Inside>> = Mutex::new(vec![]);

/// Called where the list of apps is made, before any of them is drawn.
pub fn add(one: Inside) {
    let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
    all.retain(|other| (other.app, other.id) != (one.app, one.id));
    all.push(one);
}
/// The page of a part, where the crate that draws it is there.
pub fn page(app: &str, id: &str) -> Option<Page> {
    let all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
    let one = all.iter().find(|one| (one.app, one.id) == (app, id));
    one.map(|one| one.page)
}
