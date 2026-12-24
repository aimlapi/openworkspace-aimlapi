//! Pictures of a call in all its states, without a call: what stands in it is made up, no device of this computer is
//! opened, and the workspace is only read from. For whoever works on how it looks.
//!
//! ```text
//! OWS_TOUR=http://127.0.0.1:3341 OWS_TOUR_COOKIE=ada.cookie OWS_MEETING=abc-defg-hij \
//!   cargo test -p ows-meet --features testing --test looks -- --ignored
//! ```
//!
//! `OWS_MEETING` is the code of a meeting whose host is the one who is signed in.

use ows_calls::{contract::Source, stand_in::StandIn};
use ows_meet::call::{Desk, Ending, Room, Stand};
use ows_ui::{Language, Route, Workspace, tour::Tour};
use serde_json::{Value, json};
use std::{env, sync::Arc, time::Duration};

const MICROPHONE: Source = Source::Microphone;
const CAMERA: Source = Source::Camera;
const BLUE: Option<[u8; 3]> = Some([138, 180, 248]);
const GREEN: Option<[u8; 3]> = Some([129, 201, 149]);
const RED: Option<[u8; 3]> = Some([242, 139, 130]);

/// Somebody of the workspace, as they stand in a call.
fn person(at: usize, member: &Value, role: &str, admission: &str, hand: Option<i64>) -> Value {
    json!({
        "id": format!("p{at}"), "role": role, "admission": admission, "hand": hand,
        "user": { "id": member["userId"], "name": member["name"], "picture": member["picture"] },
        "endpoints": [{ "id": format!("e{at}"), "clientKind": "page", "mode": "publish", "state": "connected" }],
        "stopped": { "audio": false, "video": false, "screen": false },
    })
}

struct Walk {
    tour: Tour,
    members: Vec<Value>,
}

impl Walk {
    fn room<R>(&mut self, act: impl FnOnce(&mut Room, &mut gpui::Context<Room>) -> R) -> R {
        self.tour.update(|_, cx| {
            let room = Desk::of(cx)
                .read(cx)
                .room
                .clone()
                .expect("the lobby is open");
            room.update(cx, act)
        })
    }

    /// `people` stand on the stage, the first of them is whoever is signed in, and `waits` more wait to be let in.
    fn stand(
        &mut self,
        stand: Stand,
        people: usize,
        waits: usize,
        sent: &[(&str, Source, Option<[u8; 3]>)],
    ) {
        let all = self.members.iter().enumerate().take(people + waits);
        let all: Vec<_> = all
            .map(|(at, member)| {
                let role = if at == 0 { "host" } else { "participant" };
                let admission = if at < people { "admitted" } else { "waiting" };
                person(at, member, role, admission, (at == 3).then_some(1))
            })
            .collect();
        let joined = json!({
            "admission": { "outcome": "admit" }, "participant": "p0", "endpoint": "e0",
            "call": { "id": "made-up", "mode": "meeting", "mediaEpoch": 1 },
            "media": { "state": "ready" },
        });
        let actions = [
            "call.admit",
            "call.mute",
            "call.remove",
            "call.end",
            "media.publishAudio",
            "media.publishVideo",
            "media.publishScreen",
        ];
        let roster = json!({
            "call": { "id": "made-up", "mode": "meeting", "state": "active" },
            "participants": all, "invitations": [],
            "you": { "participant": "p0", "role": "host", "actions": actions },
        });
        self.room(|room, cx| room.pretend(stand, joined, roster, sent, cx));
        self.tour.pass(Duration::from_millis(500));
    }

    fn shot(&mut self, name: &str) {
        self.tour.shot(&format!("call-{name}"));
    }
}

#[test]
#[ignore = "takes pictures of a made-up call"]
fn of_a_call() {
    let looks = env::var("OWS_LOOKS").unwrap_or_else(|_| "slack:light,slack:dark".into());
    let language = env::var("OWS_LANGUAGE").unwrap_or_else(|_| "zh-CN".into());
    let language = Language::of([language]);
    for look in looks.split(',') {
        let entries = vec![ows_meet::entry()];
        let Some(tour) = ows_shell::testing::tour("screen", look, language, (1440., 900.), entries)
        else {
            return;
        };
        walk(tour);
    }
}

fn walk(mut tour: Tour) {
    let code = env::var("OWS_MEETING").expect("OWS_MEETING says which meeting");
    tour.update(|_, cx| ows_meet::call::use_engine(Arc::new(StandIn::default()), cx));
    tour.wait("new-meeting");
    let api = tour.update(|_, cx| Workspace::of(cx).api.clone());
    let me = tour.update(|_, cx| Workspace::of(cx).me.user.id.clone());
    let members = api.call_value("organization.member.list", &json!({}));
    let members = members.expect("the members are there");
    let mut members = members
        .as_array()
        .or(members["members"].as_array())
        .cloned()
        .unwrap();
    members.sort_by_key(|member| member["userId"] != json!(me));
    let route = Route::parse(&format!("#/meet/{code}"), "").expect("a place of the workspace");
    tour.update(|window, cx| ows_ui::open(route, window, cx));
    tour.wait("lobby");
    let mut walk = Walk { tour, members };
    walk.tour.pass(Duration::from_millis(900));
    walk.shot("lobby");
    walk.tour.click("camera");
    walk.tour.click("microphone");
    walk.tour.wait("seen myself");
    walk.shot("lobby-seen");
    walk.tour.click("microphones");
    walk.shot("lobby-devices");
    walk.tour.keys("escape");
    walk.tour.click("camera");
    walk.tour.click("microphone");

    walk.stand(Stand::Waiting, 1, 0, &[]);
    walk.shot("waiting");
    walk.stand(Stand::In, 1, 0, &[]);
    walk.shot("alone");
    walk.stand(
        Stand::In,
        2,
        0,
        &[
            ("p0", CAMERA, BLUE),
            ("p1", CAMERA, GREEN),
            ("p1", MICROPHONE, None),
        ],
    );
    walk.shot("two");
    let several = [
        ("p0", CAMERA, BLUE),
        ("p0", MICROPHONE, None),
        ("p1", CAMERA, GREEN),
        ("p1", MICROPHONE, None),
        ("p2", MICROPHONE, None),
        ("p4", CAMERA, RED),
    ];
    walk.stand(Stand::In, 6, 1, &several);
    walk.room(|room, cx| {
        room.pretend_speech("p1", "That is the last open point before we go live.", cx)
    });
    walk.shot("grid");
    for panel in [
        "people",
        "chat",
        "agenda",
        "info",
        "activities",
        "host",
        "recording",
        "assistant",
        "sources",
    ] {
        if !walk.tour.sees(panel) {
            println!("there is no {panel} among {:?}", walk.tour.names());
            continue;
        }
        walk.tour.click(panel);
        walk.shot(panel);
        walk.tour.click("close-panel");
    }
    walk.tour.click("emojis-shown");
    walk.shot("emojis");
    walk.tour.click("emojis-shown");
    walk.tour.click("more");
    walk.shot("more");
    walk.tour.keys("escape");
    walk.tour.click("choose-sound");
    walk.shot("sound");
    walk.tour.keys("escape");
    walk.tour.click("leave");
    walk.shot("leaving");
    walk.tour.keys("escape");
    let mut shared = several.to_vec();
    shared.push(("p1", Source::Screen, None));
    walk.stand(Stand::In, 6, 0, &shared);
    walk.shot("screen");
    walk.tour.click("people");
    walk.shot("screen-people");
    walk.tour.click("close-panel");
    walk.stand(Stand::In, 14, 0, &several);
    walk.shot("many");
    walk.tour.resize(900., 640.);
    walk.stand(Stand::In, 6, 0, &several);
    walk.shot("narrow");
    walk.tour.resize(1440., 900.);
    walk.stand(Stand::Over(Ending::Left), 1, 0, &[]);
    walk.shot("over");
    walk.tour.update(|_, cx| ows_meet::call::put_away(cx));
}
