//! What is spoken: a message said to one's agent and heard again, and answers that are read aloud. No microphone and no
//! speaker of this computer is opened: `ows_ui::voice` has pretended ones for the tours.

use crate::{
    looks,
    support::{answers, call, go, model, stamp, start, until},
};
use ows_ui::Language;
use serde_json::{Value, json};
use std::time::Duration;

const SOON: Duration = Duration::from_millis(500);

/// What the stand-in hears in every recording.
const HEARD: &str = "A short meeting.";

/// The texts the model for speech was asked to read.
fn read() -> Vec<String> {
    let model = model().expect("a model stand-in");
    let asked = ureq::get(format!("{model}/stub/requests")).call();
    let asked: Value = asked.unwrap().body_mut().read_json().unwrap();
    let asked = asked.as_array().or(asked["requests"].as_array());
    let asked = asked.expect("a list").iter();
    let asked = asked.filter(|one| one["path"] == "/v1/audio/speech");
    asked
        .map(|one| one["input"].as_str().unwrap_or_default().to_owned())
        .collect()
}
fn was_read(words: &str) -> bool {
    read().iter().any(|text| text.contains(words))
}

/// The next recording cannot be turned into words.
fn hears_nothing() {
    let model = model().expect("a model stand-in");
    let refused = json!({ "model": "whisper-1", "responses": [{ "status": 400 }] });
    let script = ureq::post(format!("{model}/stub/script")).send_json(refused);
    script.expect("the stand-in takes its script");
}

fn speaks(look: &str, language: Language) {
    let Some(mut tour) = start("agent-speaks", look, language) else {
        return;
    };
    call("copilot.speech.set", json!({ "readAloud": false }));
    go(&mut tour, "agent/talk");
    tour.wait("composer");
    tour.wait("voice-record");
    tour.pass(SOON);

    // Said, and sent again once the workspace could not take it the first time.
    let first = format!("You meet Bob at nine, room {}.", stamp());
    answers(HEARD, [json!({ "text": first })]);
    tour.click("voice-record");
    tour.wait("voice-stop");
    tour.pass(Duration::from_millis(1500));
    tour.shot("records");
    tour.click("voice-stop");
    tour.wait("voice-listen");
    hears_nothing();
    tour.click("voice-send");
    tour.wait("voice-said");
    tour.pass(Duration::from_secs(2));
    tour.wait("voice-send");
    tour.shot("not-heard");
    tour.click("voice-send");
    tour.wait("voice-record");
    let session = call("copilot.agent.conversation.get", json!({}))["session"].clone();
    let turns = || {
        let read = call("copilot.session.read", json!({ "id": session }));
        read["turns"].as_array().cloned().unwrap_or_default()
    };
    let said = |answer: &str| {
        let turns = turns();
        let turn = turns.iter().find(|turn| turn["answer"] == *answer);
        turn.cloned()
    };
    until("the agent answers", || said(&first).is_some());
    let turn = said(&first).unwrap();
    assert_eq!(turn["voiceMessage"], true);
    assert_eq!(turn["prompt"], HEARD);
    tour.wait("read-aloud");
    tour.bring("read-aloud");
    tour.click("voice-play");
    tour.wait("voice-pause");
    tour.pass(SOON);
    tour.shot("heard-again");
    // How long it is depends on how busy the computer was: nobody waits for its end.
    tour.click("voice-pause");
    tour.wait_gone("voice-pause");

    // Read aloud by the button.
    assert!(!was_read(&first), "nothing is read that nobody asked for");
    tour.click("read-aloud");
    tour.wait("stop-reading");
    tour.click("stop-reading");
    tour.wait_gone("reading");
    assert!(was_read(&first));
    // Once it was read to its end nothing of that is left either.
    tour.click("read-aloud");
    tour.wait("stop-reading");
    tour.shot("reads");
    tour.wait_gone("reading");

    // And by itself, once the person wants that. Writing ends it.
    call("copilot.speech.set", json!({ "readAloud": true }));
    let mark = stamp();
    let second = format!("Nothing waits for you, says {mark}.");
    answers(&mark, [json!({ "text": second })]);
    tour.click("field");
    tour.write(&format!("What waits? {mark}"));
    tour.click("send");
    tour.wait("reading");
    tour.wait("stop-reading");
    tour.shot("by-itself");
    assert!(was_read(&second));
    tour.click("field");
    tour.write("Thanks");
    tour.wait_gone("reading");
    tour.keys("cmd-a");
    tour.keys("backspace");

    // Nothing speaks to somebody who went elsewhere.
    let mark = stamp();
    let third = format!("Still nothing, says {mark}.");
    let mut late = json!({ "text": third });
    late["delayMs"] = 1500.into();
    answers(&mark, [late]);
    tour.write(&format!("And now? {mark}"));
    tour.click("send");
    tour.wait("stop");
    go(&mut tour, "agent/profile");
    until("the agent answers", || said(&third).is_some());
    tour.pass(Duration::from_secs(2));
    assert!(!was_read(&third));
    call("copilot.speech.set", json!({ "readAloud": null }));
}

looks! {
    agent_speaks: speaks;
}
