//! The business phone against a stand-in of the phone's program on this computer, which calls nobody. A deployment
//! without that program shows what it lacks, which is all there is to see then.

mod support;

use ows_ui::{Language, tour::Tour};
use support::{Walk, console, own};

const EXTENSIONS: &str = "/p/rtc.settings/extensions";
const PHONE: &str = "/p/rtc.settings/phone";

/// The phone's page, ready to be worked on. None where the deployment has no such program.
fn page(tour: &mut Tour) -> Option<()> {
    tour.go(PHONE, "again");
    tour.later("page");
    if !tour.sees("phone") {
        return None;
    }
    if !tour.sees("retention") {
        tour.click("phone");
        tour.wait("retention");
        tour.settle("on");
    }
    Some(())
}
/// Finds someone in a long list by the name, and takes the first who fits.
fn tick(tour: &mut Tour, field: &str, name: &str) {
    let search = format!("search {field}");
    if tour.sees(&search) {
        tour.fill(&search, name);
        tour.pass(std::time::Duration::from_millis(300));
    }
    let found = tour.first(&format!("{field} ")).expect("someone who fits");
    tour.click(&found);
}

fn people((look, language): (&str, Language)) {
    let Some(mut tour) = console("phone-people", look, language) else {
        return;
    };
    if page(&mut tour).is_none() {
        return;
    }
    tour.go(EXTENSIONS, "members");
    tour.later("extensions");
    if !tour.sees("record Ada Lovelace") {
        tour.click("members");
        tour.wait("confirm");
        tick(&mut tour, "members", "Ada Lovelace");
        tick(&mut tour, "members", "Grace Hopper");
        tour.shot("choose");
        tour.agree();
        tour.wait("record Grace Hopper");
        tour.later("given");
    }
    tour.click("menu Grace Hopper");
    tour.step("number", "confirm", "number");
    // Numbers for emergencies are nobody's, which the workspace says.
    tour.fill("number", "1120");
    tour.click("confirm");
    tour.wait("problem");
    tour.shot("refused");
    let number = if language == Language::Chinese {
        "2042"
    } else {
        "2043"
    };
    tour.fill("number", number);
    tour.agree();
    tour.later("changed");
    tour.go(PHONE, "retention");
    tour.step("retention", "confirm", "retention");
    tour.fill("days", "60");
    tour.agree();
    tour.later("kept");
}
walks!(who_has_an_extension, people);

fn line((look, language): (&str, Language)) {
    let Some(mut tour) = console("phone-line", look, language) else {
        return;
    };
    if page(&mut tour).is_none() {
        return;
    }
    let mark = own(language);
    let digits: String = mark.chars().filter(char::is_ascii_digit).collect();
    let number = format!("+1202{digits:0>7}");
    let name = format!("Front desk {mark}");
    assert!(tour.reach("sip"));
    tour.later("providers");
    tour.step("sip", "confirm", "connect");
    tour.fill("name", &name);
    tour.fill("number", &number);
    tour.fill("server", "localhost");
    tour.choose("auth", "admin.phone.digest");
    tour.fill("username", "stand-in");
    tour.fill("password", "only-for-tests");
    tour.shot("account");
    tour.bring("recipient");
    tour.click("recipient");
    let someone = tour.first("choose Ada").expect("whom it rings");
    tour.click(&someone);
    tour.bring("outgoing");
    tour.click("outgoing");
    tour.bring("prefixes");
    tour.fill("prefixes", "+1");
    tour.shot("who");
    tour.bring("check");
    tour.click("check");
    tour.wait("check said");
    tour.shot("checked");
    tour.agree();
    let edit = format!("edit {number}");
    assert!(tour.reach(&edit));
    tour.later("line");
    tour.step(&format!("try {number}"), "probe", "trial");
    tour.click("probe");
    tour.later("probed");
    tour.click("close-details");
    tour.click(&format!("pause {number}"));
    tour.later("paused");
    tour.step(&format!("remove {number}"), "confirm", "remove");
    tour.agree();
    tour.wait_gone(&edit);
    tour.later("removed");
}
walks!(a_line, line);
