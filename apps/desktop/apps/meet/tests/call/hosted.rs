//! A meeting an agent hosts for its person: from the lobby to its end, with the panels in which it is told, asked and
//! read about. What it does is what the stand-in model says it does.

use super::{
    activities::{bring, fill, panel},
    *,
};
use ows_ui::Words;

/// The next hour, and how long the meeting is.
fn soon() -> (u64, u64) {
    let now = std::time::SystemTime::now();
    let now = now.duration_since(std::time::UNIX_EPOCH).unwrap();
    let start = now.as_millis() as u64 + 600_000;
    (start, start + 3_600_000)
}

/// A meeting that is held each week, with an agenda.
fn weekly(ada: &Api, title: &str) -> (String, String) {
    let (start, end) = soon();
    let input = json!({
        "title": title,
        "access": "open",
        "start": start,
        "end": end,
        "timeZone": "Europe/London",
        "recurrence": "FREQ=WEEKLY",
    });
    let made = ada.call_value("meet.meeting.create", &input).unwrap();
    let text = |name: &str| made["meeting"][name].as_str().unwrap().to_owned();
    let id = text("id");
    let agenda = json!({
        "meeting": id,
        "goal": "Agree on the launch week",
        "items": [
            { "title": "Launch date", "minutes": 10 },
            { "title": "Open questions", "minutes": 5 },
        ],
    });
    ada.call_value("meet.agenda.update", &agenda).unwrap();
    (text("code"), text("link"))
}

/// Waits until the workspace has what a press asked for.
fn until(tour: &mut Tour, what: &str, api: &Api, input: Value, holds: impl Fn(&Value) -> bool) {
    let api = api.clone();
    tour.until(what, |_| {
        let agent = api.call_value("meet.agent.get", &input).ok()?;
        holds(&agent).then_some(())
    });
}

fn hosted(look: &str, language: Language) {
    let Some(place) = Workspace::known().filter(|_| stand_in::known()) else {
        return;
    };
    let ada = place.api("ada");
    let (code, link) = weekly(&ada, "Launch week");
    let mut tour = place.tour("hosted", look, language, SIZE);
    enter(&mut tour, &link);

    // Before the call: let my agent host, think better of it, and let it after all.
    tour.wait("appoint");
    tour.shot("lobby-offer");
    tour.click("appoint");
    tour.wait("stop-agent");
    tour.shot("lobby-appointed");
    tour.click("stop-agent");
    tour.click("appoint");
    tour.wait("stop-agent");
    tour.click("join");
    let grace = Other::joins(place.api("grace"), &code, &[Control::Camera], false);
    tour.wait(&format!("seen {}", grace.participant));
    tour.wait("agent-hosts");
    tour.pass(Duration::from_millis(900));
    tour.shot("call");

    // What a host sets of it.
    let call = json!({ "call": grace.id });
    let settings = |name: &'static str, to: Value| {
        move |agent: &Value| agent["settings"][name] == to || agent["delegation"][name] == to
    };
    panel(&mut tour, "host");
    bring(&mut tour, "agent-hears");
    tour.shot("host");
    tour.click("hold-agent");
    tour.wait("resume-agent");
    tour.pass(Duration::from_millis(400));
    tour.shot("held");
    tour.click("resume-agent");
    tour.wait("hold-agent");
    tour.click("agent-hears");
    tour.wait("close-panel");
    let hears = |agent: &Value| {
        let ears = agent["listening"].as_array();
        ears.is_some_and(|ears| !ears.is_empty())
    };
    until(&mut tour, "it listens", &ada, call.clone(), hears);
    tour.click("agent-notes");
    let notes = settings("notes", true.into());
    until(&mut tour, "it takes notes", &ada, call.clone(), notes);
    tour.wait("agent-hears notes");
    tour.pass(Duration::from_millis(400));
    tour.shot("hears");
    bring(&mut tour, "agent-way");
    tour.click("agent-way");
    bring(&mut tour, "agent-instructions");
    fill(
        &mut tour,
        "agent-instructions",
        "Keep to the time of each item.",
    );
    bring(&mut tour, "save-way");
    tour.click("save-way");
    let told = settings("instructions", "Keep to the time of each item.".into());
    until(
        &mut tour,
        "it is told how to host",
        &ada,
        call.clone(),
        told,
    );
    tour.pass(Duration::from_millis(500));
    tour.shot("way");
    tour.click("agent-way");
    bring(&mut tour, "agent-may-lock");
    tour.click("agent-may-lock");
    tour.pass(Duration::from_millis(300));
    tour.shot("may-choice");
    let never = tour.update(|_, cx| cx.text("meet.hosting.perm.never"));
    tour.click(&format!("choose {never}"));
    let never = |agent: &Value| {
        let never = agent["delegation"]["never"].as_array();
        never.is_some_and(|never| never.contains(&"rtc.call.update".into()))
    };
    until(&mut tour, "it never locks", &ada, call.clone(), never);
    bring(&mut tour, "agent-tracks");
    tour.click("agent-tracks");
    let tracks = settings("attendance", true.into());
    until(
        &mut tour,
        "it notes who is there",
        &ada,
        call.clone(),
        tracks,
    );
    tour.shot("may");

    // What it remembers from one week to the next.
    bring(&mut tour, "memory");
    fill(&mut tour, "memory", "Grace prefers the mornings.");
    bring(&mut tour, "keep-memory");
    tour.click("keep-memory");
    tour.wait("change Grace prefers the mornings.");
    tour.pass(Duration::from_millis(400));
    tour.shot("memory");
    tour.click("forget Grace prefers the mornings.");
    tour.wait_gone("change Grace prefers the mornings.");

    // Its person tells it what to do, and it does it.
    panel(&mut tour, "agenda");
    let opens = json!({ "call": grace.id, "action": "open" });
    stand_in::answers(json!([
        { "toolCalls": [{ "name": "meet_agenda_advance", "arguments": opens }] },
        { "text": "The agenda is open." },
    ]));
    fill(&mut tour, "instruction", "Open the agenda.");
    tour.shot("instruct");
    tour.click("instruct");
    tour.wait("agenda-now");
    tour.pass(Duration::from_millis(600));
    tour.shot("agenda");
    // Ending the call is not its to do without being told so.
    stand_in::answers(json!([
        { "toolCalls": [{ "name": "rtc_call_end", "arguments": call }] },
        { "text": "I asked." },
    ]));
    fill(&mut tour, "instruction", "We are done.");
    tour.keys("enter");
    tour.wait("agent-asks");
    tour.shot("asks");
    tour.click("agent-may-not");
    tour.wait_gone("agent-asks");

    // What it looks up, for everyone and for one, and what an answer rests on.
    let said = json!({ "call": grace.id, "text": "The numbats come on Monday." });
    grace.asks("meet.message.post", said);
    panel(&mut tour, "sources");
    // The notices about what the agent did lie over the question until they go by themselves.
    tour.pass(Duration::from_secs(6));
    let known = json!({ "status": "answered", "answer": "On Monday.", "used": [1] });
    stand_in::answers(json!([{ "text": known.to_string() }]));
    let when = "When do the numbats come?";
    fill(&mut tour, "the-question", when);
    tour.click("ask-agent");
    tour.wait(&format!("answer {when}"));
    let unknown = json!({ "status": "unknown", "answer": "", "used": [] }).to_string();
    stand_in::answers(json!([{ "text": unknown }]));
    // No file has these words. Of one that has, but that not everyone here may read, the agent says only that it cannot
    // answer.
    fill(&mut tour, "the-question", "Quokkas or numbats?");
    tour.click("ask-agent");
    tour.wait("note-for-minutes");
    tour.click("note-for-minutes");
    tour.wait_gone("note-for-minutes");
    tour.click("to-me");
    tour.wait("own-agent");
    stand_in::answers(json!([{ "text": unknown }]));
    fill(&mut tour, "the-question", "Numbats or quokkas?");
    tour.click("ask-agent");
    tour.pass(Duration::from_millis(1500));
    tour.shot("sources");
    let read = ada
        .call_value(
            "meet.sources.list",
            &json!({ "call": grace.id, "includePrivate": true }),
        )
        .unwrap();
    assert_eq!(read["openQuestions"].as_array().unwrap().len(), 1, "{read}");
    assert_eq!(
        read["privateAnswers"].as_array().unwrap().len(),
        1,
        "{read}"
    );

    // The assistant beside the call answers its reader alone, or everyone.
    panel(&mut tour, "assistant");
    tour.shot("assistant");
    tour.click("assist summary");
    tour.wait("reply summary");
    tour.click("to-everyone");
    fill(&mut tour, "the-question", "What did we settle?");
    tour.click("ask-assistant");
    tour.wait("reply ask");
    tour.pass(Duration::from_millis(500));
    tour.shot("assistant-replies");

    // It leaves, and is let in again from here.
    panel(&mut tour, "host");
    bring(&mut tour, "stop-agent");
    tour.click("stop-agent");
    tour.wait("appoint-agent");
    tour.pass(Duration::from_millis(400));
    tour.shot("offer");
    tour.click("appoint-agent");
    tour.wait("hold-agent");
    let there = |agent: &Value| agent["participant"].is_object();
    until(&mut tour, "it is there again", &ada, call, there);
    end_for_all(&mut tour);
    tour.wait("over meet.ended.ended");
    tour.wait(&format!("answer {when}"));
    tour.shot("ended");
}

#[test]
#[ignore = "needs a workspace with a media service and stand-in models"]
fn hosted_in_the_light() {
    hosted("google:light", Language::Chinese);
}
#[test]
#[ignore = "needs a workspace with a media service and stand-in models"]
fn hosted_in_the_dark() {
    hosted("slack:dark", Language::English);
}

/// Somebody who cannot come sends their agent, and a host lets it speak.
#[test]
#[ignore = "needs a workspace with a media service and stand-in models"]
fn an_agent_in_place() {
    let Some(place) = Workspace::known().filter(|_| stand_in::known()) else {
        return;
    };
    let (ada, grace) = (place.api("ada"), place.api("grace"));
    let session: Value = grace.get("/workspace-api/session").unwrap();
    let invited = json!([session["principal"]["user"]["id"]]);
    let input = json!({ "title": "Lease review", "invitees": invited });
    let made = ada.call_value("meet.meeting.create", &input).unwrap();
    let text = |name: &str| made["meeting"][name].as_str().unwrap().to_owned();
    let sends = json!({
        "meeting": text("id"),
        "enabled": true,
        "update": "The lease is signed, and the keys come on Monday.",
    });
    grace.call_value("meet.attendee.agent.set", &sends).unwrap();
    let agent = grace.call_value("copilot.agent.get", &json!({})).unwrap();
    let own = agent["name"].as_str().unwrap().to_owned();
    let owner = &session["principal"]["user"]["name"];
    let owner = owner.as_str().unwrap().to_owned();

    let mut tour = place.tour("in-place", "slack:light", Language::Chinese, SIZE);
    let names = [("name", (&own).into()), ("owner", (&owner).into())];
    let agent = tour.update(|_, cx| cx.text_with("meet.agent.of", &names));
    enter(&mut tour, &text("link"));
    tour.wait("appoint");
    tour.shot("lobby");
    tour.click("join");
    panel(&mut tour, "people");
    tour.wait(&format!("person {agent}"));
    tour.click(&format!("actions {agent}"));
    tour.pass(Duration::from_millis(300));
    tour.shot("actions");
    tour.click("act giveFloor");
    tour.pass(Duration::from_millis(1200));
    tour.click(&format!("actions {agent}"));
    tour.wait("act releaseFloor");
    tour.shot("speaks");
    tour.click("act releaseFloor");
    tour.pass(Duration::from_millis(600));
    end_for_all(&mut tour);
    tour.wait("over meet.ended.ended");
}
