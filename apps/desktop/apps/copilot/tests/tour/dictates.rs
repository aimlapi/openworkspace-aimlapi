//! Questions that are spoken: words for the place of the cursor, a question that goes at once, and words that are tidied
//! first. The microphone is a pretended one, and the stand-in for the model hears the same sentence every time.

use crate::{
    looks,
    support::{answers, call, go, stamp, start, until},
};
use ows_ui::{Language, tour::Tour};
use serde_json::{Value, json};
use std::time::Duration;

const SOON: Duration = Duration::from_millis(500);
const HEARD: &str = "A short meeting.";

/// What finishing does: `send` or `review`.
fn ends_with(ending: &str) {
    let input = json!({ "use": "copilot.voice", "ending": ending, "silenceSeconds": 0 });
    call("models.voice.set", input);
}
/// How the question with this mark was put, once it was answered.
fn asked(mark: &str) -> Option<Value> {
    let sessions = call("copilot.session.list", json!({}));
    let list = sessions.as_array().cloned();
    let list = list.or_else(|| sessions["sessions"].as_array().cloned())?;
    let session = list.first()?["id"].clone();
    let read = call("copilot.session.read", json!({ "id": session }));
    let turns = read["turns"].as_array()?;
    let run = turns.iter().find(|run| {
        let prompt = run["prompt"].as_str();
        run["state"] == "done" && prompt.is_some_and(|prompt| prompt.contains(mark))
    });
    run.cloned()
}
fn speaks(tour: &mut Tour) {
    tour.click("dictate");
    tour.wait("dictate-stop");
    tour.pass(Duration::from_millis(1200));
}
fn begins(tour: &mut Tour, words: &str) {
    tour.click("new");
    tour.wait("welcome");
    tour.wait("dictate");
    tour.click("field");
    tour.write(words);
}

fn dictates(look: &str, language: Language) {
    ends_with("review");
    let Some(mut tour) = start("copilot-dictates", look, language) else {
        return;
    };
    go(&mut tour, "copilot");
    tour.wait("new");

    // The words come behind what was written, and wait to be looked at. The question counts as spoken.
    let mark = stamp();
    answers(&mark, [json!({ "text": "It takes half an hour." })]);
    begins(&mut tour, &format!("How long is this, {mark}:"));
    speaks(&mut tour);
    tour.shot("speaks");
    tour.click("dictate-stop");
    tour.wait("send");
    tour.pass(SOON);
    tour.shot("waits");
    assert!(asked(&mark).is_none(), "nothing goes by itself");
    tour.keys("enter");
    tour.wait("copy-answer");
    let run = asked(&mark).expect("the question was asked");
    let whole = format!("How long is this, {mark}: {HEARD}");
    assert_eq!(run["prompt"], whole.as_str());
    assert_eq!(run["input"], "voice");

    // What was said can be forgotten, and what was written stays.
    let mark = stamp();
    answers(&mark, [json!({ "text": "It is short." })]);
    begins(&mut tour, &format!("Summarize this, {mark}:"));
    speaks(&mut tour);
    tour.keys("escape");
    tour.wait_gone("dictate-stop");
    // Said again, and sent at once.
    speaks(&mut tour);
    tour.click("dictate-send");
    tour.wait("copy-answer");
    let run = asked(&mark).expect("the question was asked");
    let whole = format!("Summarize this, {mark}: {HEARD}");
    assert_eq!(run["prompt"], whole.as_str());
    ends_with("send");
}

/// Has the workspace tidy what is said to Copilot, or not.
fn tidy(uses: &[&str]) {
    let settings = call("admin.setting.list", json!({ "scope": "organization" }));
    let key = "models.voice.tidy";
    let mut settings = settings.as_array().into_iter().flatten();
    let set = settings.find(|setting| setting["key"] == key);
    let version = set.and_then(|set| set["own"]["version"].as_i64());
    let input = json!({ "key": key, "value": uses, "expectedVersion": version.unwrap_or(0) });
    call("admin.setting.change", input);
}

fn tidies(look: &str, language: Language) {
    tidy(&["copilot.voice"]);
    let voice = || call("models.voice.get", json!({ "use": "copilot.voice" }));
    if voice()["tidy"] != true {
        // It needs a fast model, and the feature that tidies.
        return eprintln!("skipped: the workspace does not tidy what is said");
    }
    let Some(mut tour) = start("copilot-tidies", look, language) else {
        return;
    };
    let tidied = || {
        let model = crate::support::model().expect("a model stand-in");
        let answer = json!({ "promptIncludes": HEARD, "text": "Short meeting." });
        let script = json!({ "model": "gpt-4.1-mini", "responses": [answer] });
        let sent = ureq::post(format!("{model}/stub/script")).send_json(script);
        sent.expect("the stand-in takes its script");
    };
    go(&mut tour, "copilot");
    tour.wait("new");
    let mark = stamp();
    answers(&mark, [json!({ "text": "It is short." })]);
    begins(&mut tour, &format!("Summarize this, {mark}:"));
    // Even who sends at once sees first what was made of their words.
    tidied();
    speaks(&mut tour);
    tour.click("dictate-send");
    tour.wait("tidied");
    tour.pass(SOON);
    tour.shot("tidied");
    assert!(asked(&mark).is_none(), "nothing goes by itself");
    tour.click("as-said");
    tour.wait_gone("tidied");
    tour.shot("as-said");
    tour.keys("cmd-a");
    tour.write(&format!("Summarize this, {mark}:"));
    tidied();
    speaks(&mut tour);
    tour.click("dictate-send");
    tour.wait("tidied");
    tour.keys("enter");
    tour.wait_gone("tidied");
    tour.wait("copy-answer");
    until("the question was asked", || asked(&mark).is_some());
    let whole = format!("Summarize this, {mark}: Short meeting.");
    assert_eq!(asked(&mark).unwrap()["prompt"], whole.as_str());
    tidy(&[]);
}

looks! {
    copilot_dictates: dictates;
    copilot_tidies: tidies;
}
