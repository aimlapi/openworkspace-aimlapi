//! A model the person pays for: the key is entered, one of its models chosen, and a conversation held with it. The
//! provider is a stand-in: `api.grok.com` is led to the model stand-in by the workspace the tour runs against.

use crate::{
    looks,
    support::{answers, call, fill, go, script, stamp, start, until},
};
use ows_ui::{Language, tour::Tour};
use serde_json::{Value, json};
use std::time::Duration;

const SOON: Duration = Duration::from_millis(600);
/// What the stand-in takes for a key.
const KEY: &str = "stub-key-for-tests";

/// Says what the organization lets people do with keys of their own.
fn allow(rule: Value) {
    let key = "models.policy.memberKeys";
    let settings = call("admin.setting.list", json!({ "scope": "organization" }));
    let mut settings = settings.as_array().unwrap().iter();
    let mine = settings.find(|one| one["key"] == key).expect("the setting");
    let version = mine["own"]["version"].as_i64().unwrap_or(0);
    let input = json!({ "key": key, "value": rule, "expectedVersion": version });
    call("admin.setting.change", input);
}

fn enter(tour: &mut Tour) {
    tour.click("enter-key");
    tour.wait("provider grok");
    tour.shot("providers");
    tour.click("provider grok");
    tour.wait("key");
    tour.click("key");
    tour.write(KEY);
    tour.shot("key");
    tour.click("confirm");
    tour.wait("model");
    tour.pass(SOON);
    tour.shot("models");
    tour.click("confirm");
}

fn pays(look: &str, language: Language) {
    let Some(mut tour) = start("agent-own-model", look, language) else {
        return;
    };
    let mark = stamp();
    allow(json!([
        "text",
        "everyone",
        "provider:grok",
        "provider:qwen"
    ]));
    go(&mut tour, "agent/models");
    tour.wait("enter-key");
    tour.pass(SOON);
    tour.shot("none");
    script(json!([{ "text": "OK" }]));
    enter(&mut tour);
    let key = || call("models.key.get", json!({}));
    until("the key is kept", || !key()["active"].is_null());
    tour.wait("begin-own-chat");
    tour.pass(SOON);
    tour.shot("entered");

    // Words alone.
    tour.click("begin-own-chat");
    tour.wait("own-model");
    let told = "A **suspension bridge** hangs its deck from cables.";
    script(json!([{ "text": told }]));
    fill(&mut tour, "field", "What is a suspension bridge?");
    tour.keys("enter");
    tour.wait("own-answer");
    tour.pass(SOON);
    tour.shot("text");

    // With what the person may read: the same key begins another conversation.
    allow(json!(["full", "everyone", "provider:grok"]));
    tour.click("own-settings");
    tour.wait("begin-own-chat");
    tour.click("begin-own-chat");
    tour.wait("composer");
    tour.pass(SOON);
    tour.shot("workspace");
    answers(
        &mark,
        [json!({ "text": "Your roadmap names two decisions." })],
    );
    tour.click("field");
    tour.write(&format!("What does my roadmap say? {mark}"));
    tour.keys("enter");
    tour.wait("copy-answer");
    tour.pass(SOON);
    tour.shot("asked");
    let sessions = call("copilot.session.list", json!({})).to_string();
    assert!(!sessions.contains(&mark), "it is not in the history");

    tour.click("own-settings");
    tour.wait("clear-key");
    tour.click("clear-key");
    tour.wait("confirm");
    tour.shot("clear");
    tour.click("confirm");
    until("the key is gone", || key()["saved"] == false);
    allow(json!([]));
    tour.pass(SOON);
    tour.shot("forbidden");
}

looks! {
    own_model: pays;
}
