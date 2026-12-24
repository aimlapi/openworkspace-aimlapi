//! A deck that Ada presents and is led through, one that Grace presents and Ada looks at, and a file Ada may see only as
//! long as it is presented.

#[path = "../call/other.rs"]
#[allow(dead_code, reason = "the walks of a call use the rest of it")]
mod other;
#[path = "../call/stand_in.rs"]
mod stand_in;

use other::{Other, meeting};
use ows_calls::local::Control;
use ows_client::{Address, Api, Client};
use ows_ui::{Language, Route};
use ows_web::testing::{Stage, Stages, browsed, play};
use serde_json::{Value, json};
use std::time::Duration;

fn call(api: &Api, id: &str, input: Value) -> Value {
    api.call_value(id, &input)
        .unwrap_or_else(|error| panic!("{id}: {error}"))
}

/// The way to the workspace of whoever is signed in with this cookie.
fn signed(cookie: &str) -> Api {
    let known = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is needed"));
    let cookie = std::fs::read_to_string(known(cookie)).unwrap();
    let address = Address::parse(&known("OWS_TOUR")).unwrap().unencrypted();
    Api::with_cookie(&Client::default(), address, cookie.trim(), "en-US")
}
fn ada() -> Api {
    signed("OWS_TOUR_COOKIE")
}
fn grace() -> Api {
    signed("OWS_TOUR_OTHER")
}

/// A number no earlier walk has used, for the names of files.
fn unused() -> u128 {
    let since = std::time::SystemTime::UNIX_EPOCH.elapsed();
    since.unwrap().as_millis()
}

/// A deck of three slides with notes. Answers which file it is.
fn deck(api: &Api, name: &str) -> String {
    let made = call(
        api,
        "office.document.create",
        json!({ "kind": "slide", "name": name }),
    );
    let id = made["id"].as_str().unwrap().to_owned();
    let slides = json!([
        { "title": "The quarter", "body": "Overview\nMilestones", "notes": "Begin with the thanks." },
        { "title": "The budget", "body": "Rooms\nTravel", "notes": "Say what changed since May." },
        { "title": "What comes next", "body": "Dates\nOwners", "notes": "Leave time for questions." },
    ]);
    call(
        api,
        "office.slide.add",
        json!({ "id": id, "slides": slides }),
    );
    id
}

struct Walk {
    look: &'static str,
    language: Language,
}

impl Walk {
    /// Ada in a call with Grace.
    async fn begins(&self, stages: &Stages, link: &str) -> Stage {
        let entries = vec![ows_meet::entry()];
        let stage = stages
            .shell("present", self.look, self.language, (1280., 800.), entries)
            .await;
        let devices = ows_engine::pretended([138, 180, 248], 440.);
        stage.update(|_, cx| ows_meet::call::use_engine(devices, cx));
        let route = Route::parse(link, "").expect("a route");
        stage.update(|window, cx| ows_ui::open(route, window, cx));
        stage.wait("join").await;
        stage.click("join").await;
        stage.wait("leave").await;
        stage
    }
}

/// Opens the list of files from the button that shares the screen.
async fn picks(stage: &Stage) {
    stage.click("share").await;
    stage.pass(Duration::from_millis(400)).await;
    stage.click("share file").await;
    stage.wait("find-file").await;
    stage.pass(Duration::from_millis(600)).await;
}

/// Ada presents her own deck, and leads the others through it.
async fn leads(walk: &Walk, stages: &Stages) {
    let ada = ada();
    let now = unused();
    let name = format!("Quarter review {now}");
    let file = deck(&ada, &name);
    let (code, link) = meeting(&ada, "Quarter review", "open");
    let other = Other::joins(grace(), &code, &[Control::Camera], false);
    let stage = walk.begins(stages, &link).await;
    stage.wait(&format!("seen {}", other.participant)).await;

    picks(&stage).await;
    stage.shot("pick").await;
    stage.click("kind slide").await;
    stage.click("find-file").await;
    stage.write(&name).await;
    stage.wait(&format!("file {name}")).await;
    stage.click(&format!("file {name}")).await;
    stage.pass(Duration::from_millis(400)).await;
    stage.shot("pick-found").await;
    stage.click("confirm").await;
    stage.wait("presented").await;
    stage.wait("at-slide 1").await;
    let page = stage.page().await;
    page.wait("document.querySelector('canvas')").await;
    stage.pass(Duration::from_secs(3)).await;
    stage.shot("leads").await;

    let shown = |id: &str| {
        let read = call(&other.api, "meet.present.get", json!({ "call": other.id }));
        read["presentation"]["view"]["operations"]
            .to_string()
            .contains(id)
    };
    let slides = call(&ada, "office.slide.read", json!({ "id": file }));
    let second = slides["slides"][1]["id"].as_str().unwrap().to_owned();
    stage.click("next-slide").await;
    stage.wait("at-slide 2").await;
    stage
        .until("the others are at the second slide", async || {
            shown(&second).then_some(())
        })
        .await;
    stage.click("slide-notes").await;
    stage.wait("speaker-notes").await;
    stage.pass(Duration::from_secs(1)).await;
    stage.shot("leads-notes").await;
    stage.click("slide-list").await;
    stage.wait("slide 3").await;
    stage.pass(Duration::from_secs(1)).await;
    stage.shot("leads-slides").await;
    stage.click("slide 3").await;
    stage.wait("at-slide 3").await;
    stage.click("previous-slide").await;
    stage.wait("at-slide 2").await;
    stage.click("start-show").await;
    stage.wait("end-show").await;
    stage.pass(Duration::from_secs(3)).await;
    stage.shot("show").await;
    stage.click("presenter-view").await;
    stage.wait("next-slide-title").await;
    stage.pass(Duration::from_millis(900)).await;
    stage.shot("show-presenter").await;
    stage.click("end-show").await;
    stage.wait("start-show").await;
    stage.click("stop-file").await;
    stage.wait_gone("presented").await;
    let read = call(&ada, "meet.present.get", json!({ "call": other.id }));
    assert!(read["presentation"].is_null(), "{read}");
    call(&ada, "rtc.call.end", json!({ "call": other.id }));
    call(&ada, "drive.file.trash", json!({ "id": file }));
    stage.close();
}

/// Ada looks at what Grace presents: led, by herself, and led again. Then she presents instead.
async fn follows(walk: &Walk, stages: &Stages) {
    let ada = ada();
    let host = grace();
    let now = unused();
    let (open, own) = (format!("Lake plans {now}"), format!("Lake budget {now}"));
    let file = deck(&host, &open);
    let mine = deck(&ada, &own);
    let everyone = json!({ "id": file, "subject": { "kind": "members" }, "role": "viewer" });
    call(&host, "drive.access.grant", everyone);
    let (code, link) = meeting(&host, "Lake plans", "open");
    let other = Other::joins(host.clone(), &code, &[Control::Camera], false);
    let of = |more: Value| {
        let mut input = json!({ "call": other.id });
        input
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        input
    };
    call(&host, "meet.present.start", of(json!({ "file": file })));
    let session: Value = ada.get("/workspace-api/session").unwrap();
    // Whoever may take over is a host.
    let cohost = json!({
        "meeting": call(&host, "meet.meeting.get", json!({ "code": code }))["meeting"]["id"],
        "user": session["principal"]["user"]["id"],
        "role": "cohost",
    });
    call(&host, "meet.host.delegate", cohost);
    let stage = walk.begins(stages, &link).await;
    stage.wait("presented").await;
    let page = stage.page().await;
    page.wait("document.querySelector('canvas')").await;
    stage.pass(Duration::from_secs(3)).await;
    stage.shot("follows").await;
    // The notes are for the presenter alone.
    let notes = "document.querySelector('[data-u-comp=slide-speaker-notes-display]')";
    let drawn = format!("const it = {notes}; return it ? getComputedStyle(it).display : 'none'");
    assert_eq!(page.run(&drawn).await, "none");
    // The presenter turns a slide, and the others see it turned.
    let slides = call(&host, "office.slide.read", json!({ "id": file }));
    let third = slides["slides"][2]["id"].as_str().unwrap();
    let turned = json!({
        "id": "slide.operation.set-active-slide",
        "params": { "unitId": file, "subUnitId": third },
    });
    let view = json!({ "file": file, "operation": turned });
    call(&host, "meet.present.view", of(view));
    page.wait(&format!("location.hash.includes('{third}')"))
        .await;
    stage.pass(Duration::from_secs(2)).await;
    stage.shot("follows-turned").await;
    stage.click("look-around").await;
    stage.wait("follow-presenter").await;
    stage.pass(Duration::from_millis(500)).await;
    stage.shot("looks-around").await;
    stage.click("follow-presenter").await;
    stage.wait("look-around").await;
    // Ada goes on with the same file, from where Grace was, and Grace takes it back.
    stage.click("take-over").await;
    stage.wait("at-slide 3").await;
    stage.pass(Duration::from_millis(900)).await;
    stage.shot("took-over").await;
    let back = json!({ "file": file, "takeover": true });
    call(&host, "meet.present.start", of(back));
    stage.wait("look-around").await;
    // One presents something else instead, and is told before whose place that takes.
    picks(&stage).await;
    stage.wait("takes-over").await;
    stage.click("find-file").await;
    stage.write(&own).await;
    stage.click(&format!("file {own}")).await;
    stage.pass(Duration::from_millis(400)).await;
    stage.shot("takes-over").await;
    stage.click("confirm").await;
    stage.wait("at-slide 1").await;
    let read = call(&host, "meet.present.get", of(json!({})));
    assert_eq!(read["presentation"]["file"]["id"], mine.as_str(), "{read}");

    // A file the others may see only as it is presented, and only look at.
    let shut = deck(&host, &format!("Lake offers {now}"));
    let start = json!({ "file": shut, "followerRights": "view_only" });
    call(&host, "meet.present.start", of(start));
    stage.wait("only-in-browser").await;
    stage.pass(Duration::from_millis(600)).await;
    stage.shot("elsewhere").await;
    browsed();
    stage.click("present-in-browser").await;
    stage.pass(Duration::from_millis(300)).await;
    let opened = browsed();
    assert!(opened.iter().any(|it| it.contains(&code)), "{opened:?}");
    call(&host, "rtc.call.end", json!({ "call": other.id }));
    stage.wait("over meet.ended.ended").await;
    for (whose, file) in [(&host, &file), (&host, &shut), (&ada, &mine)] {
        call(whose, "drive.file.trash", json!({ "id": file }));
    }
    stage.close();
}

/// Ada has her agent explain the deck: it speaks slide by slide, is silent for a while, goes on, and stops.
async fn lectures(walk: &Walk, stages: &Stages) {
    if !stand_in::known() {
        return println!("lectures needs stand-in models");
    }
    let ada = ada();
    let name = format!("Autumn outlook {}", unused());
    let file = deck(&ada, &name);
    let (code, link) = meeting(&ada, "Autumn outlook", "open");
    let other = Other::joins(grace(), &code, &[Control::Camera], false);
    let stage = walk.begins(stages, &link).await;
    stage.wait(&format!("seen {}", other.participant)).await;
    stand_in::lasts(4000);
    picks(&stage).await;
    stage.click("find-file").await;
    stage.write(&name).await;
    stage.click(&format!("file {name}")).await;
    stage.click("lecture").await;
    stage.wait("lecture-hears").await;
    stage.pass(Duration::from_millis(400)).await;
    stage.shot("pick-lecture").await;
    stage.click("confirm").await;
    stage.wait("presented").await;
    stage.wait("narrating").await;
    let page = stage.page().await;
    page.wait("document.querySelector('canvas')").await;
    stage.pass(Duration::from_secs(2)).await;
    stage.shot("lecture").await;
    let told = || {
        let read = call(&other.api, "meet.present.get", json!({ "call": other.id }));
        read["presentation"]["narration"]["lecture"].clone()
    };
    assert_eq!(told(), "playing");
    stage.click("pause-lecture").await;
    stage.wait("lecture-paused").await;
    stage.pass(Duration::from_millis(500)).await;
    stage.shot("lecture-paused").await;
    assert_eq!(told(), "paused");
    stage.click("resume-lecture").await;
    stage.wait("narrating").await;
    stage.click("stop-narration").await;
    stage.wait("start-lecture").await;
    assert!(told().is_null());
    // About one slide alone.
    stage.click("narrate").await;
    stage.wait("narrating").await;
    stand_in::lasts(0);
    call(&ada, "rtc.call.end", json!({ "call": other.id }));
    call(&ada, "drive.file.trash", json!({ "id": file }));
    stage.close();
}

pub fn main() {
    play(async move |stages| {
        let only = std::env::args().skip(1).find(|it| !it.starts_with('-'));
        let runs = |name: &str| {
            only.as_ref()
                .is_none_or(|only| name.contains(only.as_str()))
        };
        for walk in [
            Walk {
                look: "google:light",
                language: Language::Chinese,
            },
            Walk {
                look: "slack:dark",
                language: Language::English,
            },
        ] {
            if runs("leads") {
                leads(&walk, stages).await;
                println!("leads ... ok");
            }
            if runs("lectures") {
                lectures(&walk, stages).await;
                println!("lectures ... ok");
            }
            if runs("follows") {
                follows(&walk, stages).await;
                println!("follows ... ok");
            }
        }
    });
}
