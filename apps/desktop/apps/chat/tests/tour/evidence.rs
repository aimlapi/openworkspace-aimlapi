//! A message that goes into a project. The walk makes a project of its own, and removes it.

use crate::{Sample, ask, open, tours};
use ows_ui::Language;
use serde_json::json;
use std::time::Duration;

tours!(evidence);

fn evidence(look: &str, language: Language, mark: &str) {
    let Some(sample) = Sample::new(mark) else {
        return;
    };
    let said = sample.say(&sample.other, "The *venue* confirmed the third of March.");
    let title = format!("Project {}", sample.name);
    let made = json!({ "title": title });
    let project = ask(&sample.me, "projects.project.create", made);
    let project = project["id"].as_str().unwrap().to_owned();
    let read = || {
        let input = json!({ "projectId": project });
        ask(&sample.me, "projects.project.get", input)
    };

    let mut tour = open("chat-evidence", look, language).unwrap();
    let room = format!("room {}", sample.name);
    tour.wait(&room);
    tour.click(&room);
    let message = "message The venue confirmed the third of March.";
    tour.wait(message);
    tour.pass(Duration::from_millis(600));
    tour.right_click(message);
    tour.wait("act evidence");
    tour.shot("menu");
    tour.click("act evidence");
    tour.wait("collect-into");
    tour.click("collect-into");
    let choice = format!("choose {title}");
    tour.wait(&choice);
    tour.click(&choice);
    tour.pass(Duration::from_millis(400));
    tour.shot("choose");
    tour.click("confirm");
    tour.wait_gone("collect-into");
    tour.pass(Duration::from_millis(400));
    tour.shot("added");
    let kept = read();
    let bindings = kept["bindings"].as_array().unwrap();
    assert!(
        bindings
            .iter()
            .any(|one| one["communication"]["resource"]["id"] == said["id"]),
        "{bindings:?}"
    );
    tour.opened();
    tour.click("toast-action");
    let opened = tour.opened();
    let there = format!("#/projects/p/{project}?section=communication");
    assert!(
        opened.iter().any(|link| link.contains(&there)),
        "{opened:?}"
    );

    let archive = json!({ "projectId": project, "note": "The walk is over" });
    ask(&sample.me, "projects.project.archive", archive);
    let remove = json!({ "projectId": project, "expectedVersion": read()["version"] });
    ask(&sample.me, "projects.project.remove", remove);
}
