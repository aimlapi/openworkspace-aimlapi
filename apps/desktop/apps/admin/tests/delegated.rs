//! Admin as someone sees it who was given one department to look after, and nothing else:
//! with the cookie of that person in `OWS_TOUR_COOKIE`.

mod support;

use ows_ui::Language;
use support::{Walk, console};

fn part((look, language): (&str, Language)) {
    let Some(mut tour) = console("delegated", look, language) else {
        return;
    };
    tour.later("home");
    // What was not given is not there either for someone who knows its address.
    for page in ["models.ai", "identity.sso", "console.brand"] {
        tour.go(&format!("/p/{page}"), "lost");
        tour.go("", "title");
    }
    tour.go("/p/console.brand", "lost");
    tour.shot("not-given");
    // The people of the department are theirs to change; that someone left is not theirs to say, nor who is invited.
    let (own, other) = ("Felix Lee \u{b7} Demo", "Amina Khan \u{b7} Demo");
    tour.go("/p/organization.users", "search");
    tour.wait(&format!("record {own}"));
    assert!(!tour.sees("invite") && !tour.sees("tab former"));
    tour.later("people");
    tour.click(&format!("record {own}"));
    assert!(tour.reach("suspend-one") && !tour.sees("depart"));
    tour.shot("person");
    tour.click("close-details");
    tour.click(&format!("record {other}"));
    tour.wait("parts");
    tour.later("other-person");
    assert!(!tour.sees("profile") && !tour.reach("suspend-one"));
    // So is the department, and no other.
    tour.go("/p/organization.units", "search-console");
    tour.wait("unit Engineering");
    assert!(!tour.sees("create") && !tour.sees("drop-top"));
    tour.click("unit Engineering");
    tour.wait("add-below");
    assert!(tour.sees("tab policies"));
    tour.shot("units");
    tour.click("unit Finance");
    tour.wait_gone("add-below");
    tour.later("other-unit");
    assert!(!tour.sees("tab policies") && !tour.sees("heads"));
    // What they hold they can hand on, and take back.
    tour.go("/p/console.roles", "delegate");
    assert!(!tour.sees("assign") && !tour.sees("tab roles"));
    tour.later("roles");
    tour.step("delegate", "confirm", "hand-over");
    tour.find("person", "Felix");
    tour.agree();
    tour.wait(&format!("record {own}"));
    tour.shot("handed-over");
    tour.step(&format!("record {own}"), "revoke-one", "holder");
    tour.step("revoke-one", "confirm", "take-back");
    tour.agree();
    tour.wait_gone(&format!("record {own}"));
}
walks!(department, part);
