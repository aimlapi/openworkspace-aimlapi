//! What a group settles for itself. Groups stay for good, so they are only made where the workspace is there for
//! nothing else.

use crate::{Sample, ask, open, tours};
use ows_ui::Language;
use serde_json::json;
use std::time::Duration;

tours!(groups);

fn groups(look: &str, language: Language, mark: &str) {
    if std::env::var("OWS_TOUR_FREE").is_err() {
        return;
    }
    let Some(sample) = Sample::new(mark) else {
        return;
    };
    let found = json!({ "query": "Bob", "kinds": ["member"] });
    let bob = ask(&sample.me, "chat.recipient.search", found)["results"][0]["id"].clone();
    let name = format!("{} trio", sample.name);
    let made = json!({ "kind": "group", "name": name, "people": [sample.grace, bob] });
    let made = ask(&sample.me, "chat.conversation.create", made);
    let now = || {
        let input = json!({ "conversation": made["id"] });
        ask(&sample.me, "chat.conversation.get", input)
    };
    let mut tour = open("chat-groups", look, language).unwrap();
    let place = format!("#/chat/c/{}", made["id"].as_str().unwrap());
    let place = ows_ui::Route::parse(&place, "").unwrap();
    tour.update(|window, cx| ows_ui::open(place, window, cx));
    tour.wait("room-title");

    // Pinned from its own menu.
    tour.click("room-title");
    tour.wait("group-settings");
    tour.shot("menu");
    tour.click("pin");
    tour.until("the pin on the server", |_| {
        (!now()["pinnedAt"].is_null()).then_some(())
    });

    // Whether everyone brings their secretary along.
    let allowed = || now()["settings"]["personalSecretaries"] == true;
    let before = allowed();
    tour.click("room-title");
    tour.wait("group-settings");
    tour.click("group-settings");
    tour.wait("secretaries");
    tour.click("secretaries");
    tour.pass(Duration::from_millis(400));
    tour.shot("settings");
    tour.click("confirm");
    tour.wait_gone("secretaries");
    tour.until("the setting on the server", |_| {
        (allowed() != before).then_some(())
    });
}
