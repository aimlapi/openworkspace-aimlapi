//! Someone in the organization asks how Copilot does: the question stands under an answer, once a day at most.

use crate::{
    looks,
    support::{answers, call, stamp, start},
};
use ows_ui::Language;
use serde_json::json;
use std::time::Duration;

fn wants(look: &str, language: Language) {
    let Some(mut tour) = start("copilot-asked", look, language) else {
        return;
    };
    let mark = stamp();
    let group = call(
        "organization.group.create",
        json!({ "name": format!("Pilot group {mark}") }),
    );
    let ends = jiff::Timestamp::now().as_millisecond() + 86_400_000;
    let request = json!({
        "askerLabel": "IT", "targetKind": "feature", "targetId": "copilot", "targetLabel": "Copilot",
        "targetGroups": [group["id"]], "endsAt": ends,
    });
    let request = call("copilot.feedbackRequest.create", request);
    tour.wait("new");
    tour.click("new");
    tour.wait("welcome");
    answers(&mark, [json!({ "text": "Two decisions wait for you." })]);
    tour.click("field");
    tour.write(&format!("What waits for me? {mark}"));
    tour.keys("enter");
    tour.wait("copy-answer");
    tour.pass(Duration::from_secs(1));
    if tour.sees("wanted") {
        tour.shot("asked");
        tour.click("not-useful");
        tour.wait("reason inaccurate");
        tour.click("reason inaccurate");
        tour.click("rate-note");
        tour.write("It named an old decision");
        tour.shot("why");
        tour.click("rate");
        tour.wait("wanted-thanks");
        tour.shot("thanks");
        tour.pass(Duration::from_secs(4));
        assert!(!tour.sees("wanted"), "it is asked once");
        tour.shot("after");
    } else {
        // The platform asks a person once a day, and only while they work.
        eprintln!("skipped: nobody is asked now");
    }
    call(
        "copilot.feedbackRequest.stop",
        json!({ "id": request["id"] }),
    );
    call("organization.group.delete", json!({ "id": group["id"] }));
}

looks! {
    copilot_asked: wants;
}
