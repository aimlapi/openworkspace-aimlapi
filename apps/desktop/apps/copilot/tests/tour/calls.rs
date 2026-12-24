//! Calls of the agent: when it may, how one looks when it comes, and one that is held.

use crate::{
    looks,
    support::{answers, call, finds, go, script, stamp, start, tool, until},
};
use ows_ui::{
    Language,
    tour::Tour,
    voice::{Mute, pretended::Pretended, speaks, use_sound},
};
use serde_json::{Value, json};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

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
    forbid();
}

/// The agent may not call any more: no other tour is to be called.
fn forbid() {
    let version = talk()["calling"]["version"].clone();
    let never = json!({ "expectedVersion": version, "enabled": false, "onProposal": false });
    call("copilot.agent.call.configure", never);
}

/// Answers a call and talks: what the person says is asked, and what the agent answers is heard, or stopped.
fn holds(look: &str, language: Language) {
    let Some(mut tour) = start("agent-call", look, language) else {
        return;
    };
    let sends = json!({ "use": "copilot.voice", "ending": "send", "silenceSeconds": 0 });
    call("models.voice.set", sends);
    let state = || talk()["invitation"]["state"].as_str().map(str::to_owned);
    let hums = Arc::new(AtomicBool::new(false));
    let person = Pretended::that_hums_while(hums.clone()).slowly(6);
    tour.update(|_, cx| use_sound(Arc::new(person), cx));
    // They say something, and wait.
    let says = |tour: &mut Tour| {
        tour.wait("call-listens");
        hums.store(true, Ordering::Relaxed);
        tour.pass(Duration::from_millis(1200));
        hums.store(false, Ordering::Relaxed);
    };
    let mark = stamp();
    let first = format!("The offer waits for you, says {mark}.");
    let second = format!("Nothing else waits, says {mark}.");
    let question = format!("What is open? {mark}");
    let third = format!("One offer is open, says {mark}.");
    // What was heard is the same every time: the stand-in for the model hears one sentence.
    script(json!([
        { "promptIncludes": "A short meeting.", "text": first },
        { "promptIncludes": "A short meeting.", "text": second },
        { "promptIncludes": question, "text": third },
    ]));
    go(&mut tour, "agent/talk");
    tour.wait("call-settings");
    soon();
    tour.wait("answer-agent");
    tour.pass(SOON);
    tour.shot("rings");
    tour.click("answer-agent");
    // It says why it calls. Then it listens.
    tour.wait("call-speaks");
    tour.shot("speaks");
    assert_eq!(state().as_deref(), Some("accepted"));
    says(&mut tour);
    tour.shot("listens");
    let answered = |text: &str| {
        let kept = call("copilot.session.read", json!({ "id": talk()["session"] }));
        let turns = kept["turns"].as_array().cloned().unwrap_or_default();
        turns.iter().any(|turn| turn["answer"] == *text)
    };
    tour.wait("call-speaks");
    // They have heard enough of it, and say something else.
    tour.click("call-interrupt");
    tour.wait_gone("call-speaks");
    assert!(answered(&first));
    says(&mut tour);
    // Who wants to be private closes the microphone. That ends the speaking too.
    tour.wait("call-speaks");
    tour.shot("answers");
    tour.click("call-mute");
    tour.wait("call-muted");
    assert!(!tour.update(|_, cx| speaks(cx)));
    assert!(answered(&second));
    tour.shot("muted");
    // What is written meanwhile is answered aloud as well.
    tour.click("field");
    tour.write(&question);
    tour.keys("enter");
    tour.wait("call-speaks");
    // Who hangs up hears no more of it.
    tour.click("decline-agent");
    tour.wait_gone("agent-rings");
    assert!(!tour.update(|_, cx| speaks(cx)));
    assert!(answered(&third));
    tour.until("the end of the call", |_| {
        (state().as_deref() == Some("ended")).then_some(())
    });
    forbid();
}

/// What does not go straight on in a call: one that is still open when the client starts, no microphone, one that goes
/// away, and a decision.
fn goes_wrong(look: &str, language: Language) {
    let Some(mut tour) = start("agent-call-again", look, language) else {
        return;
    };
    let deaf = Pretended::without(Mute::Denied);
    tour.update(|_, cx| use_sound(Arc::new(deaf), cx));
    go(&mut tour, "agent/talk");
    tour.wait("call-settings");
    soon();
    tour.wait("answer-agent");
    let id = talk()["invitation"]["id"].clone();
    let taken = json!({ "id": id, "decision": "accept" });
    call("copilot.agent.call.respond", taken);
    tour.wait("call-chat");
    tour.pass(SOON);
    tour.shot("still-open");
    tour.click("answer-agent");
    tour.wait("call-problem");
    tour.wait("call-muted");
    tour.shot("no-microphone");
    // Once the system allows it, the person goes on from there. The microphone goes away while they speak.
    let goes = Pretended::that_goes(Duration::from_secs(4));
    tour.update(|_, cx| use_sound(Arc::new(goes), cx));
    tour.click("call-mute");
    tour.wait_gone("call-problem");
    tour.wait("call-problem");
    tour.shot("interrupted");

    // What the agent may not do by itself waits for the person, in the chat beside. Then the call goes on.
    let mark = stamp();
    let made = call(
        "todos.list.create",
        json!({ "title": format!("Old errands {mark}") }),
    );
    let done = format!("The list stays, says {mark}.");
    answers(
        &mark,
        [
            finds("delete a to-do list"),
            tool("todos_list_delete", json!({ "list": made["id"] })),
            json!({ "text": done }),
        ],
    );
    tour.click("field");
    tour.write(&format!("Delete my old errands {mark}"));
    tour.keys("enter");
    tour.wait("call-approval");
    tour.wait("deny");
    tour.shot("decides");
    tour.click("deny");
    tour.wait("call-speaks");
    tour.wait_gone("call-approval");
    call("todos.list.delete", json!({ "list": made["id"] }));
    tour.click("decline-agent");
    tour.wait_gone("agent-rings");
    forbid();
}

/// A workspace without a model that speaks: the call is answered in the browser, which has a voice of its own.
fn elsewhere(look: &str, language: Language) {
    let Some(mut tour) = start("agent-call-elsewhere", look, language) else {
        return;
    };
    let speaks = |on: bool| {
        let uses = call("models.use.list", json!({}));
        let mut uses = uses["uses"].as_array().expect("the uses").iter();
        let speech = uses.find(|one| one["id"] == "copilot.speech").unwrap();
        let input =
            json!({ "use": "copilot.speech", "expectedVersion": speech["version"], "enabled": on });
        call("models.use.update", input);
    };
    speaks(false);
    go(&mut tour, "agent/talk");
    tour.wait("call-settings");
    soon();
    tour.wait("answer-agent");
    tour.pass(SOON);
    tour.shot("rings");
    tour.opened();
    tour.click("answer-agent");
    let opened = tour.opened();
    assert!(
        opened
            .iter()
            .any(|address| address.ends_with("#/chat/agent"))
    );
    assert_eq!(
        talk()["invitation"]["state"],
        "ringing",
        "it is answered there"
    );
    tour.click("decline-agent");
    tour.wait_gone("agent-rings");
    speaks(true);
    forbid();
}

looks! {
    agent_calls: rings;
    agent_call_elsewhere: elsewhere;
    agent_call: holds;
    agent_call_again: goes_wrong;
}
