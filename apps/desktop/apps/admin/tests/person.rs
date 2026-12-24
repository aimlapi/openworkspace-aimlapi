//! The person's own page of signing in and security. The walk that changes something takes away every way of signing in
//! but the last, so it needs an account of its own, with a password, a passkey and a second step: `OWS_TOUR_OWN_ACCOUNT`
//! names the passkey.

mod support;

use ows_shell::testing::tour;
use ows_ui::{Language, Route, tour::Tour};
use support::Walk;

fn page(name: &str, look: &str, language: Language) -> Option<Tour> {
    let entries = vec![ows_admin::security()];
    let mut tour = tour(name, look, language, (1360., 860.), entries)?;
    let route = Route::parse("#/security", "").expect("an address");
    tour.update(|window, cx| ows_ui::open(route, window, cx));
    tour.wait("password");
    Some(tour)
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
    let Some(mut tour) = page("own-security", look, language) else {
        return;
    };
    tour.later("page");
    opens(&mut tour, "password");
    opens(&mut tour, "passkey");
    tour.scroll("password", 600.);
    tour.later("rest");
}
walks!(own, security);

fn changes((look, language): (&str, Language)) {
    let Ok(passkey) = std::env::var("OWS_TOUR_OWN_ACCOUNT") else {
        return;
    };
    let Some(mut tour) = page("own-changes", look, language) else {
        return;
    };
    tour.later("page");
    tour.step(&format!("rename {passkey}"), "confirm", "rename");
    let name = format!("{passkey}, second drawer");
    tour.fill("name", &name);
    tour.agree();
    let remove = format!("remove {name}");
    tour.wait(&remove);
    tour.settle("renamed");
    tour.step("second-step-off", "confirm", "off");
    tour.agree();
    tour.wait("second-step");
    tour.settle("step-off");
    opens(&mut tour, "second-step");
    tour.step(&remove, "confirm", "remove");
    tour.agree();
    tour.wait_gone(&remove);
    tour.settle("removed");
    // The last way of signing in stays: the workspace says so.
    tour.step("no-password", "confirm", "no-password");
    tour.click("confirm");
    tour.wait_gone("confirm");
    tour.settle("last");
    assert!(tour.sees("no-password"));
}
walks!(own_changes, changes);
