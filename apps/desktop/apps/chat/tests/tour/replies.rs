//! What is done about what another app tells, right in its stream: an invitation, a task and a comment. The walk
//! answers what it finds, so it is only made where nobody else needs it.

use crate::{Sample, ask, feeds::told, open, tours};
use ows_ui::{Language, tour::Tour};
use serde_json::json;
use std::time::Duration;

tours!(replies);

/// Opens the stream of an app, and finds what it tells of something. Answers the title of that notice.
fn stream(tour: &mut Tour, app: &str, about: &str) -> String {
    let feed = format!("feed {app}");
    tour.wait(&feed);
    tour.click(&feed);
    let line = told(tour, about);
    line.trim_start_matches("notice ").to_owned()
}

fn replies(look: &str, language: Language, mark: &str) {
    if std::env::var("OWS_TOUR_FREE").is_err() {
        return;
    }
    let Some(sample) = Sample::new(mark) else {
        return;
    };
    let mut tour = open("chat-replies", look, language).unwrap();

    // An invitation.
    let title = format!("Dress rehearsal {}", sample.name);
    let time = json!({
        "kind": "zoned", "start": "2027-03-03T10:00:00", "end": "2027-03-03T11:00:00", "timeZone": "Europe/Berlin",
    });
    let event = json!({ "title": title, "time": time, "attendees": [sample.ada] });
    let event = ask(&sample.other, "calendar.event.create", event);
    let notice = stream(&mut tour, "calendar", &title);
    tour.wait(&format!("tentative {notice}"));
    tour.pass(Duration::from_millis(400));
    tour.shot("invitation");
    tour.click(&format!("tentative {notice}"));
    tour.until("the answer on the server", |_| {
        let event = ask(
            &sample.other,
            "calendar.event.get",
            json!({ "event": event["id"] }),
        );
        let answers = event["responses"].as_array().cloned().unwrap_or_default();
        let mine = |one: &serde_json::Value| {
            one["person"] == sample.ada.as_str() && one["response"] == "tentative"
        };
        answers.iter().any(mine).then_some(())
    });
    tour.pass(Duration::from_millis(600));
    tour.shot("answered");

    // A task.
    let board = json!({ "conversation": sample.room });
    let list = ask(&sample.other, "chat.todos.board", board)["list"].clone();
    let title = format!("Book the hall {}", sample.name);
    let task = json!({ "title": title, "list": list });
    let task = ask(&sample.other, "todos.item.create", task);
    let assign = json!({ "item": task["id"], "to": sample.ada });
    ask(&sample.other, "todos.item.assign", assign);
    // Only who took a task on can finish it.
    ask(
        &sample.me,
        "todos.item.confirm",
        json!({ "item": task["id"] }),
    );
    let notice = stream(&mut tour, "tasks", &title);
    let finish = format!("finish {notice}");
    tour.wait(&finish);
    tour.pass(Duration::from_millis(400));
    tour.shot("task");
    tour.click(&finish);
    tour.wait_gone(&finish);
    let done = ask(&sample.me, "todos.item.get", json!({ "item": task["id"] }));
    assert_eq!(done["state"], "done", "{done}");
    tour.pass(Duration::from_millis(400));
    tour.shot("done");

    // A comment that names the person.
    let title = format!("Programme {}", sample.name);
    let document = json!({ "name": title, "kind": "doc" });
    let document = ask(&sample.other, "office.document.create", document)["id"].clone();
    let words = json!({ "id": document, "text": "The band, the speeches, the dinner" });
    ask(&sample.other, "office.doc.write", words);
    let grant = json!({
        "id": document, "subject": { "kind": "user", "id": sample.ada }, "role": "editor", "notify": false,
    });
    ask(&sample.other, "drive.access.grant", grant);
    let comment = json!({
        "id": document, "quote": "The band", "text": "@Ada Is this the right order?",
        "mentions": [{ "person": sample.ada, "replace": "@Ada" }],
    });
    ask(&sample.other, "office.comment.add", comment);
    let thread = || {
        let threads = ask(&sample.me, "office.comment.list", json!({ "id": document }));
        threads["threads"][0].clone()
    };
    let notice = stream(&mut tour, "drive", "in a comment");
    let reply = format!("comment-reply {notice}");
    tour.wait(&reply);
    tour.pass(Duration::from_millis(400));
    tour.shot("comment");
    tour.click(&reply);
    tour.wait("comment-field");
    tour.write("Yes, the band is first");
    tour.shot("reply");
    tour.click("comment-send");
    tour.wait(&format!("reply-sent {notice}"));
    let said = thread()["comments"].as_array().cloned().unwrap_or_default();
    assert!(
        said.iter()
            .any(|one| one["text"] == "Yes, the band is first"),
        "{said:?}"
    );
    tour.click(&format!("comment-resolve {notice}"));
    tour.wait_gone(&reply);
    assert_eq!(thread()["resolved"], true);
    tour.pass(Duration::from_millis(400));
    tour.shot("resolved");
}
