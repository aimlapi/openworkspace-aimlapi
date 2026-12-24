//! A call, walked through as a person, with a second one who is in the same program: everything between the two is
//! real, a workspace, its media service and the WebRTC library, and only their devices are made up.
//!
//! ```text
//! OWS_CALLS=http://127.0.0.1:3331 OWS_CALLS_COOKIES=<folder with ada.cookie and grace.cookie> \
//!   cargo test -p ows-meet --features library --test call -- --ignored --test-threads=1
//! ```

use other::{Other, meeting};
use ows_calls::{contract::Source, local::Control, session::Phase};
use ows_client::{Address, Api, Client, testing::Relay};
use ows_shell::testing::tour;
use ows_ui::{Language, Route, tour::Tour};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

#[path = "call/activities.rs"]
mod activities;
#[path = "call/browser.rs"]
mod browser;
#[path = "call/decides.rs"]
mod decides;
#[path = "call/hosted.rs"]
mod hosted;
#[path = "call/other.rs"]
mod other;
#[path = "call/panels.rs"]
mod panels;
#[path = "call/phone.rs"]
mod phone;
#[path = "call/rooms.rs"]
mod rooms;
#[path = "call/spoken.rs"]
mod spoken;
#[path = "call/stand_in.rs"]
mod stand_in;

const SIZE: (f32, f32) = (1280., 800.);

/// The workspace the calls are in, and a way to it that can be cut.
struct Workspace {
    to: String,
    relay: Relay,
}
impl Workspace {
    fn known() -> Option<Self> {
        let to = std::env::var("OWS_CALLS").ok()?;
        let relay = Relay::to(to.trim_start_matches("http://"));
        Some(Self { to, relay })
    }
    fn cookies() -> PathBuf {
        std::env::var_os("OWS_CALLS_COOKIES")
            .expect("a folder of cookies")
            .into()
    }
    fn api(&self, who: &str) -> Api {
        let cookie = Self::cookies().join(format!("{who}.cookie"));
        let cookie = std::fs::read_to_string(cookie).unwrap();
        let address = Address::parse(&self.to).unwrap().unencrypted();
        Api::with_cookie(&Client::default(), address, cookie.trim(), "en-US")
    }
    /// Ada's client, on the way that can be cut.
    fn tour(&self, name: &str, look: &str, language: Language, size: (f32, f32)) -> Tour {
        // SAFETY: the tests of this file run one after the other, and no thread of an earlier one reads these.
        unsafe {
            std::env::set_var("OWS_TOUR", self.relay.address.at(""));
            std::env::set_var("OWS_TOUR_COOKIE", Self::cookies().join("ada.cookie"));
        }
        let entries = vec![ows_meet::entry(), ows_todos::entry(), ows_contacts::entry()];
        let mut tour = tour(name, look, language, size, entries).unwrap();
        let ada = ows_engine::pretended([138, 180, 248], 440.);
        tour.update(|_, cx| ows_meet::call::use_engine(ada, cx));
        tour.wait("new-meeting");
        tour
    }
}

fn enter(tour: &mut Tour, link: &str) {
    tour.click("code");
    tour.write(link);
    tour.keys("enter");
}

/// A meeting of two from the lobby to its end.
fn meet(look: &str, language: Language) {
    let Some(place) = Workspace::known() else {
        return;
    };
    let (host, second) = (place.api("ada"), place.api("grace"));
    let (code, link) = meeting(&host, "Weekly review", "open");
    let grace = Other::joins(
        second,
        &code,
        &[Control::Microphone, Control::Camera],
        false,
    );
    let mut tour = place.tour("call", look, language, SIZE);
    tour.shot("start");
    enter(&mut tour, &link);
    tour.wait("lobby");
    tour.wait("join");
    tour.shot("lobby-off");
    tour.click("microphone");
    tour.click("camera");
    tour.wait("seen myself");
    tour.pass(Duration::from_millis(1500));
    tour.shot("lobby");
    tour.click("microphones");
    tour.pass(Duration::from_millis(300));
    tour.shot("lobby-devices");
    tour.keys("escape");
    tour.click("join");
    let (seen, face) = (
        format!("seen {}", grace.participant),
        format!("face {}", grace.participant),
    );
    tour.wait(&seen);
    tour.wait("microphone on");
    tour.wait("camera on");
    tour.pass(Duration::from_millis(1500));
    tour.shot("two");

    // What Ada sends reaches Grace.
    grace.sees(Source::Camera, "grace sees ada");

    tour.click("emojis-shown");
    tour.click("react \u{1f44d}");
    grace.asks(
        "meet.reaction.send",
        json!({ "call": grace.id, "emoji": "\u{1f389}" }),
    );
    tour.pass(Duration::from_millis(900));
    tour.shot("reactions");
    tour.click("emojis-shown");

    grace.asks(
        "rtc.participant.hand",
        json!({ "call": grace.id, "raised": true }),
    );
    tour.click("people");
    tour.wait("lower-all");
    tour.shot("people");
    tour.click("actions Grace Hopper");
    tour.pass(Duration::from_millis(300));
    tour.shot("people-menu");
    tour.click("act mute");
    grace.until("grace is muted by the host", |grace| {
        !grace.call.media().stopped.is_empty()
    });
    tour.click("lower-all");
    tour.wait_gone("lower-all");
    tour.wait(&format!("muted {}", grace.participant));
    grace.call.toggle(Control::Microphone);
    tour.wait_gone(&format!("muted {}", grace.participant));

    tour.click("chat");
    let text = "The agenda is in the invitation.";
    grace.asks(
        "meet.message.post",
        json!({ "call": grace.id, "text": text }),
    );
    tour.click("message");
    tour.write("Thank you, I have it open.");
    tour.keys("enter");
    tour.pass(Duration::from_millis(1200));
    tour.shot("chat");

    tour.click("host");
    tour.click("lock off");
    tour.wait("lock on");
    tour.shot("host");
    tour.click("lock on");
    tour.wait("lock off");
    tour.click("info");
    tour.wait("copy-link");
    tour.shot("info");
    tour.click("close-panel");

    // A shared screen is large, and the people stand beside it.
    grace.call.share(Some("screen:1".into()));
    tour.wait(&format!("screen {}", grace.participant));
    tour.pass(Duration::from_millis(2500));
    tour.shot("screen");
    grace.call.stop_sharing();
    tour.wait_gone(&format!("screen {}", grace.participant));

    tour.click("share");
    tour.pass(Duration::from_millis(300));
    tour.shot("share-menu");
    tour.click("share screen");
    tour.wait("confirm");
    tour.shot("share");
    tour.click("confirm");
    tour.wait("presenting");
    grace.sees(Source::Screen, "grace sees ada's screen");
    tour.shot("presenting");
    tour.click("stop-sharing");
    tour.wait_gone("presenting");

    tour.click("more");
    tour.pass(Duration::from_millis(300));
    tour.shot("more");
    tour.click("more layout");
    tour.pass(Duration::from_millis(600));
    tour.shot("speaker");

    // Whoever has no camera on is a face.
    grace.call.toggle(Control::Camera);
    tour.wait(&face);
    tour.shot("camera-off");
    grace.call.toggle(Control::Camera);
    tour.wait(&seen);

    // The call goes on while the person works elsewhere.
    tour.click("app all");
    tour.click("card tasks");
    tour.wait("strip");
    tour.shot("strip");
    tour.click("strip-microphone");
    grace.until("grace no longer hears ada", |grace| {
        let all = grace.call.media().producers;
        all.iter().any(|it| {
            it.participant != grace.participant && it.source == Source::Microphone && it.paused
        })
    });
    tour.click("back-to-call");
    tour.wait("microphone off");
    tour.click("more");
    tour.click("more window");
    tour.wait("show-window");
    tour.shot("window-page");
    tour.turn_to(1);
    tour.wait(&seen);
    tour.pass(Duration::from_millis(900));
    tour.shot("window");
    tour.click("bring-back");
    tour.turn_to(0);
    tour.wait(&seen);

    // The way to the workspace is cut, and comes back.
    place.relay.cut();
    tour.wait("notice meet.call.media.reconnecting");
    tour.shot("reconnecting");
    place.relay.mend();
    tour.wait_gone("notice meet.call.media.reconnecting");
    tour.wait(&seen);

    tour.click("leave");
    tour.wait("end-for-all");
    tour.shot("hang-up");
    tour.click("confirm");
    tour.wait("over meet.ended.left");
    tour.shot("left");
    // The dialog is still on its way out, and would take the press.
    tour.pass(Duration::from_millis(500));
    tour.click("rejoin");
    tour.wait("join");
    tour.click("join");
    tour.wait(&seen);
    end_for_all(&mut tour);
    tour.wait("over meet.ended.ended");
    tour.shot("ended");
    tour.click("home");
    tour.wait("new-meeting");
}

#[test]
#[ignore = "needs a workspace with a media service"]
fn a_meeting_in_the_light() {
    meet("google:light", Language::English);
}
#[test]
#[ignore = "needs a workspace with a media service"]
fn a_meeting_in_the_dark() {
    meet("slack:dark", Language::Chinese);
}

/// Somebody has to let Ada in, and later sends her out again.
#[test]
#[ignore = "needs a workspace with a media service"]
fn a_waiting_room() {
    let Some(place) = Workspace::known() else {
        return;
    };
    let host = place.api("grace");
    let (code, link) = meeting(&host, "Budget", "restricted");
    let grace = Other::joins(host, &code, &[Control::Camera], false);
    let mut tour = place.tour("waits", "google:dark", Language::Chinese, SIZE);
    enter(&mut tour, &link);
    tour.click("join");
    tour.wait("asked");
    tour.shot("asked");
    let ada = |grace: &Other| {
        let read = grace
            .api
            .call_value("rtc.call.get", &json!({ "call": grace.id }))
            .unwrap();
        let mut all = read["participants"].as_array().unwrap().iter();
        let ada = all
            .find(|it| it["id"] != grace.participant.as_str())
            .unwrap();
        ada["id"].as_str().unwrap().to_owned()
    };
    let ada = ada(&grace);
    grace.asks(
        "rtc.participant.admit",
        json!({ "call": grace.id, "participant": ada, "admit": true }),
    );
    tour.wait(&format!("seen {}", grace.participant));
    // Only hosts may show their screen, which its control says.
    grace.asks(
        "rtc.call.update",
        json!({ "call": grace.id, "publish": { "screen": "hosts" } }),
    );
    tour.pass(Duration::from_millis(1500));
    tour.click("share");
    tour.wait("share screen off");
    tour.pass(Duration::from_millis(300));
    tour.shot("not-allowed");
    tour.keys("escape");
    grace.asks(
        "rtc.participant.remove",
        json!({ "call": grace.id, "participant": ada }),
    );
    // Whoever was removed from a meeting for some may not ask about it any more, and hears that.
    tour.wait("over meet.ended.accessChanged");
    tour.shot("removed");
    grace.asks("rtc.call.end", json!({ "call": grace.id }));
}

/// The person is in the call on another device already.
#[test]
#[ignore = "needs a workspace with a media service"]
fn two_devices() {
    let Some(place) = Workspace::known() else {
        return;
    };
    let api = place.api("ada");
    let (code, link) = meeting(&api, "Planning", "open");
    let first = Other::joins(api.clone(), &code, &[Control::Camera], false);
    let mut tour = place.tour("devices", "google:light", Language::English, SIZE);
    enter(&mut tour, &link);
    tour.click("join");
    tour.wait("move-here");
    tour.shot("elsewhere");
    tour.click("move-here");
    tour.wait("camera off");
    tour.click("camera off");
    tour.wait("camera on");
    first.until("the first device lost its place", |it| {
        it.call.media().phase == Phase::Ended
    });
    let again = Other::joins(api, &code, &[Control::Camera], true);
    tour.wait("taken");
    tour.pass(Duration::from_millis(1000));
    tour.shot("taken");
    tour.click("take-back");
    tour.wait_gone("taken");
    tour.click("leave");
    tour.wait("over meet.ended.left");
    again.asks("rtc.call.end", json!({ "call": again.id }));
}

/// The dialog comes in from above, and is clicked where it comes to rest.
fn end_for_all(tour: &mut Tour) {
    tour.click("leave");
    tour.wait("end-for-all");
    tour.pass(Duration::from_millis(400));
    tour.click("end-for-all");
}

/// Somebody rings while the person works on something else.
#[test]
#[ignore = "needs a workspace with a media service"]
fn an_incoming_call() {
    let Some(place) = Workspace::known() else {
        return;
    };
    let grace = place.api("grace");
    let session: Value = place.api("ada").get("/workspace-api/session").unwrap();
    let ada = &session["principal"]["user"]["id"];
    assert!(ada.is_string(), "{session}");
    let mut tour = place.tour("rings", "slack:light", Language::Chinese, SIZE);
    tour.click("app all");
    tour.click("card tasks");
    tour.wait("view all");
    let rings = || {
        let call = grace.call_value("meet.call.start", &json!({ "users": [ada] }));
        call.unwrap()["call"]["id"].as_str().unwrap().to_owned()
    };
    let read = |call: &str| {
        grace
            .call_value("rtc.call.get", &json!({ "call": call }))
            .unwrap()
    };
    let first = rings();
    tour.wait("ring");
    tour.pass(Duration::from_millis(400));
    tour.shot("rings");
    tour.click("decline");
    tour.wait_gone("ring");
    tour.pass(Duration::from_millis(600));
    // The call of two is over when one of them does not want it.
    assert_eq!(read(&first)["call"]["state"], "ended");
    let second = rings();
    tour.click("accept");
    tour.wait("leave");
    tour.wait("microphone off");
    tour.pass(Duration::from_millis(900));
    assert_eq!(read(&second)["call"]["state"], "active");
    tour.shot("answered");
    tour.click("leave");
    let _ = grace.call_value("rtc.call.end", &json!({ "call": second }));
    tour.pass(Duration::from_millis(600));
    tour.shot("answered-over");
    // A link to a call that is over leads to these words, and offers no way in that there is not.
    let route = Route::of(["meet", "call", &second]);
    tour.update(|window, cx| ows_ui::open(route, window, cx));
    tour.wait("over meet.ended.failed");
    assert!(!tour.sees("rejoin"));
    tour.shot("gone");
    tour.click("home");
    tour.wait("new-meeting");
}

/// An address leads to a call, and no further: it joins none and answers nobody, whatever else it says.
#[test]
#[ignore = "needs a workspace with a media service"]
fn a_link_joins_nothing() {
    let Some(place) = Workspace::known() else {
        return;
    };
    let grace = place.api("grace");
    let session: Value = place.api("ada").get("/workspace-api/session").unwrap();
    let ada = &session["principal"]["user"]["id"];
    let started = |capability: &str, input: Value| {
        let started = grace.call_value(capability, &input).unwrap();
        started["call"]["id"].as_str().unwrap().to_owned()
    };
    // Only who is in a call is told who else is: Ada herself is asked.
    let own = place.api("ada");
    let is_in = |call: &str| {
        let Ok(call) = own.call_value("rtc.call.get", &json!({ "call": call })) else {
            return false;
        };
        let mut people = call["participants"].as_array().unwrap().iter();
        people.any(|it| it["user"]["id"] == *ada && it["admission"] == "admitted")
    };
    let mut tour = place.tour("led", "google:light", Language::Chinese, SIZE);
    let enters = |tour: &mut Tour, call: &str| {
        tour.wait("leave");
        tour.until("Ada is in the call", |_| is_in(call).then_some(()));
    };
    let follow = |tour: &mut Tour, call: &str| {
        // What a link in a message or of the system's browser leads to.
        let link = format!("{}/#/meet/call/{call}?answer=1", place.relay.address.at(""));
        let link = link.replace("//#", "/#");
        tour.update(|window, cx| ows_ui::workspace::open_link(&link, window, cx));
        tour.wait("lobby");
        tour.pass(Duration::from_millis(2500));
        assert!(tour.sees("lobby") && tour.sees("join") && !tour.sees("leave"));
        assert!(!is_in(call), "a link joined the call");
    };

    // Somebody rings: the ringing is shown, and goes on.
    let rings = started("meet.call.start", json!({ "users": [ada] }));
    tour.wait("ring");
    follow(&mut tour, &rings);
    assert!(tour.sees("ring"));
    tour.shot("rings");
    tour.click("accept");
    enters(&mut tour, &rings);
    tour.click("leave");
    tour.wait("over meet.ended.left");

    // A huddle rings nobody, and says nothing of itself before somebody is in it.
    let room = json!({ "kind": "direct", "people": [ada] });
    let room = grace.call_value("chat.conversation.create", &room).unwrap();
    let room = room["conversation"]["id"].as_str().or(room["id"].as_str());
    let huddle = json!({ "conversation": room.unwrap(), "huddle": true });
    let huddle = started("chat.call.start", huddle);
    follow(&mut tour, &huddle);
    tour.shot("huddle");
    tour.click("join");
    enters(&mut tour, &huddle);
    // What the person presses goes in at once.
    tour.click("leave");
    tour.wait("over meet.ended.left");
    let pressed = huddle.clone();
    tour.update(|window, cx| ows_ui::enter::join(pressed, window, cx));
    enters(&mut tour, &huddle);
    tour.click("leave");
    let _ = grace.call_value("rtc.call.end", &json!({ "call": huddle }));
}

/// Who quits the client in the middle of a call has left it, and is not waited for.
#[test]
#[ignore = "needs a workspace with a media service"]
fn quitting_leaves_the_call() {
    let Some(place) = Workspace::known() else {
        return;
    };
    let (code, link) = meeting(&place.api("ada"), "Stand-up", "open");
    let grace = Other::joins(place.api("grace"), &code, &[Control::Camera], false);
    let mut tour = place.tour("quit", "google:light", Language::English, SIZE);
    enter(&mut tour, &link);
    tour.click("join");
    tour.wait(&format!("seen {}", grace.participant));
    let ada = || {
        let call = json!({ "call": grace.id });
        let call = grace.api.call_value("rtc.call.get", &call).unwrap();
        let mut people = call["participants"].as_array().unwrap().iter();
        let ada = people.find(|it| it["user"]["name"] == "Ada Lovelace");
        ada.unwrap()["admission"].clone()
    };
    assert_eq!(ada(), "admitted");
    drop(tour);
    grace.until("Ada left", |_| ada() == "left");
}

/// In a window as narrow as a phone everything is still in reach.
#[test]
#[ignore = "needs a workspace with a media service"]
fn a_narrow_window() {
    let Some(place) = Workspace::known() else {
        return;
    };
    let (code, link) = meeting(&place.api("ada"), "Stand-up", "open");
    let grace = Other::joins(place.api("grace"), &code, &[Control::Camera], false);
    let mut tour = place.tour("narrow", "google:light", Language::English, (560., 760.));
    enter(&mut tour, &link);
    tour.wait("join");
    tour.shot("lobby");
    tour.click("join");
    tour.wait(&format!("seen {}", grace.participant));
    tour.pass(Duration::from_millis(900));
    tour.shot("call");
    tour.click("more");
    tour.pass(Duration::from_millis(300));
    tour.shot("more");
    tour.click("more people");
    tour.wait("close-panel");
    tour.shot("people");
    tour.click("close-panel");
    let host = place.api("ada");
    host.call_value("rtc.call.end", &json!({ "call": grace.id }))
        .unwrap();
    tour.wait("over meet.ended.ended");
}

/// The workspace has no media service, or it does not answer: the call is there all the same, and says why it is
/// silent. `OWS_CALLS` then names a workspace that was started without one.
#[test]
#[ignore = "needs a workspace without a media service"]
fn no_media_service() {
    let Some(place) = Workspace::known() else {
        return;
    };
    let (code, link) = meeting(&place.api("ada"), "Weekly review", "open");
    let input = json!({ "code": code, "clientKind": "page" });
    place
        .api("grace")
        .call_value("meet.session.join", &input)
        .unwrap();
    let mut tour = place.tour("no-media", "google:light", Language::English, SIZE);
    enter(&mut tour, &link);
    tour.click("join");
    tour.wait("leave");
    tour.pass(Duration::from_millis(900));
    assert!(
        tour.sees("notice meet.call.mediaUnavailable")
            || tour.sees("notice meet.call.mediaUnreachable")
    );
    tour.shot("call");
    end_for_all(&mut tour);
    tour.wait("over meet.ended.ended");
}
