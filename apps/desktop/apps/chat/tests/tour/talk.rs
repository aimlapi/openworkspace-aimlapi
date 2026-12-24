//! Reading and writing while someone else does too.

use crate::{Sample, ask, open, tours};
use ows_ui::Language;
use serde_json::json;

tours!(talk);

/// Reads and writes in a space while someone else does too.
fn talk(look: &str, language: Language, mark: &str) {
    let Some(sample) = Sample::new(mark) else {
        return;
    };
    sample.say(
        &sample.other,
        "*Launch plan*\n- _Venue_ is booked\n- ~Print~ the [agenda](https://example.com/agenda)",
    );
    sample.say(
        &sample.other,
        "> When do we start?\nAt nine. Run `make ready` first:\n```\nmake ready\n```",
    );
    let mut tour = open("chat", look, language).unwrap();
    let room = format!("room {}", sample.name);
    tour.wait(&room);
    tour.shot("side");
    tour.click(&room);
    tour.wait("field");
    tour.wait("new-line");
    tour.shot("room");

    tour.click("field");
    tour.write("I will bring the *badges*");
    tour.keys("shift-enter");
    tour.write("and the lists");
    tour.shot("writing");
    tour.keys("enter");
    tour.wait("message I will bring the badges and the lists");
    let sent = "I will bring the *badges*\nand the lists";
    tour.until("the message on the server", |_| {
        sample.texts().iter().any(|text| text == sent).then_some(())
    });

    // Someone else writes while the conversation is open.
    sample.say(&sample.other, "Thanks!");
    tour.wait("message Thanks!");
    tour.until("the answer to be read", |_| {
        let asked = json!({ "conversation": sample.room });
        let room = ask(&sample.me, "chat.conversation.get", asked);
        (room["unread"] == 0).then_some(())
    });
    tour.pass(std::time::Duration::from_millis(600));
    tour.shot("answered");

    // The notice of a reply names the reply alone, and leads into its thread all the same.
    let asked = sample.say(&sample.me, "Who has the keys?");
    let input = json!({
        "conversation": sample.room, "thread": asked["id"], "text": "They are with me",
    });
    tour.click("go home");
    tour.wait_gone("field");
    let reply = ask(&sample.other, "chat.message.send", input);
    let end = format!("/m/{}", reply["id"].as_str().unwrap());
    let notice = tour.until("the notice of the reply", |_| {
        let input = json!({ "app": "chat", "limit": 20 });
        let told = ask(&sample.me, "notifications.notification.list", input);
        let told = told["notifications"].as_array()?.clone();
        let of_it = |one: &&serde_json::Value| {
            one["link"]
                .as_str()
                .is_some_and(|link| link.ends_with(&end))
        };
        Some(told.iter().find(of_it)?["id"].as_str()?.to_owned())
    });
    tour.click("bell");
    let notice = format!("notice {notice}");
    tour.wait(&notice);
    tour.click(&notice);
    tour.wait("thread");
    tour.wait("message They are with me");
    tour.wait("message Who has the keys?");
    assert!(!tour.sees("retry"));
    tour.pass(std::time::Duration::from_millis(600));
    tour.shot("told");
}
