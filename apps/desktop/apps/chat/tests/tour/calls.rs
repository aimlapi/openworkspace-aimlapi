//! The ways from a conversation to a meeting. Meet and Calendar are other apps, so the walk ends where they begin.

use crate::{Sample, open, tours};
use ows_ui::{Language, tour::Tour};
use std::time::Duration;

tours!(calls);

fn led(tour: &mut Tour, to: &str) {
    let opened = tour.opened();
    assert!(opened.iter().any(|link| link.contains(to)), "{opened:?}");
}

fn calls(look: &str, language: Language, mark: &str) {
    let Some(sample) = Sample::new(mark) else {
        return;
    };
    sample.say(&sample.other, "Shall we talk?");
    let mut tour = open("chat-calls", look, language).unwrap();
    let room = format!("room {}", sample.name);
    tour.wait(&room);
    tour.click(&room);
    tour.wait("message Shall we talk?");
    tour.pass(Duration::from_millis(400));

    // A meeting is planned in Calendar.
    tour.opened();
    tour.click("call-options");
    tour.wait("plan-meeting");
    tour.shot("ways");
    tour.click("plan-meeting");
    led(&mut tour, "#/calendar?create=meeting");

    // A meeting comes with the next message.
    tour.click("call-options");
    tour.wait("send-link");
    tour.click("send-link");
    tour.wait("no-meeting");
    tour.write("Here is the room");
    tour.shot("with-link");
    tour.click("no-meeting");
    tour.wait_gone("no-meeting");

    // A huddle rings nobody. Its card and the head of the conversation lead into it from then on.
    tour.click("call-options");
    tour.wait("huddle");
    tour.click("huddle");
    let link = tour.until("the huddle", |_| {
        let room = sample.now();
        room["huddle"].as_str().map(str::to_owned)
    });
    tour.pass(Duration::from_millis(800));
    led(&mut tour, &format!("#/meet/call/{link}"));
    tour.shot("huddle");
    tour.click("call");
    tour.pass(Duration::from_millis(400));
    led(&mut tour, &format!("#/meet/call/{link}"));
}
