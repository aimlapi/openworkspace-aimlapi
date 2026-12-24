//! The dialog that Chat, Mail and the editors open to add something said to a project. It lies in `ui`, and is walked
//! here since this is where the words arrive.

use ows_api::projects::{ProjectGet, ProjectGetInput, ProjectList, ProjectListInput};
use ows_ui::{collect::collect, passage::Passage};
use serde_json::Value;

use crate::common::*;

/// The message the project "Quay opening" quotes, as Chat would hand it over.
fn message() -> Passage {
    let api = workspace();
    let input = ProjectListInput {
        limit: Some(100),
        ..Default::default()
    };
    let all = api.call::<ProjectList>(&input).expect("the projects").goals;
    let quay = all.into_iter().find(|one| one.title == "Quay opening");
    let input = ProjectGetInput {
        project_id: quay.expect("the project with a quote").id,
        ..Default::default()
    };
    let quay = api.call::<ProjectGet>(&input).expect("the project");
    let linked = serde_json::to_value(quay.bindings).expect("what it is linked to");
    let mut all = linked.as_array().expect("a list").iter();
    let said = all.find(|one| one["communication"]["anchor"]["kind"] == "message");
    let said = said.expect("a message that is quoted")["communication"].clone();
    serde_json::from_value(said).expect("a passage")
}

#[test]
#[ignore = "needs a workspace that runs"]
fn adds_what_was_said() {
    for (look, language) in LOOKS {
        let Some(mut tour) = begin("projects-collect", look, language) else {
            return;
        };
        tour.wait("begin-project");
        let title = fresh(&mut tour, "Tour collect");
        let said = message();
        tour.update(|window, cx| collect(said.clone(), window, cx));
        opens(&mut tour, "collect-into");
        tour.shot("belongs");
        tour.click("collect-into");
        settle(&mut tour);
        // The menu opens where the chosen one stands, and the newest is the first.
        tour.scroll("choose Quay opening", -4000.);
        settle(&mut tour);
        tour.click(&format!("choose {title}"));
        settle(&mut tour);
        tour.shot("chosen");
        tour.click("confirm");
        tour.wait_gone("confirm");
        settle(&mut tour);
        tour.shot("added");
        section(&mut tour, "communication");
        tour.shot("there");

        // Words are needed: a message that only holds a picture has none.
        let mut silent = said.clone();
        silent.anchor.insert("quote".into(), Value::Null);
        tour.update(|window, cx| collect(silent, window, cx));
        opens(&mut tour, "confirm");
        tour.shot("nothing");
        tour.keys("escape");
        tour.wait_gone("confirm");
        act(&mut tour, "archive-project");
        agree(&mut tour);
        tour.wait_gone("confirm");
    }
}
