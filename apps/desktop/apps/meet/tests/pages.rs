//! A file that is presented in a call, in real windows that nobody sees, since the workspace's page draws the file:
//! `OWS_TOUR=… OWS_TOUR_COOKIE=ada.cookie OWS_TOUR_OTHER=grace.cookie cargo test -p ows-meet --features library --test
//! pages`. Without them it does nothing.

/// Only a Mac's window can be walked through without the screen, the keyboard or the focus of whoever is there.
#[cfg(target_os = "macos")]
#[path = "pages/walk.rs"]
mod walk;

fn main() {
    #[cfg(target_os = "macos")]
    walk::main();
}
