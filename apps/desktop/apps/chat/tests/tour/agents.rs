//! The agent of a space: appointed, asked to sum up and to find times for a meeting, and stopped again. A workspace
//! without agents for spaces has nothing to walk through here. The summary comes from a model; the walk tells the
//! stand-in at `OWS_TOUR_MODEL` what to answer.

use crate::{Sample, ask, open, script, tours};
use ows_ui::Language;
use serde_json::{Value, json};
use std::time::Duration;

tours!(agents);

fn agents(look: &str, language: Language, mark: &str) {
    let Some(sample) = Sample::new(mark) else {
        return;
    };
    let read = |capability: &str| {
        let input = json!({ "conversation": sample.room });
        ask(&sample.me, capability, input)
    };
    if read("chat.conversation.get")["may"]["appointAgent"]["allowed"] != true {
        eprintln!("this workspace has no agents for spaces");
        return;
    }
    let agent = || read("chat.agent.get")["agent"].clone();
    sample.say(&sample.other, "Morning, all");
    let mut tour = open("chat-agents", look, language).unwrap();
    let name = format!("room {}", sample.name);
    tour.wait(&name);
    tour.click(&name);
    tour.wait("message Morning, all");

    // A manager appoints their own agent.
    tour.click("room-title");
    tour.wait("room-agent");
    tour.click("room-agent");
    tour.wait("agent-choice 1");
    tour.pass(Duration::from_millis(400));
    tour.shot("offer");
    tour.click("agent-choice 1");
    for duty in ["answering", "summaries", "meetings", "housekeeping"] {
        tour.click(&format!("duty {duty}"));
    }
    tour.click("agent-rules");
    tour.wait("add-rule");
    tour.click("add-rule");
    tour.wait("agent-rule 1");
    tour.write("Keep the driveway free");
    tour.shot("rules");
    tour.click("save-agent");
    tour.until("the agent", |_| {
        let agent = agent();
        let ruled = agent["rules"][0] == "Keep the driveway free";
        let four = agent["duties"].as_array().map(Vec::len) == Some(4);
        (ruled && four).then_some(())
    });
    tour.wait("managed");
    tour.pass(Duration::from_millis(400));
    tour.shot("appointed");
    tour.click("managed");
    tour.until("the managed mode", |_| {
        (agent()["mode"] == "managed").then_some(())
    });

    // Its digest, for everyone and for oneself.
    tour.wait("managed");
    tour.scroll("managed", 2000.);
    tour.wait("digest-often");
    tour.click("digest-often");
    let daily = match language {
        Language::Chinese => "choose \u{6bcf}\u{65e5}",
        _ => "choose Daily",
    };
    tour.wait(daily);
    tour.click(daily);
    let digest = || read("chat.digest.get");
    tour.until("the digest", |_| {
        (digest()["frequency"] == "daily").then_some(())
    });
    tour.wait("digest-posted");
    tour.scroll("digest-posted", 800.);
    tour.wait("digest-mine");
    tour.click("digest-mine");
    tour.until("one's own digest", |_| {
        (digest()["subscribed"] == true).then_some(())
    });
    tour.shot("digest");
    tour.keys("escape");
    tour.wait_gone("managed");
    tour.wait("space-agent");

    // It stands among the members, apart from the people.
    tour.click("tool-members");
    tour.wait("about-agent");
    tour.pass(Duration::from_millis(400));
    tour.shot("member");

    // Every line about what happened is read in full, however little place there is.
    let about = json!({ "conversation": sample.room });
    let with = |more: Value| {
        let mut input = about.clone();
        let fields = more.as_object().cloned().unwrap();
        input.as_object_mut().unwrap().extend(fields);
        input
    };
    let long = "for everyone who loads the van on Sunday and drives it";
    let long = format!("{} {long}", sample.name);
    let back = || with(json!({ "people": [sample.grace], "history": { "mode": "all" } }));
    for (capability, input) in [
        ("chat.conversation.update", with(json!({ "name": long }))),
        ("chat.member.remove", with(json!({ "user": sample.grace }))),
        ("chat.member.add", back()),
        (
            "chat.conversation.history.set",
            with(json!({ "historyEnabled": false })),
        ),
        (
            "chat.conversation.history.set",
            with(json!({ "historyEnabled": true })),
        ),
    ] {
        ask(&sample.me, capability, input);
    }
    ask(&sample.other, "chat.conversation.leave", about.clone());
    for told in ["renamed", "removed", "history", "left"] {
        tour.wait(&format!("told {told}"));
    }
    tour.pass(Duration::from_millis(400));
    tour.shot("notices");
    tour.resize(860., 560.);
    tour.wait("panel");
    tour.click("close-panel");
    tour.wait_gone("panel");
    tour.pass(Duration::from_millis(300));
    tour.shot("notices-smallest");
    tour.resize(1280., 800.);
    tour.click("tool-members");
    tour.wait("about-agent");
    ask(&sample.me, "chat.member.add", back());
    let named = with(json!({ "name": sample.name }));
    ask(&sample.me, "chat.conversation.update", named);
    tour.click("close-panel");
    tour.wait_gone("panel");

    // What came while one was away, summed up where it begins.
    tour.click("go home");
    tour.wait_gone("room-title");
    let points = json!({ "points": [{ "text": "The van comes at nine.", "messages": [1, 2] }] });
    // As the summary asks it, so that the space's own agent, which reads the message too, does not take the answer.
    let asked = r#""text":"The van comes at nine"},{"number":2"#;
    script(
        "gpt-4.1",
        json!([{ "promptIncludes": asked, "text": points.to_string() }]),
    );
    sample.say(&sample.other, "The van comes at nine");
    sample.say(&sample.other, "Bring the long straps");
    tour.click(&name);
    tour.wait("catch-up");
    // It can be pressed once the server has said that it may be.
    tour.pass(Duration::from_millis(600));
    tour.click("catch-up");
    tour.wait("catch-up-card");
    tour.wait("catch-up-source 1 1");
    tour.shot("catch-up");
    tour.click("close-catch-up");
    tour.wait_gone("catch-up-card");

    // Times for a meeting.
    tour.click("add");
    tour.wait("add-times");
    tour.click("add-times");
    tour.wait("meeting-title");
    tour.pass(Duration::from_millis(400));
    tour.click("meeting-title");
    // Named after the conversation, by which it is cleared away with it: whoever has it is busy at that time.
    let plan = format!("Loading plan {}", sample.name);
    tour.write(&plan);
    tour.shot("arrange");
    tour.click("confirm");
    tour.wait_gone("meeting-title");
    let proposed = |message: &Value| message["meetingProposal"]["title"] == plan.as_str();
    let meeting = || {
        let found = read("chat.message.list");
        let messages = found["messages"].as_array().cloned().unwrap_or_default();
        let message = messages.into_iter().find(proposed)?;
        Some(message["meetingProposal"].clone())
    };
    let asked = tour.until("the times", |_| meeting());
    tour.pass(Duration::from_millis(600));
    tour.shot("times");

    // One is taken, and what becomes of the minutes is settled with it.
    tour.click("review-minutes");
    let access = format!("minutes-access {}", asked["id"].as_str().unwrap());
    tour.click(&access);
    let editor = format!("choose {}", language.text("chat.shared.editor"));
    tour.wait(&editor);
    tour.click(&editor);
    tour.pass(Duration::from_millis(400));
    tour.shot("minutes");
    tour.click("confirm-slot 0");
    let taken = tour.until("the meeting", |_| {
        meeting().filter(|meeting| meeting["state"] == "scheduled")
    });
    assert_eq!(taken["minutesShare"], "editor", "{taken}");
    // The server names the review only where one is wanted.
    assert_ne!(taken["reviewMinutesFirst"], true, "{taken}");
    tour.pass(Duration::from_millis(600));
    tour.shot("confirmed");

    // And it is stopped.
    tour.click("space-agent");
    tour.wait("stop-agent");
    tour.pass(Duration::from_millis(400));
    tour.click("stop-agent");
    tour.wait("confirm");
    tour.shot("stop");
    tour.click("confirm");
    tour.until("nobody", |_| agent().is_null().then_some(()));
    tour.wait_gone("space-agent");
}
