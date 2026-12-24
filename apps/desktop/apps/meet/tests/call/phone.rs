//! Calls to a telephone, walked through as a person: to somebody of the organization, whose client is in this program
//! as well, and to the world outside, which is another end on this computer (`peer.rs`). Between them are a real
//! workspace, its telephone service and the WebRTC library. Nothing is dialed that leaves this computer.
//!
//! The workspace is started with `WORKSPACE_PHONE_BINARY` and the other settings of `playwright.phone.config.ts`; its
//! service listens on `OWS_PHONE` and may call `OWS_PHONE_OUTSIDE` only, both ports of the loopback interface.

#[path = "peer.rs"]
mod peer;

use super::*;
use ows_calls::{
    contract::IceServer,
    engine::{Engine, Microphone, ReceivedStatistics, Track},
    telephone::{Telephone, Wish, formats},
};
use ows_meet::phone::Phone;
use peer::Peer;

/// The company's own number, and somebody's outside. No telephone has a number with 555-01.
const COMPANY: &str = "+12025550142";
const OUTSIDE: &str = "+12025550144";

/// Whoever of the workspace is at the other end, without a window.
struct Colleague {
    api: Api,
    id: String,
    device: String,
    engine: Arc<dyn Engine>,
    talks: Option<(String, Arc<dyn Telephone>, Arc<dyn Track>)>,
}
impl Drop for Colleague {
    fn drop(&mut self) {
        self.lets_go();
    }
}
impl Colleague {
    fn new(api: Api) -> Self {
        let session: Value = api.get("/workspace-api/session").unwrap();
        let id = session["principal"]["user"]["id"].as_str().unwrap();
        Self {
            id: id.to_owned(),
            device: ows_client::new_id(),
            engine: ows_engine::pretended([129, 201, 149], 660.),
            talks: None,
            api,
        }
    }
    fn lets_go(&mut self) {
        if let Some((_, line, track)) = self.talks.take() {
            track.stop();
            line.close();
        }
    }
    /// The call there is for this person, which tells the server that they are still there.
    fn call(&self) -> Value {
        let input = json!({ "device": self.device });
        let status = self.api.call_value("rtc.phone.status", &input);
        status.unwrap()["call"].clone()
    }
    fn does(&self, action: &str, call: &str, more: Value) -> Value {
        let mut input = json!({ "action": action, "id": call, "device": self.device });
        let more = more.as_object().unwrap().clone();
        input.as_object_mut().unwrap().extend(more);
        self.api.call_value("rtc.phone.control", &input).unwrap()
    }
    fn connects(&mut self, action: &str, call: &Value) {
        let id = call["id"].as_str().unwrap().to_owned();
        let servers = call["ice"].clone();
        let servers: Vec<IceServer> = serde_json::from_value(servers).unwrap_or_default();
        let engine = self.engine.clone();
        let made = gpui::block_on(async {
            let quiet = Microphone {
                device: None,
                quiet: true,
            };
            let microphone = engine.microphone(quiet).await.unwrap();
            let wish = Wish {
                servers,
                microphone: microphone.clone(),
                formats: formats(call["codec"].as_str().unwrap()),
            };
            let line = engine.telephone(wish, Box::new(|_| {})).unwrap();
            let offer = line.offer().await.unwrap();
            let answer = self.does(action, &id, json!({ "sdp": offer }));
            line.answered(answer["sdp"].as_str().unwrap())
                .await
                .unwrap();
            (line, microphone)
        });
        self.talks = Some((id, made.0, made.1));
    }
    fn calls(&mut self, number: &str) -> String {
        let input = json!({ "number": number, "device": self.device });
        let ready = self.api.call_value("rtc.phone.prepare", &input).unwrap();
        self.connects("start", &ready);
        ready["id"].as_str().unwrap().to_owned()
    }
    fn waits(&self, tour: &mut Tour, what: &str, holds: impl Fn(&Value) -> bool) -> Value {
        let began = Instant::now();
        loop {
            let call = self.call();
            if holds(&call) {
                return call;
            }
            assert!(began.elapsed() < Duration::from_secs(20), "{what}: {call}");
            tour.pass(Duration::from_millis(200));
        }
    }
    fn answers(&mut self, tour: &mut Tour) {
        let call = self.waits(tour, "it rings there", |call| call["state"] == "ringing");
        self.connects("answer", &call);
    }
    fn hears(&self, tour: &mut Tour) {
        let line = self.talks.as_ref().unwrap().1.clone();
        heard(tour, "it is heard there", move |_| Some(line.clone()));
    }
}

/// Waits until sound arrives on a line that is not silence.
fn heard(
    tour: &mut Tour,
    what: &str,
    line: impl Fn(&mut Tour) -> Option<Arc<dyn Telephone>>,
) -> ReceivedStatistics {
    let (began, mut last) = (Instant::now(), None);
    loop {
        if let Some(line) = line(tour) {
            let now = gpui::block_on(line.statistics());
            last = Some(now.clone());
            let sound = now.unwrap_or_default().received.into_iter().find(|it| {
                it.packets.is_some_and(|packets| packets > 10)
                    && it.level.is_some_and(|level| level > 0.02)
            });
            if let Some(sound) = sound {
                return sound;
            }
        }
        if began.elapsed() > Duration::from_secs(20) {
            tour.shot("silent");
            panic!("{what}: {last:?}");
        }
        tour.pass(Duration::from_millis(100));
    }
}
fn hears(tour: &mut Tour) {
    heard(tour, "it is heard here", |tour| {
        tour.update(|_, cx| Phone::of(cx).read(cx).line())
    });
}

/// The organization's telephones, as an administrator sets them up.
struct Office {
    ada: Api,
    before: Value,
    service: u16,
    outside: u16,
}
impl Office {
    fn new(place: &Workspace, members: &[&str], prefixes: &[&str]) -> Option<Self> {
        let port = |name: &str| std::env::var(name).ok()?.parse::<u16>().ok();
        let (service, outside) = (port("OWS_PHONE")?, port("OWS_PHONE_OUTSIDE")?);
        let ada = place.api("ada");
        let before = ada.call_value("rtc.phone.settings", &json!({})).unwrap();
        let office = Self {
            ada,
            before,
            service,
            outside,
        };
        let extensions = members.iter().zip(1001..);
        let extensions: Vec<_> = extensions
            .map(|(user, number)| json!({ "user": user, "number": number.to_string() }))
            .collect();
        let line = json!({
            "id": "", "name": "Office", "provider": "sip", "office": false,
            "server": format!("127.0.0.1:{outside}"), "transport": "udp", "auth": "digest",
            "username": "office", "password": ows_client::new_id(), "number": COMPANY,
            "recipient": members[0], "callers": [members[0]], "prefixes": prefixes, "peers": ["127.0.0.1/32"],
            "codec": "pcmu", "pcma": false, "paused": false, "maxMinutes": 5, "concurrency": 1,
        });
        office.set(json!({ "enabled": true, "extensions": extensions, "lines": [line] }));
        Some(office)
    }
    fn set(&self, what: Value) {
        let now = self
            .ada
            .call_value("rtc.phone.settings", &json!({}))
            .unwrap();
        let mut input = json!({ "retention": 90, "terminate": true, "revision": now["revision"] });
        let what = what.as_object().unwrap().clone();
        input.as_object_mut().unwrap().extend(what);
        self.ada.call_value("rtc.phone.configure", &input).unwrap();
    }
    fn peer(&self) -> Peer {
        Peer::new(self.outside, self.service)
    }
}
impl Drop for Office {
    fn drop(&mut self) {
        let before = &self.before;
        self.set(json!({
            "enabled": before["enabled"], "extensions": before["extensions"], "lines": [],
        }));
    }
}

fn moment(tour: &mut Tour) {
    tour.pass(Duration::from_millis(500));
}
fn until(tour: &mut Tour, what: &str, holds: impl Fn() -> bool) {
    let began = Instant::now();
    while !holds() {
        assert!(began.elapsed() < Duration::from_secs(20), "{what}");
        tour.pass(Duration::from_millis(100));
    }
}
fn ends(tour: &mut Tour) {
    tour.click("phone-end");
    tour.wait_gone("telephone");
}
/// Writes a number in place of what stands in the field over the keys.
fn number(tour: &mut Tour, number: &str) {
    tour.click("number");
    tour.keys("secondary-a");
    tour.write(number);
}

/// Somebody of the organization is called, by hand and by their name, and calls back.
fn inside(look: &str, language: Language) {
    let Some(place) = Workspace::known() else {
        return;
    };
    let mut grace = Colleague::new(place.api("grace"));
    let mut hedy = Colleague::new(place.api("hedy"));
    let ada = Colleague::new(place.api("ada")).id.clone();
    let members = [ada.as_str(), &grace.id, &hedy.id];
    let Some(_office) = Office::new(&place, &members, &["+1202"]) else {
        return;
    };
    let mut tour = place.tour("phone", look, language, SIZE);
    tour.click("place calls");
    tour.wait("keypad");
    moment(&mut tour);
    tour.shot("calls");

    // By the keys: whoever's number begins like this is offered.
    tour.click("keypad");
    tour.wait("dialer");
    tour.shot("keys");
    tour.click("key 1");
    tour.click("key 0");
    tour.wait("more-matches");
    tour.click("more-matches");
    moment(&mut tour);
    tour.shot("matches");
    tour.click("more-matches");
    tour.keys("0 2");
    moment(&mut tour);
    tour.shot("ready");
    let rings = |colleague: &Colleague| colleague.call()["state"] == "ringing";
    assert!(!rings(&grace), "nobody is called before the person says so");
    tour.click("dial");
    tour.wait("telephone");
    until(&mut tour, "it rings there", || rings(&grace));
    moment(&mut tour);
    tour.shot("rings-there");
    grace.answers(&mut tour);
    tour.wait("phone-hold");
    hears(&mut tour);
    grace.hears(&mut tour);
    moment(&mut tour);
    tour.shot("talks");

    // What the person does with it.
    tour.click("phone-mute");
    moment(&mut tour);
    tour.shot("muted");
    tour.click("phone-mute");
    tour.click("phone-hold");
    grace.waits(&mut tour, "she is told", |call| call["held"] == true);
    moment(&mut tour);
    tour.shot("held");
    tour.click("phone-hold");
    grace.waits(&mut tour, "it goes on", |call| call["held"] == false);
    tour.click("phone-details");
    moment(&mut tour);
    tour.shot("details");
    tour.keys("escape");
    moment(&mut tour);
    tour.click("phone-audio");
    tour.wait("phone-speaker");
    moment(&mut tour);
    tour.shot("devices");
    tour.click("phone-microphone");
    moment(&mut tour);
    tour.shot("microphones");
    tour.keys("escape");
    tour.keys("escape");
    moment(&mut tour);

    // It goes on while the person works on something else, and is led back to.
    tour.click("phone-minimize");
    tour.wait("phone-strip");
    moment(&mut tour);
    tour.shot("away");
    tour.click("app all");
    tour.click("card tasks");
    tour.wait("view all");
    tour.click("phone-strip-mute");
    moment(&mut tour);
    tour.shot("elsewhere");
    tour.click("phone-strip-mute");
    tour.click("phone-back");
    tour.wait("telephone");
    tour.wait_gone("phone-strip");

    // Given to somebody else, it is over here and goes on between the two.
    tour.click("phone-transfer");
    tour.wait("transfer-to");
    moment(&mut tour);
    tour.click("transfer-to");
    moment(&mut tour);
    tour.click(&format!("choose {}", hedy.id));
    moment(&mut tour);
    tour.shot("transfers");
    tour.click("transfer");
    tour.wait_gone("telephone");
    hedy.answers(&mut tour);
    let both = |call: &Value| call["state"] == "connected";
    grace.waits(&mut tour, "it goes on with Hedy", both);
    hedy.hears(&mut tour);
    let call = hedy.call()["id"].as_str().unwrap().to_owned();
    hedy.does("end", &call, json!({}));
    hedy.lets_go();
    grace.lets_go();
    moment(&mut tour);

    // Hedy calls: once she is refused, and once answered from another app.
    tour.keys("escape");
    let first = hedy.calls("1001");
    tour.wait("phone-decline");
    moment(&mut tour);
    tour.shot("rings-here");
    tour.click("phone-decline");
    hedy.waits(&mut tour, "it was refused", Value::is_null);
    hedy.lets_go();
    tour.wait(&format!("telephone {first}"));
    moment(&mut tour);
    tour.shot("history");
    tour.click("app all");
    tour.click("card tasks");
    tour.wait("view all");
    hedy.calls("1001");
    tour.wait("phone-ring");
    moment(&mut tour);
    tour.shot("rings-elsewhere");
    tour.click("phone-ring-answer");
    tour.wait("telephone");
    hears(&mut tour);
    hedy.hears(&mut tour);
    // Whoever is in a call of the telephone is asked before they go into another one.
    let (code, _) = meeting(&place.api("grace"), "Weekly review", "open");
    let route = Route::of(["meet", &code]);
    tour.update(|window, cx| ows_ui::open(route, window, cx));
    tour.wait("confirm");
    moment(&mut tour);
    tour.shot("two-calls");
    tour.keys("escape");
    moment(&mut tour);
    tour.click("place calls");
    tour.wait("telephone");
    let call = hedy.call()["id"].as_str().unwrap().to_owned();
    hedy.does("end", &call, json!({}));
    tour.wait_gone("telephone");
}

/// A number of the world outside.
fn outside(look: &str, language: Language) {
    let Some(place) = Workspace::known() else {
        return;
    };
    let ada = Colleague::new(place.api("ada")).id.clone();
    let grace = Colleague::new(place.api("grace"));
    let members = [ada.as_str(), &grace.id];
    let Some(office) = Office::new(&place, &members, &["+1202"]) else {
        return;
    };
    let peer = office.peer();
    let mut tour = place.tour("outside", look, language, SIZE);
    tour.click("place calls");
    // A colleague with a number has their extension beside the call, and a number is dialed once nobody is chosen.
    tour.click("people");
    tour.write("grace");
    tour.click("found Grace Hopper");
    tour.wait("extension");
    assert!(!tour.sees("keypad"));
    moment(&mut tour);
    tour.shot("chosen");
    tour.click("clear-people");
    tour.wait("keypad");
    assert!(!tour.sees("chosen Grace Hopper"));
    // Typed where people are looked for, as somebody writes it.
    tour.click("people");
    tour.write("(202) 555-0144");
    tour.wait("dial");
    moment(&mut tour);
    tour.pass(Duration::from_millis(600));
    tour.shot("typed");
    assert_eq!(peer.seen().invites, 0, "nothing is dialed yet");
    tour.click("keypad");
    tour.wait("dialer");
    number(&mut tour, OUTSIDE);
    tour.pass(Duration::from_millis(900));
    tour.shot("ready");
    tour.click("dial");
    tour.wait("phone-hold");
    until(&mut tour, "they hear it", || peer.seen().sounds > 20);
    hears(&mut tour);
    assert!(peer.seen().challenged > 0 && peer.seen().accepted == 1);
    moment(&mut tour);
    tour.shot("talks");
    // Its keys are heard as they are pressed, with the mouse and on the keyboard.
    tour.click("phone-keys");
    tour.wait("key 5");
    tour.click("key 5");
    tour.pass(Duration::from_millis(300));
    tour.keys("7");
    tour.pass(Duration::from_millis(300));
    tour.click("key #");
    until(&mut tour, "the keys are heard", || {
        peer.seen().keys.len() > 2
    });
    assert_eq!(peer.seen().keys, "57#");
    moment(&mut tour);
    tour.shot("keys");
    tour.keys("escape");
    tour.wait("phone-hold");
    // Nothing leaves while it is held.
    tour.click("phone-hold");
    tour.pass(Duration::from_millis(1500));
    let held = peer.seen().sounds;
    tour.pass(Duration::from_millis(1000));
    assert_eq!(peer.seen().sounds, held);
    tour.shot("held");
    tour.click("phone-hold");
    until(&mut tour, "it goes on", || peer.seen().sounds > held + 10);
    ends(&mut tour);
    until(&mut tour, "it is over there", || peer.seen().released == 1);

    // The network refuses the next one, and says why. A number no line leads to is not even tried.
    peer.refuses(true);
    tour.wait("dialer");
    tour.pass(Duration::from_millis(900));
    tour.click("dial");
    tour.until("the refusal is told", |cx| {
        Phone::of(cx).read(cx).last.is_some().then_some(())
    });
    tour.wait("dialer");
    tour.pass(Duration::from_millis(1500));
    tour.shot("refused");
    peer.refuses(false);
    number(&mut tour, "+442055550144");
    tour.pass(Duration::from_millis(900));
    tour.shot("not-allowed");
    tour.keys("escape");
    tour.wait_gone("dialer");
    let last = tour.first("review ").expect("what was can be looked at");
    moment(&mut tour);
    tour.shot("history");
    let before = peer.seen().invites;
    tour.click(&last);
    tour.wait("dialer");
    tour.pass(Duration::from_millis(900));
    assert_eq!(peer.seen().invites, before, "it is looked at first");
    tour.keys("escape");

    // Somebody calls the company, and Ada answers for it.
    peer.rings(COMPANY);
    tour.wait("phone-answer");
    moment(&mut tour);
    tour.shot("rings");
    tour.click("phone-answer");
    until(&mut tour, "it is answered", || peer.seen().answered == 1);
    hears(&mut tour);
    let sounds = peer.seen().sounds;
    until(&mut tour, "they hear it", || {
        peer.seen().sounds > sounds + 10
    });
    peer.hangs_up();
    tour.wait_gone("telephone");
}

/// A number of a contact is looked at in Meet before it is called.
#[test]
#[ignore = "needs a workspace with a telephone service"]
fn a_number_of_a_contact() {
    let Some(place) = Workspace::known() else {
        return;
    };
    let ada = place.api("ada");
    let (one, two) = (
        Colleague::new(place.api("ada")),
        Colleague::new(place.api("grace")),
    );
    let members = [one.id.as_str(), &two.id];
    let Some(_office) = Office::new(&place, &members, &["+1202"]) else {
        return;
    };
    let made = json!({ "contact": {
        "name": { "full": "Print shop" }, "phones": [{ "value": OUTSIDE, "kind": "work" }],
    } });
    let made = ada.call_value("contacts.contact.create", &made).unwrap();
    let id = made["id"].as_str().or(made["contact"]["id"].as_str());
    let id = id.unwrap().to_owned();
    for (look, language) in [
        ("google:light", Language::Chinese),
        ("slack:dark", Language::English),
    ] {
        let mut tour = place.tour("contact", look, language, SIZE);
        let route = Route::of(["contacts", &id]);
        tour.update(|window, cx| ows_ui::open(route, window, cx));
        tour.wait(&format!("call {OUTSIDE}"));
        moment(&mut tour);
        tour.shot("contact");
        tour.click(&format!("call {OUTSIDE}"));
        tour.wait("dialer");
        tour.pass(Duration::from_millis(900));
        tour.shot("in-meet");
        assert!(one.call().is_null(), "nothing is dialed by that");
    }
    let _ = ada.call_value("contacts.contact.delete", &json!({ "id": id }));
}

/// The smallest window of the client holds all of a telephone.
#[test]
#[ignore = "needs a workspace with a telephone service"]
fn a_telephone_in_the_smallest_window() {
    let Some(place) = Workspace::known() else {
        return;
    };
    let mut grace = Colleague::new(place.api("grace"));
    let hedy = Colleague::new(place.api("hedy"));
    let ada = Colleague::new(place.api("ada")).id.clone();
    let members = [ada.as_str(), &grace.id, &hedy.id];
    let Some(_office) = Office::new(&place, &members, &["+1202"]) else {
        return;
    };
    let mut tour = place.tour(
        "phone-smallest",
        "google:light",
        Language::Chinese,
        (860., 560.),
    );
    let route = Route::of(["meet", "calls"]);
    tour.update(|window, cx| ows_ui::open(route, window, cx));
    tour.click("keypad");
    tour.wait("dialer");
    tour.keys("1 0 0 2");
    tour.pass(Duration::from_millis(900));
    tour.shot("keys");
    tour.click("dial");
    grace.answers(&mut tour);
    tour.wait("phone-hold");
    tour.pass(Duration::from_millis(700));
    tour.shot("talks");
    ends(&mut tour);
}

#[test]
#[ignore = "needs a workspace with a telephone service"]
fn telephones_inside_in_the_light() {
    inside("google:light", Language::Chinese);
}
#[test]
#[ignore = "needs a workspace with a telephone service"]
fn telephones_inside_in_the_dark() {
    inside("slack:dark", Language::English);
}
#[test]
#[ignore = "needs a workspace with a telephone service"]
fn telephones_outside_in_the_light() {
    outside("google:light", Language::Chinese);
}
#[test]
#[ignore = "needs a workspace with a telephone service"]
fn telephones_outside_in_the_dark() {
    outside("slack:dark", Language::English);
}
