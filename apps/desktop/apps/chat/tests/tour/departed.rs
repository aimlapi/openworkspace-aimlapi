//! Someone who left: what they wrote stays, and so does what was written with them, but nobody writes to them any
//! more. It needs a workspace where that has happened to somebody one had a direct conversation with.

use crate::{Sample, ask, open, tours};
use ows_ui::Language;
use serde_json::{Value, json};
use std::time::Duration;

tours!(departed);

fn departed(look: &str, language: Language, mark: &str) {
    let Some(sample) = Sample::new(mark) else {
        return;
    };
    let rooms = ask(&sample.me, "chat.conversation.list", json!({}));
    let rooms = rooms.as_array().cloned().unwrap_or_default();
    let text = |thing: &Value| thing.as_str().unwrap_or_default().to_owned();
    let direct = |room: &&Value| room["kind"] == "direct" && room["peerState"] == "departed";
    let Some(direct) = rooms.iter().find(direct) else {
        eprintln!("nobody has left here");
        return;
    };
    let people = direct["people"].as_array().cloned().unwrap_or_default();
    let gone = people.iter().find(|person| person["state"] == "departed");
    let name = text(&gone.expect("whoever left")["name"]);
    let both = |room: &&Value| room["kind"] == "space" && room["name"] == "The old crew";
    let space = rooms.iter().find(both).expect("a space they wrote in");
    let mut tour = open("chat-departed", look, language).unwrap();
    let room = format!("room {}", text(&space["name"]));
    tour.wait(&room);
    tour.click(&room);
    let who = format!("sender {name}");
    tour.wait(&who);
    tour.pass(Duration::from_millis(600));
    tour.click(&who);
    tour.wait("history-with");
    assert!(!tour.sees("write-to"));
    tour.pass(Duration::from_millis(400));
    tour.shot("card");
    tour.click("history-with");
    tour.wait("message Thank you for everything");
    tour.wait_gone("person-card");
    assert!(!tour.sees("field"));
    tour.pass(Duration::from_millis(400));
    tour.shot("history");
}
