//! The person's own page of signing in and security. The walk that changes something takes away every way of signing in
//! but the last, so it needs an account of its own, with a password, a passkey and a second step: `OWS_TOUR_OWN_ACCOUNT`
//! names the passkey.

use gpui_component::WindowExt;
use ows_shell::testing::tour;
use ows_ui::{Language, Route, tour::Tour};
use std::time::Duration;

fn page(name: &str, look: &str, language: Language) -> Option<Tour> {
    let entries = vec![ows_security::entry()];
    let mut tour = tour(name, look, language, (1360., 860.), entries)?;
    let route = Route::parse("#/security", "").expect("an address");
    tour.update(|window, cx| ows_ui::open(route, window, cx));
    tour.wait("password");
    Some(tour)
}
/// A picture once what is under way has come in. What said that it is done lies over the page, and is taken away.
fn settle(tour: &mut Tour, picture: &str) {
    tour.pass(Duration::from_millis(600));
    tour.shot(picture);
    tour.update(|window, cx| window.clear_notifications(cx));
    tour.pass(Duration::from_millis(100));
}
/// Opens a dialog, and takes a picture of it.
fn ask(tour: &mut Tour, button: &str, picture: &str) {
    tour.click(button);
    tour.wait("confirm");
    tour.shot(picture);
}
/// Agrees to it, and waits until the page has caught up.
fn agree(tour: &mut Tour) {
    tour.click("confirm");
    tour.wait_gone("confirm");
}
/// Presses what opens in the browser, and sees that it does.
fn opens(tour: &mut Tour, button: &str) {
    tour.click(button);
    let opened = tour.opened();
    assert!(
        opened.iter().any(|address| address.contains("#/security")),
        "{button} opened {opened:?}"
    );
}

fn security((look, language): (&str, Language)) {
    let Some(mut tour) = page("security", look, language) else {
        return;
    };
    settle(&mut tour, "page");
    opens(&mut tour, "password");
    opens(&mut tour, "passkey");
    tour.scroll("password", 600.);
    settle(&mut tour, "rest");
}

fn changes((look, language): (&str, Language)) {
    let Ok(passkey) = std::env::var("OWS_TOUR_OWN_ACCOUNT") else {
        return;
    };
    let Some(mut tour) = page("changes", look, language) else {
        return;
    };
    settle(&mut tour, "page");
    ask(&mut tour, &format!("rename {passkey}"), "rename");
    let name = format!("{passkey}, second drawer");
    tour.click("name");
    tour.keys("secondary-a");
    tour.write(&name);
    agree(&mut tour);
    let remove = format!("remove {name}");
    tour.wait(&remove);
    settle(&mut tour, "renamed");
    ask(&mut tour, "second-step-off", "off");
    agree(&mut tour);
    tour.wait("second-step");
    settle(&mut tour, "step-off");
    opens(&mut tour, "second-step");
    ask(&mut tour, &remove, "remove");
    agree(&mut tour);
    tour.wait_gone(&remove);
    settle(&mut tour, "removed");
    // The last way of signing in stays: the workspace says so.
    ask(&mut tour, "no-password", "no-password");
    agree(&mut tour);
    settle(&mut tour, "last");
    assert!(tour.sees("no-password"));
}

const LIGHT: (&str, Language) = ("slack:light", Language::Chinese);
const DARK: (&str, Language) = ("slack.emerald:dark", Language::English);

#[test]
#[ignore = "needs a workspace that runs"]
fn light_in_chinese() {
    security(LIGHT);
}
#[test]
#[ignore = "needs a workspace that runs"]
fn dark_in_english() {
    security(DARK);
}
#[test]
#[ignore = "needs a workspace that runs, and an account of its own"]
fn changes_in_chinese() {
    changes(LIGHT);
}
#[test]
#[ignore = "needs a workspace that runs, and an account of its own"]
fn changes_in_english() {
    changes(DARK);
}
