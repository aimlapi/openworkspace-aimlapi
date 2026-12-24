//! The panel at the right of whichever app is open, such as the assistant's: it stays while the person goes from place
//! to place, and knows what they look at. An app brings one, the shell draws the button that opens it and the sheet it
//! lies on. On the page it is `AppManifest.sidePanel`.

use crate::{
    route::Route,
    workspace::{Opened, Workspace, open},
};
use gpui::{App, Entity, EventEmitter, Pixels, Window, px};
use std::sync::Mutex;

/// A panel an app brings. It is a [`Page`](crate::Page) like any other: `go` gets the address it was asked for, and
/// `title` is what its button is called, where it has a name of its own.
#[derive(Clone, Copy)]
pub struct Beside {
    /// The first part of the addresses it takes, which are those of the app's own page: `copilot`.
    pub id: &'static str,
    /// The text id of its name.
    pub name: &'static str,
    pub icon: &'static str,
    /// The module of the workspace it belongs to.
    pub module: &'static str,
    pub page: fn(&mut Window, &mut App) -> Box<dyn Opened>,
}

static ALL: Mutex<Vec<Beside>> = Mutex::new(vec![]);

/// Brings a panel. Once, when the client starts.
pub fn add(one: Beside) {
    let mut all = ALL.lock().unwrap();
    if !all.iter().any(|known| known.id == one.id) {
        all.push(one);
    }
}
/// The panels of the modules that are on, for the shell.
pub fn all(cx: &App) -> Vec<Beside> {
    let workspace = Workspace::of(cx);
    let all = ALL.lock().unwrap();
    let all = all.iter().filter(|one| workspace.has(one.module));
    all.copied().collect()
}

/// Where the person is in the workspace: the place of the app that is open, and the panel beside it.
#[derive(Default)]
pub struct Now {
    pub at: Option<Route>,
    pub beside: Option<&'static str>,
}
/// The panel that is open is asked for a place in it.
pub struct Asked(pub Route);
impl EventEmitter<Asked> for Now {}

fn now(cx: &App) -> Entity<Now> {
    Workspace::now(cx)
}

/// Opens the panel an address belongs to and leads it there. Without such a panel, or where the person is on that app's
/// own page already, the page is opened.
pub fn ask(route: Route, window: &mut Window, cx: &mut App) {
    let first = route.part(0).unwrap_or_default();
    let panel = all(cx).into_iter().find(|one| one.id == first);
    let there = now(cx).read(cx).at.as_ref().and_then(|at| at.part(0)) == Some(first);
    match panel {
        Some(panel) if !there => now(cx).update(cx, |now, cx| {
            now.beside = Some(panel.id);
            cx.emit(Asked(route));
            cx.notify();
        }),
        _ => open(route, window, cx),
    }
}
/// Closes the panel that is open.
pub fn close(_: &mut Window, cx: &mut App) {
    now(cx).update(cx, |now, cx| {
        now.beside = None;
        cx.notify();
    });
}

/// How wide the panel is before anyone draws it wider, and what it can be.
const WIDTH: f32 = 380.;
const NARROW: f32 = 340.;
const WIDE: f32 = 760.;
/// Under which name the client keeps the width.
const KEPT: &str = "besideWidth";

/// The width the person drew the panel to on this computer.
pub fn kept(cx: &App) -> Pixels {
    let kept: Option<f32> = Workspace::of(cx).store.choice(KEPT);
    px(kept.unwrap_or(WIDTH))
}
pub fn keep(width: Option<Pixels>, cx: &App) {
    let store = &Workspace::of(cx).store;
    store.choose(KEPT, &width.map(f32::from));
}
/// The width it has where there is `room` for it and the app. Most of the window stays the app's.
pub fn fitting(width: Pixels, room: Pixels) -> Pixels {
    width.min(px(WIDE)).min(room * 0.6).max(px(NARROW))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_app_keeps_its_room() {
        assert_eq!(fitting(px(380.), px(1400.)), px(380.));
        assert_eq!(fitting(px(900.), px(1400.)), px(760.));
        assert_eq!(fitting(px(700.), px(1000.)), px(600.));
        assert_eq!(fitting(px(100.), px(1000.)), px(340.));
    }
}
