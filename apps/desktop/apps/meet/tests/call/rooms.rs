//! The breakout rooms of a meeting: made, opened and closed by its host, who speaks to all of them and comes when
//! somebody asks, and gone into by whoever belongs to one, who comes back to the meeting when they close.

use super::{
    activities::{bring, fill, panel},
    *,
};

fn rooms(api: &Api, call: &str) -> Value {
    let read = api.call_value("meet.breakout.get", &json!({ "call": call }));
    read.unwrap()["breakout"].take()
}

/// Whether a device of this person is in the call, by what somebody else in it is told.
fn is_there(api: &Api, call: &str, name: &str) -> bool {
    let read = api
        .call_value("rtc.call.get", &json!({ "call": call }))
        .unwrap();
    let mut people = read["participants"].as_array().unwrap().iter();
    people.any(|it| {
        let mut devices = it["endpoints"].as_array().unwrap().iter();
        it["user"]["name"] == name
            && it["admission"] == "admitted"
            && devices.any(|device| device["state"] == "connected")
    })
}

/// Ada has the meeting, and Grace and Hedy are in it.
fn hosts(look: &str, language: Language) {
    let Some(place) = Workspace::known() else {
        return;
    };
    let (code, link) = meeting(&place.api("ada"), "Ideas for the fair", "open");
    let grace = Other::joins(place.api("grace"), &code, &[Control::Camera], false);
    let hedy = Other::joins(place.api("hedy"), &code, &[Control::Camera], false);
    let mut tour = place.tour("rooms", look, language, SIZE);
    enter(&mut tour, &link);
    tour.click("camera");
    tour.wait("seen myself");
    tour.click("join");
    tour.wait(&format!("seen {}", grace.participant));
    panel(&mut tour, "activities");
    tour.click("tab breakout");
    tour.wait("make-rooms");
    tour.shot("none");
    // There are at most 240 minutes, and at least one.
    tour.click("room-minutes");
    tour.keys("cmd-a");
    tour.write("999");
    tour.click("room-count");
    tour.pass(Duration::from_millis(300));
    tour.shot("numbers");
    tour.click("room-minutes");
    tour.keys("cmd-a");
    tour.write("4");
    tour.click("make-rooms");
    tour.wait("open-rooms");
    tour.pass(Duration::from_millis(400));
    tour.shot("made");
    let main = grace.id.clone();
    assert_eq!(rooms(&grace.api, &main)["state"], "draft");
    tour.click("open-rooms");
    tour.wait("rooms");
    tour.wait("close-rooms");
    let now = rooms(&grace.api, &main);
    assert_eq!(now["state"], "open");
    assert!(
        (200..=240).contains(&now["remainingSeconds"].as_i64().unwrap()),
        "{now}"
    );
    tour.shot("open");

    // Grace is in hers, and asks for the host.
    let own = &now["myRoom"];
    let own = now["rooms"]
        .as_array()
        .unwrap()
        .iter()
        .find(|it| it["id"] == *own);
    let own = own.expect("Grace belongs to a room");
    let apart = own["callId"].as_str().unwrap();
    let there = Other::enters(place.api("grace"), apart, &[Control::Camera]);
    let input = json!({ "call": main, "room": own["id"], "message": "Which hall is it?" });
    grace.asks("meet.breakout.help", input);
    tour.wait("help-wanted");
    fill(&mut tour, "to-every-room", "Ten minutes more");
    tour.click("tell-rooms");
    tour.wait("said-to-rooms");
    tour.pass(Duration::from_millis(400));
    tour.shot("help");
    let said = rooms(&grace.api, &main);
    assert_eq!(said["broadcasts"][0]["text"], "Ten minutes more", "{said}");

    // Ada goes there, with her camera as it was, and keeps her place in the meeting: longer than the server would
    // wait for a device that is gone.
    tour.click("go-help");
    tour.wait("back-to-meeting");
    tour.wait(&format!("seen {}", there.participant));
    there.sees(Source::Camera, "Ada is seen in the room");
    tour.pass(Duration::from_millis(900));
    tour.shot("in-room");
    assert!(is_there(&there.api, apart, "Ada Lovelace"));
    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(40) {
        tour.pass(Duration::from_millis(500));
    }
    assert!(tour.sees(&format!("seen {}", there.participant)));
    assert!(
        is_there(&hedy.api, &main, "Ada Lovelace"),
        "Ada lost her place"
    );

    tour.click("back-to-meeting");
    tour.wait_gone("back-to-meeting");
    tour.wait(&format!("seen {}", hedy.participant));
    hedy.sees(Source::Camera, "Ada is seen in the meeting again");
    let gone = || !is_there(&there.api, apart, "Ada Lovelace");
    there.until("Ada left the room", |_| gone());

    // They are told to come to an end, and then it is over at once.
    panel(&mut tour, "activities");
    tour.wait("close-soon");
    tour.click("close-soon");
    tour.until("the countdown", |_| {
        rooms(&hedy.api, &main)["inCountdown"]
            .as_bool()
            .filter(|it| *it)
    });
    tour.pass(Duration::from_millis(900));
    tour.shot("countdown");
    bring(&mut tour, "close-rooms");
    tour.click("close-rooms");
    tour.wait_gone("rooms");
    assert_eq!(rooms(&hedy.api, &main)["state"], "closed");
    tour.shot("closed");
    drop(there);
    end_for_all(&mut tour);
    tour.wait("over meet.ended.ended");
}

#[test]
#[ignore = "needs a workspace with a media service"]
fn a_host_has_rooms() {
    hosts("slack:dark", Language::English);
}
#[test]
#[ignore = "needs a workspace with a media service"]
fn a_host_has_rooms_in_the_light() {
    hosts("google:light", Language::Chinese);
}

/// Grace has the meeting, and Ada goes where she belongs.
fn belongs(look: &str, language: Language) {
    let Some(place) = Workspace::known() else {
        return;
    };
    let (code, link) = meeting(&place.api("grace"), "Ideas for the fair", "open");
    let grace = Other::joins(place.api("grace"), &code, &[Control::Camera], false);
    let mut tour = place.tour("own-room", look, language, SIZE);
    enter(&mut tour, &link);
    tour.click("camera");
    tour.wait("seen myself");
    tour.click("join");
    tour.wait(&format!("seen {}", grace.participant));
    let main = grace.id.clone();
    grace.asks(
        "meet.breakout.create",
        json!({ "call": main, "count": 1, "shuffle": true }),
    );
    let opens = json!({ "call": main, "durationSeconds": 60, "countdownSeconds": 25 });
    grace.asks("meet.breakout.open", opens);
    tour.wait("go-into-room");
    tour.pass(Duration::from_millis(400));
    tour.shot("called");
    panel(&mut tour, "activities");
    let now = rooms(&grace.api, &main);
    let own = &now["rooms"][0];
    let name = own["name"].as_str().unwrap();
    tour.wait(&format!("ask {name}"));
    tour.shot("list");
    let there = Other::enters(
        place.api("grace"),
        own["callId"].as_str().unwrap(),
        &[Control::Camera],
    );
    tour.click(&format!("join {name}"));
    tour.wait("back-to-meeting");
    tour.wait(&format!("seen {}", there.participant));
    there.sees(Source::Camera, "Ada is seen in the room");
    tour.click("ask-for-help");
    tour.until("the host hears of it", |_| {
        let now = rooms(&grace.api, &main);
        now["rooms"][0]["help"]["by"]["name"]
            .as_str()
            .map(str::to_owned)
    });
    grace.asks(
        "meet.breakout.broadcast",
        json!({ "call": main, "text": "Come to an end" }),
    );
    tour.wait("said-to-rooms");
    tour.pass(Duration::from_millis(400));
    tour.shot("in-room");
    // Their time is over, and the meeting goes on with everybody in it.
    let began = Instant::now();
    while tour.sees("back-to-meeting") {
        assert!(
            began.elapsed() < Duration::from_secs(90),
            "the rooms stay open"
        );
        tour.pass(Duration::from_millis(500));
    }
    tour.wait(&format!("seen {}", grace.participant));
    grace.sees(Source::Camera, "Ada is seen in the meeting again");
    assert_eq!(rooms(&grace.api, &main)["state"], "closed");
    assert!(!tour.sees("problem"));
    tour.pass(Duration::from_millis(400));
    tour.shot("back");
    tour.click("leave");
    tour.wait("over meet.ended.left");
    grace.until("Ada left", |_| !is_there(&grace.api, &main, "Ada Lovelace"));
}

#[test]
#[ignore = "needs a workspace with a media service"]
fn a_room_of_ones_own() {
    belongs("google:light", Language::Chinese);
}
#[test]
#[ignore = "needs a workspace with a media service"]
fn a_room_of_ones_own_in_the_dark() {
    belongs("google:dark", Language::English);
}
