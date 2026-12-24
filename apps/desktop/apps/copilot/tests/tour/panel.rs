//! The assistant beside whichever app is open: it is asked about what stands there, keeps the conversation while the
//! person goes on, and hands it to the page.

use crate::{
    looks,
    seen::files,
    support::{answers, call, finds, go, stamp, start_with, tool, until},
};
use ows_ui::Language;
use serde_json::json;
use std::time::Duration;

const SOON: Duration = Duration::from_millis(700);

fn beside(look: &str, language: Language) {
    let Some(mut tour) = start_with("copilot-beside", look, language, vec![files()]) else {
        return;
    };
    let mark = stamp();
    let list = json!({ "title": format!("Errands {mark}") });
    let list = call("todos.list.create", list);
    let list = list["id"].as_str().expect("a list").to_owned();
    go(&mut tour, "file/sample-notes");
    tour.wait("a file");
    tour.click("beside copilot");
    tour.wait("welcome");
    tour.wait("ask-about");
    tour.pass(SOON);
    tour.shot("welcome");
    assert!(tour.sees("a file"), "the app stays");
    // It is asked about what is open.
    tour.click("ask-about");
    tour.wait("about-page");
    let said =
        "It names **two decisions** and one open question:\n\n- who signs\n- when the pilot ends";
    answers(&mark, [json!({ "text": said })]);
    tour.click("field");
    tour.write(&format!("What does it leave open? {mark}"));
    tour.keys("enter");
    tour.wait("copy-answer");
    let kept = || {
        let list = call("copilot.session.list", json!({}));
        let sessions = list.as_array().cloned().unwrap_or_default();
        let mut sessions = sessions.into_iter();
        let mine = sessions.find(|one| one["title"].as_str().is_some_and(|it| it.contains(&mark)));
        mine.map(|one| call("copilot.session.read", json!({ "id": one["id"] })).to_string())
    };
    until("the question names the file", || {
        kept().is_some_and(|kept| kept.contains("sample-notes"))
    });
    tour.pass(SOON);
    tour.shot("answer");
    // What needs a yes holds in the little room there is.
    let call_it = tool("todos_list_delete", json!({ "list": list }));
    answers(
        &mark,
        [
            finds("delete a to-do list"),
            call_it,
            json!({ "text": "I left the list as it is." }),
        ],
    );
    tour.click("field");
    tour.write(&format!("Delete my old errands {mark}"));
    tour.keys("enter");
    tour.wait("deny");
    tour.pass(SOON);
    tour.shot("ask");
    tour.click("deny");
    tour.wait("step todos.list.delete");
    tour.pass(SOON);
    tour.shot("denied");
    // The person goes on, and the conversation stays.
    go(&mut tour, "file/sample-brief");
    tour.wait("ask-about");
    assert!(tour.sees("copy-answer"), "the conversation stays");
    tour.click("beside-history");
    tour.wait("beside-back");
    tour.pass(SOON);
    tour.shot("history");
    tour.click("beside-back");
    tour.wait("copy-answer");
    // Its page shows the same, and closes it here.
    tour.click("beside-full");
    tour.wait("copy-answer");
    tour.wait_gone("beside-close");
    go(&mut tour, "file/sample-notes");
    tour.click("beside copilot");
    tour.wait("beside-new");
    tour.click("beside-new");
    tour.wait("welcome");
    tour.click("beside-close");
    tour.wait_gone("beside-close");
    assert!(tour.sees("a file"), "the app has its room again");
    call("todos.list.delete", json!({ "list": list }));
}

looks! {
    panel_beside: beside;
}
