//! Calls of the agent: when it may, and how one looks when it comes.

use crate::{
    looks,
    support::{call, go, start, until},
};
use ows_ui::Language;
use serde_json::{Value, json};
use std::time::Duration;

const SOON: Duration = Duration::from_millis(600);

fn talk() -> Value {
    call("copilot.agent.conversation.get", json!({}))
}
/// Has the agent call in two seconds, as if the person had asked for this time.
fn soon() {
    let at = jiff::Timestamp::now().as_millisecond() + 2000;
    let version = talk()["calling"]["version"].clone();
    let input =
        json!({ "expectedVersion": version, "enabled": true, "onProposal": false, "at": at });
    call("copilot.agent.call.configure", input);
}

fn rings(look: &str, language: Language) {
    let Some(mut tour) = start("agent-calls", look, language) else {
        return;
    };
    go(&mut tour, "agent/talk");
    tour.wait("call-settings");
    let set = || talk()["calling"].clone();
    if set()["enabled"] == true {
        let input =
            json!({ "expectedVersion": set()["version"], "enabled": false, "onProposal": false });
        call("copilot.agent.call.configure", input);
        tour.pass(SOON);
    }
    tour.click("call-settings");
    tour.wait("enabled");
    tour.shot("off");
    tour.click("enabled");
    tour.wait("proposal");
    tour.click("proposal");
    tour.pass(SOON);
    tour.shot("settings");
    tour.click("confirm");
    until("calls are allowed", || {
        set()["enabled"] == true && set()["onProposal"] == true
    });
    tour.wait_gone("confirm");

    // It rings over whatever is open. No is a no.
    go(&mut tour, "copilot?new=1");
    tour.wait("welcome");
    soon();
    tour.wait("decline-agent");
    tour.pass(SOON);
    tour.shot("rings");
    tour.click("decline-agent");
    tour.wait_gone("agent-rings");
    until("the call is declined", || {
        talk()["invitation"]["state"] != "ringing"
    });
    // It is answered where the person can be heard.
    soon();
    tour.wait("answer-agent");
    tour.click("answer-agent");
    let opened = tour.opened();
    assert!(
        opened.iter().any(|address| address.contains("chat/agent")),
        "{opened:?}"
    );
    let id = talk()["invitation"]["id"].clone();
    let taken = json!({ "id": id, "decision": "accept" });
    call("copilot.agent.call.respond", taken);
    tour.pass(Duration::from_secs(1));
    tour.shot("goes-on");
    tour.click("decline-agent");
    tour.wait_gone("agent-rings");
    let input =
        json!({ "expectedVersion": set()["version"], "enabled": false, "onProposal": false });
    call("copilot.agent.call.configure", input);
}

looks! {
    agent_calls: rings;
}
