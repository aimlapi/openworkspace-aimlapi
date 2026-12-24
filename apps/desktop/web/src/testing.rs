//! For the tests with real pages: what stands in for the person's browser and for the dialog that saves a file, and on a
//! Mac a window that is walked through without anyone seeing it.

#[cfg(target_os = "linux")]
pub use crate::linux::testing::{ask_a_gone_window, end_for_gone_windows};
#[cfg(target_os = "macos")]
pub use crate::native::stage::{OnPage, Stage, Stages, choose, play, print_into};

use crate::{WebPage, WebText};
use futures_channel::oneshot;
use std::{cell::RefCell, path::PathBuf};

thread_local! {
    static SAVES: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    static BROWSED: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
}
#[cfg(not(target_os = "macos"))]
thread_local! {
    static ASKED: RefCell<Vec<String>> = const { RefCell::new(vec![]) };
}

pub(crate) fn save_to(name: &str) -> Option<PathBuf> {
    SAVES.with_borrow(|folder| folder.as_ref().map(|folder| folder.join(name)))
}
/// The folder that files are saved in without asking.
pub fn save_in(folder: impl Into<PathBuf>) {
    SAVES.set(Some(folder.into()));
}

pub(crate) fn note_browsed(address: String) {
    BROWSED.with_borrow_mut(|browsed| browsed.push(address));
}
/// What would have opened in the person's browser since this was last asked.
pub fn browsed() -> Vec<String> {
    BROWSED.take()
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn note_asked(asked: String) {
    ASKED.with_borrow_mut(|all| all.push(asked));
}
/// Where the views asked to go and what became of it, since this was last asked.
#[cfg(not(target_os = "macos"))]
pub fn asked() -> Vec<String> {
    ASKED.take()
}

/// What a script of the client's answers in a page.
pub fn ask_page(page: &WebPage, script: &str) -> Option<oneshot::Receiver<Option<String>>> {
    page.run(script)
}
/// The same in given text.
pub fn ask_text(text: &WebText, script: &str) -> Option<oneshot::Receiver<Option<String>>> {
    text.run(script)
}
/// Presses a place of a page, as a person does. A Mac's windows have `OnPage` for it.
#[cfg(not(target_os = "macos"))]
pub fn press_page(page: &WebPage, x: f64, y: f64) {
    page.press(x, y);
}
/// The same in given text.
#[cfg(not(target_os = "macos"))]
pub fn press_text(text: &WebText, x: f64, y: f64) {
    text.press(x, y);
}
