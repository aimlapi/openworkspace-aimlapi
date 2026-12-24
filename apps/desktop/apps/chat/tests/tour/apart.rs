//! A conversation in a window of its own, a panel that takes the whole width, and what is asked of Copilot.

use crate::{Sample, ask, open, tours};
use ows_ui::Language;
use serde_json::json;
use std::time::Duration;

tours!(apart);

fn apart(look: &str, language: Language, mark: &str) {
    let Some(sample) = Sample::new(mark) else {
        return;
    };
    let first = sample.say(&sample.other, "Is the van loaded?");
    let mut tour = open("chat-apart", look, language).unwrap();

    // Copilot is asked about what is unread, from the list of what happened last.
    let line = format!("home {}", sample.name);
    tour.wait(&line);
    tour.hover(&line);
    tour.pass(Duration::from_millis(400));
    tour.shot("ask-unread");
    tour.opened();
    tour.click(&format!("ask {}", sample.name));
    let opened = tour.opened();
    let asked = |link: &String| link.contains("#/copilot?new=1&prompt=");
    assert!(opened.iter().any(asked), "{opened:?}");

    let room = format!("room {}", sample.name);
    tour.click(&room);
    tour.wait("message Is the van loaded?");

    // A panel takes the conversation's place, and gives it back.
    tour.click("tool-members");
    tour.wait("grow-panel");
    tour.click("grow-panel");
    tour.wait_gone("composer");
    tour.pass(Duration::from_millis(400));
    tour.shot("wide");
    tour.click("grow-panel");
    tour.wait("composer");
    tour.click("close-panel");
    tour.wait_gone("panel");

    // In a window of its own the conversation goes on as it does here, and the client shows the others.
    tour.click("pop-out");
    tour.wait_gone("composer");
    tour.turn_to(1);
    tour.wait("message Is the van loaded?");
    tour.click("field");
    tour.write("Almost");
    tour.keys("enter");
    tour.until("the answer on the server", |_| {
        (sample.last()["text"] == "Almost").then_some(())
    });
    tour.wait("message Almost");
    tour.pass(Duration::from_millis(600));
    tour.shot("window");

    // A thread of it opens in the same window.
    let id = first["id"].as_str().unwrap();
    let answer =
        json!({ "conversation": sample.room, "text": "The chairs are missing", "thread": id });
    ask(&sample.other, "chat.message.send", answer);
    let thread = "replies 1";
    tour.wait(thread);
    tour.click(thread);
    tour.wait("message The chairs are missing");
    tour.pass(Duration::from_millis(400));
    tour.shot("window-thread");

    // Back in the client it is where it was, and the window is gone.
    tour.click("bring-back");
    tour.turn_to(0);
    tour.wait("message The chairs are missing");
    tour.wait("message Almost");
    let windows = tour.until("one window", |cx| {
        (cx.windows().len() == 1).then(|| cx.windows().len())
    });
    assert_eq!(windows, 1);
    tour.shot("back");
}
