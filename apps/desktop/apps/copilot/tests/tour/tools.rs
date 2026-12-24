//! The tools beside the conversation: specialists, reports, the day's briefing, pictures and presentations. What a tour makes it removes, since the workspace is used again.

use crate::{
    looks,
    support::{call, fill, go, script, stamp, start, trash, until},
};
use ows_ui::Language;
use serde_json::json;
use std::time::Duration;

const SOON: Duration = Duration::from_millis(500);

fn note(name: &str, words: &str) -> String {
    let made = call(
        "office.document.create",
        json!({ "kind": "doc", "name": name, "text": words }),
    );
    made["id"].as_str().expect("a file").to_owned()
}

/// A specialist, a report and the day.
fn writes(look: &str, language: Language) {
    let Some(mut tour) = start("copilot-writes", look, language) else {
        return;
    };
    let mark = stamp();
    let (plan, name) = (format!("Launch {mark}"), format!("Launch guide {mark}"));
    let file = note(&plan, "The launch is on December 18 with 300 seats.");
    go(&mut tour, "copilot/gems");
    tour.click("new-gem");
    fill(&mut tour, "name", &name);
    fill(&mut tour, "about", "Knows when we launch");
    fill(
        &mut tour,
        "instructions",
        "Answer in one sentence and name the source.",
    );
    let tick = format!("files {file}");
    fill(&mut tour, "search files", &plan);
    tour.wait(&tick);
    tour.click(&tick);
    tour.shot("gem-form");
    tour.click("confirm");
    let row = format!("gem {name}");
    tour.wait(&row);
    tour.wait_gone("confirm");
    tour.pass(SOON);
    tour.shot("gems");
    tour.click(&row);
    tour.wait("run-gem");
    script(json!([{ "text": "The launch is on **December 18** [1]." }]));
    fill(&mut tour, "prompt", "When do we launch?");
    tour.click("run-gem");
    tour.wait("gem-answer");
    tour.pass(SOON);
    tour.shot("gem");
    tour.click("delete-gem");
    tour.wait("confirm");
    tour.shot("gem-delete");
    tour.click("confirm");
    tour.wait_gone(&row);

    go(&mut tour, "copilot/research");
    tour.click("new-report");
    fill(
        &mut tour,
        "query",
        &format!("How ready is the launch {mark}?"),
    );
    tour.shot("report-form");
    let title = format!("Launch readiness {mark}");
    let report = json!({
        "title": title,
        "summary": "The launch is **on time**; the seats are not all taken.",
        "sections": [
            { "heading": "The date", "body": "It stays on December 18 [c1].", "citationIds": ["c1"] },
            { "heading": "What is open", "body": "- 40 of 300 seats\n- The second speaker", "citationIds": [] },
        ],
    });
    script(json!([{ "text": report.to_string() }]));
    tour.click("confirm");
    tour.wait_gone("confirm");
    let reports = || call("copilot.research.list", json!({})).to_string();
    until("the report is kept", || reports().contains(&title));
    tour.pass(SOON);
    tour.shot("report");

    go(&mut tour, "copilot/briefing");
    tour.wait("make-briefing");
    script(json!([{ "text": "Two meetings today, and the Acme offer is due at 5 pm." }]));
    tour.click("make-briefing");
    tour.wait("briefing");
    tour.click("voice-play");
    tour.wait("voice-pause");
    tour.shot("briefing");
    trash(&file);
}

/// A picture, changed and kept, and a presentation from its outline.
fn makes(look: &str, language: Language) {
    let Some(mut tour) = start("copilot-makes", look, language) else {
        return;
    };
    let mark = stamp();
    go(&mut tour, "copilot/images");
    fill(&mut tour, "prompt", "A suspension bridge at sunrise");
    tour.click("make-image");
    tour.wait("picture");
    tour.pass(SOON);
    tour.shot("image");
    let kept = std::env::temp_dir().join(format!("ows-picture-{mark}.png"));
    tour.answer([kept.clone()]);
    tour.click("save-image");
    until("the picture is written", || kept.exists());
    let bytes = std::fs::read(&kept).unwrap();
    assert!(bytes.starts_with(b"\x89PNG"), "a picture");
    std::fs::remove_file(kept).unwrap();
    tour.bring("changes");
    fill(&mut tour, "changes", "Warmer light");
    tour.bring("edit-image");
    tour.click("edit-image");
    tour.pass(Duration::from_secs(2));
    tour.shot("image-edited");

    let name = format!("Board update {mark}");
    let outline = json!({
        "title": name,
        "slides": [
            { "title": "Where we are", "points": ["Launch on December 18", "300 seats ready"] },
            { "title": "What is next", "points": ["The pilot ends on December 20"] },
        ],
    });
    let slides = json!({
        "slides": [
            { "body": ["The pilot ends on December 20"], "notes": "Say what is next first." },
            { "body": ["Launch on December 18", "300 seats ready"], "notes": "Then where we are." },
        ],
    });
    script(json!([{ "text": outline.to_string() }, { "text": slides.to_string() }]));
    go(&mut tour, "copilot/decks");
    fill(&mut tour, "about", "The launch, for the board");
    fill(&mut tour, "name", &name);
    tour.shot("deck-asked");
    tour.click("plan-deck");
    tour.wait("step 1");
    tour.pass(SOON);
    tour.click("down 0");
    tour.pass(SOON);
    tour.shot("deck-outline");
    tour.bring("make-deck");
    tour.click("make-deck");
    tour.wait("open-deck");
    tour.pass(SOON);
    tour.bring("open-deck");
    tour.shot("deck-made");
    let made = call("drive.file.search", json!({ "query": name }));
    let made = made["files"].as_array().unwrap().iter();
    let made: Vec<_> = made.filter(|file| file["name"] == name.as_str()).collect();
    assert_eq!(made.len(), 1, "one presentation");
    trash(made[0]["id"].as_str().unwrap());
}

looks! {
    tools_write: writes;
    tools_make: makes;
}
