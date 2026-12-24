//! What is said in a meeting: captions in another language, their words spoken, and what somebody says to their own agent
//! alone. Who speaks and what is heard is said by the stand-ins.

use super::*;

/// Grace says this until it stands in the captions: the first words may come before anybody listens.
fn says(tour: &mut Tour, grace: &Other, text: &str, shown: &str) {
    stand_in::heard(text);
    let began = Instant::now();
    while !tour.sees(shown) {
        assert!(
            began.elapsed() < Duration::from_secs(30),
            "{shown} is not there"
        );
        stand_in::speaks(&grace.participant, 1200);
        tour.pass(Duration::from_millis(1500));
    }
}

fn translated(look: &str, language: Language) {
    let Some(place) = Workspace::known().filter(|_| stand_in::known()) else {
        return;
    };
    let (code, link) = meeting(&place.api("ada"), "Harbour walk", "open");
    let grace = Other::joins(
        place.api("grace"),
        &code,
        &[Control::Microphone, Control::Camera],
        false,
    );
    let mut tour = place.tour("captions", look, language, SIZE);
    enter(&mut tour, &link);
    tour.click("join");
    tour.wait(&format!("seen {}", grace.participant));
    tour.click("choose-language");
    tour.wait("languages");
    tour.pass(Duration::from_millis(600));
    tour.shot("languages");
    tour.click("caption-language");
    tour.pass(Duration::from_millis(300));
    tour.shot("language-choice");
    tour.click("choose \u{4e2d}\u{6587}\u{ff08}\u{7b80}\u{4f53}\u{ff09}");
    tour.pass(Duration::from_millis(900));
    tour.click("interpretation off");
    tour.wait("interpretation on");
    tour.shot("languages-chosen");
    tour.click("close-languages");
    tour.wait("interpreted");
    if !tour.sees("captions on") {
        tour.click("captions off");
    }
    says(
        &mut tour,
        &grace,
        "The harbour is quiet in the morning.",
        "caption-original",
    );
    tour.wait("caption-language-now");
    tour.click("caption-original");
    tour.pass(Duration::from_millis(400));
    tour.shot("translated");
    end_for_all(&mut tour);
    tour.wait("over meet.ended.ended");
}

#[test]
#[ignore = "needs a workspace with a media service and stand-in models"]
fn translated_in_the_light() {
    translated("google:light", Language::Chinese);
}
#[test]
#[ignore = "needs a workspace with a media service and stand-in models"]
fn translated_in_the_dark() {
    translated("slack:dark", Language::English);
}

/// The person's own agent hears them alone, and only what begins with its name is asked of it.
fn private(look: &str, language: Language) {
    let Some(place) = Workspace::known().filter(|_| stand_in::known()) else {
        return;
    };
    let ada = place.api("ada");
    let agent = ada.call_value("copilot.agent.get", &json!({})).unwrap();
    let name = agent["name"].as_str().unwrap().to_owned();
    let (code, link) = meeting(&ada, "Garden plans", "open");
    let grace = Other::joins(place.api("grace"), &code, &[Control::Camera], false);
    let mut tour = place.tour("private", look, language, SIZE);
    enter(&mut tour, &link);
    tour.click("join");
    tour.wait(&format!("seen {}", grace.participant));
    // Without a microphone there is nothing to hear.
    panel_of(&mut tour, "private-agent");
    tour.wait("private agent");
    tour.pass(Duration::from_millis(300));
    tour.shot("no-microphone");
    tour.click("close-private");
    tour.click("microphone off");
    tour.wait("microphone on");
    panel_of(&mut tour, "private-agent");
    tour.wait("private agent");
    tour.shot("card");
    stand_in::answers(json!([{ "text": "Three beds are still free by the south wall." }]));
    stand_in::heard(&format!("Hey {name}, which beds are free?"));
    tour.click("private listens");
    tour.wait("private agent does");
    tour.pass(Duration::from_millis(400));
    tour.shot("listens");
    tour.click("private-answer");
    tour.wait("private reply");
    // Nothing more is asked while the answer is read.
    stand_in::heard("Let us go on.");
    tour.pass(Duration::from_millis(900));
    tour.shot("reply");
    let read = grace
        .api
        .call_value("meet.message.list", &json!({ "call": grace.id }))
        .unwrap();
    assert_eq!(read["messages"], json!([]), "nobody else hears of it");
    panel_of(&mut tour, "private-agent");
    tour.wait("private agent");
    tour.click("private stops");
    // What it answered stays to be read again.
    tour.wait_gone("private-stop");
    tour.wait("private reply");
    panel_of(&mut tour, "private-agent");
    tour.opened();
    tour.click("private-search");
    // Copilot is not part of this walk. Its page is told which call it is asked from, and the call goes on.
    let wanted = format!("copilot/search?call={}", grace.id);
    tour.pass(Duration::from_millis(400));
    let opened = tour.opened();
    assert!(opened.iter().any(|it| it.contains(&wanted)), "{opened:?}");
    assert!(tour.sees("leave"));
    end_for_all(&mut tour);
    tour.wait("over meet.ended.ended");
}

/// Asking one's own agent for a lecture about a file opens the list of files with what was said, and nothing is
/// presented before the person says so.
#[test]
#[ignore = "needs a workspace with a media service and stand-in models"]
fn a_wished_file() {
    let Some(place) = Workspace::known().filter(|_| stand_in::known()) else {
        return;
    };
    let ada = place.api("ada");
    let agent = ada.call_value("copilot.agent.get", &json!({})).unwrap();
    let agent = agent["name"].as_str().unwrap().to_owned();
    let deck = json!({ "kind": "slide", "name": "Winter opening hours" });
    let deck = ada.call_value("office.document.create", &deck).unwrap();
    let (code, link) = meeting(&ada, "Opening hours", "open");
    let grace = Other::joins(place.api("grace"), &code, &[Control::Camera], false);
    let mut tour = place.tour("wished", "slack:light", Language::Chinese, SIZE);
    enter(&mut tour, &link);
    tour.click("join");
    tour.wait(&format!("seen {}", grace.participant));
    tour.click("microphone off");
    tour.wait("microphone on");
    panel_of(&mut tour, "private-agent");
    stand_in::heard(&format!(
        "Hey {agent}, open Winter opening hours and start the lecture."
    ));
    tour.click("private listens");
    tour.wait("find-file");
    tour.wait("file Winter opening hours");
    stand_in::heard("Let us go on.");
    tour.pass(Duration::from_millis(600));
    tour.shot("asked");
    tour.keys("escape");
    tour.wait_gone("find-file");
    let read = ada
        .call_value("meet.present.get", &json!({ "call": grace.id }))
        .unwrap();
    assert!(read["presentation"].is_null(), "{read}");
    ada.call_value("drive.file.trash", &json!({ "id": deck["id"] }))
        .unwrap();
    end_for_all(&mut tour);
    tour.wait("over meet.ended.ended");
}

/// A line of the menu of all that has no place on the bar.
fn panel_of(tour: &mut Tour, name: &str) {
    tour.click("more");
    tour.pass(Duration::from_millis(300));
    tour.click(&format!("more {name}"));
}

#[test]
#[ignore = "needs a workspace with a media service and stand-in models"]
fn private_in_the_light() {
    private("google:light", Language::Chinese);
}
#[test]
#[ignore = "needs a workspace with a media service and stand-in models"]
fn private_in_the_dark() {
    private("slack:dark", Language::English);
}
