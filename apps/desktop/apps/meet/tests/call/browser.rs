//! A call between this client and the workspace's own page, in the installed Chrome (`scripts/desktop-call.ts`): each sees the other's
//! camera and screen and hears them, and this client comes back to it after its network was away.
//!
//! It takes what the other walks take, and besides them `OWS_CALLS_MEDIA`, the port of the media service, with the
//! packages of the repository installed for Playwright.

#[path = "network.rs"]
mod network;

use super::*;
use network::Media;
use ows_calls::engine::Track;
use ows_meet::call::Desk;
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{Receiver, channel},
};

/// How many seconds the network is away: about as long as it takes to go to another one, and close to the 30 for which
/// the server keeps somebody's place.
const BREAKS: [u64; 2] = [8, 20];

/// Grace, in a browser.
struct Page {
    child: Child,
    asks: ChildStdin,
    says: Receiver<Value>,
}
impl Drop for Page {
    fn drop(&mut self) {
        let _ = writeln!(self.asks, "{}", json!({ "act": "close" }));
        let began = Instant::now();
        while matches!(self.child.try_wait(), Ok(None)) {
            if began.elapsed() > Duration::from_secs(10) {
                let _ = self.child.kill();
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}
impl Page {
    /// `through` is the way it takes to the workspace, where that is another than the straight one.
    fn new(place: &Workspace, tour: &mut Tour, h264: bool, through: Option<&Relay>) -> Self {
        let script =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../scripts/desktop-call.ts");
        let mut command = Command::new("node");
        command
            .args(["--experimental-strip-types", "--no-warnings"])
            .arg(script)
            .arg(&place.to)
            .arg(Workspace::cookies().join("grace.cookie"));
        if !h264 {
            command.arg("without-h264");
        }
        if let Some(way) = through {
            let way = way.address.at("");
            command.arg(format!("through={}", way.trim_start_matches("http://")));
        }
        let command = command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut child = command.spawn().expect("Node, for the page");
        let (tell, says) = channel();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        std::thread::spawn(move || {
            for line in lines.map_while(Result::ok) {
                let _ = tell.send(serde_json::from_str(&line).unwrap_or(Value::Null));
            }
        });
        let page = Self {
            asks: child.stdin.take().unwrap(),
            child,
            says,
        };
        page.hears(tour);
        page
    }
    /// Waits for what the page says, while the client goes on.
    fn hears(&self, tour: &mut Tour) -> Value {
        let began = Instant::now();
        loop {
            if let Ok(said) = self.says.try_recv() {
                assert!(said["error"].is_null(), "the page: {said}");
                return said["answer"].clone();
            }
            assert!(
                began.elapsed() < Duration::from_secs(60),
                "the page says nothing"
            );
            tour.pass(Duration::from_millis(50));
        }
    }
    fn does(&mut self, tour: &mut Tour, input: Value) -> Value {
        writeln!(self.asks, "{input}").unwrap();
        self.hears(tour)
    }
    /// What it says of its own connection.
    fn notice(&mut self, tour: &mut Tour) -> Value {
        self.state(tour)["notice"].clone()
    }
    fn state(&mut self, tour: &mut Tour) -> Value {
        self.does(tour, json!({ "act": "state" }))
    }
    fn shot(&mut self, tour: &mut Tour, name: &str) {
        if let Some(folder) = std::env::var_os("OWS_PICTURES") {
            let path = PathBuf::from(folder).join(format!("page-{name}.png"));
            self.does(tour, json!({ "act": "shot", "path": path }));
        }
    }
    /// Pictures arrive at the page and are shown there, and go on: how many in a second, and what they are.
    fn sees(&mut self, tour: &mut Tour, screen: bool) -> Value {
        let find = |state: &Value| {
            let shown = state["shown"].as_array().unwrap().iter();
            let mut shown = shown.filter(|it| it["who"] != "Grace Hopper" || it["screen"] == true);
            let found = shown.find(|it| it["screen"] == screen && it["frames"].as_u64() > Some(0));
            found.cloned()
        };
        let began = Instant::now();
        loop {
            let before = self.state(tour);
            if let Some(before) = find(&before) {
                tour.pass(Duration::from_secs(1));
                let now = self.state(tour);
                let shown = find(&now).unwrap_or_default();
                let frames = |it: &Value| it["frames"].as_u64().unwrap_or_default();
                if frames(&shown) > frames(&before) + 3 {
                    // It begins with few pictures: how many there are is counted once it goes on.
                    tour.pass(Duration::from_secs(4));
                    let count = |state: Value| {
                        let received = state["received"].as_array().unwrap().iter();
                        let arrived = received.filter_map(|it| it["arrived"].as_u64()).sum();
                        let shown = find(&state).unwrap_or_default();
                        (frames(&shown), arrived)
                    };
                    let early: (u64, u64) = count(self.state(tour));
                    let began = Instant::now();
                    tour.pass(Duration::from_secs(2));
                    let late = count(self.state(tour));
                    let rate = |late: u64, early| {
                        let more = late.saturating_sub(early) as f64;
                        (more / began.elapsed().as_secs_f64()).round()
                    };
                    let size = &shown["width"];
                    let received = now["received"].as_array().unwrap().iter();
                    let mut received = received.filter(|it| it["kind"] == "video");
                    let wire = received.find(|it| &it["width"] == size).cloned();
                    return json!({
                        "shown in a second": rate(late.0, early.0),
                        "arrived in a second": rate(late.1, early.1),
                        "width": size, "height": shown["height"],
                        "codec": wire.unwrap_or_default()["codec"],
                    });
                }
            }
            let state = &before["received"];
            assert!(
                began.elapsed() < Duration::from_secs(30),
                "the page sees nothing: {state}"
            );
            tour.pass(Duration::from_millis(300));
        }
    }
    /// How much louder it was in a second than silence is.
    fn loudness(&mut self, tour: &mut Tour) -> f64 {
        let energy = |state: Value| {
            let received = state["received"].as_array().unwrap().clone();
            let heard = received.iter().filter(|it| it["kind"] == "audio");
            heard.filter_map(|it| it["energy"].as_f64()).sum::<f64>()
        };
        let before = energy(self.state(tour));
        tour.pass(Duration::from_secs(1));
        energy(self.state(tour)) - before
    }
}

/// A track of Grace's as this client has it.
fn track(tour: &mut Tour, source: Source) -> Arc<dyn Track> {
    tour.until("a track of the other one", |cx| {
        let room = Desk::of(cx).read(cx).room.clone()?;
        let mut all = room.read(cx).media.remote.iter();
        all.find(|it| it.producer.source == source)?.track.clone()
    })
}
/// Counts the pictures that arrive here in a second, and says how large they are.
fn seen(tour: &mut Tour, source: Source) -> (usize, (u32, u32)) {
    let track = track(tour, source);
    let began = Instant::now();
    loop {
        let (told, frames) = channel();
        let told = std::sync::Mutex::new(told);
        let watch = track.watch(Box::new(move |frame| {
            let _ = told.lock().unwrap().send((frame.width, frame.height));
        }));
        watch.fit(1280);
        tour.pass(Duration::from_secs(1));
        let all: Vec<_> = frames.try_iter().collect();
        if all.len() > 3 {
            return (all.len(), *all.last().unwrap());
        }
        assert!(
            began.elapsed() < Duration::from_secs(30),
            "no pictures of {source:?} arrive"
        );
    }
}
/// The loudest of a second of what arrives from Grace's microphone.
fn loudest(tour: &mut Tour) -> f32 {
    let track = track(tour, Source::Microphone);
    let mut most = 0_f32;
    for _ in 0..20 {
        tour.pass(Duration::from_millis(50));
        most = most.max(track.level());
    }
    most
}
/// Ends the call. Whether the client is the only one left in it, and is not asked, is a matter of who was faster.
fn leaves(tour: &mut Tour) {
    tour.click("leave");
    tour.pass(Duration::from_millis(600));
    if tour.sees("end-for-all") {
        tour.click("end-for-all");
    }
    tour.wait_gone("leave");
}
fn both_hear(tour: &mut Tour, page: &mut Page) {
    let began = Instant::now();
    loop {
        // The one here pauses between two tones.
        let (there, here) = (page.loudness(tour), loudest(tour));
        if there > 0.001 && here > 0.01 {
            println!("sound: energy {there:.4} at the page, level {here:.3} here");
            return;
        }
        assert!(
            began.elapsed() < Duration::from_secs(30),
            "{there} there, {here} here"
        );
    }
}

fn with_the_page(h264: bool) {
    let Some(mut place) = Workspace::known() else {
        return;
    };
    let Some(media) = std::env::var("OWS_CALLS_MEDIA").ok() else {
        return;
    };
    let way = Media::to(
        place.to.trim_start_matches("http://"),
        media.parse().unwrap(),
    );
    place.relay = Relay::to(&way.workspace);
    let (code, link) = meeting(&place.api("ada"), "Garden plan", "open");
    let mut tour = place.tour("browser", "google:light", Language::English, SIZE);
    let mut page = Page::new(&place, &mut tour, h264, None);
    enter(&mut tour, &link);
    tour.wait("join");
    tour.click("microphone");
    tour.click("camera");
    tour.wait("seen myself");
    tour.click("join");
    tour.wait("camera on");
    page.does(&mut tour, json!({ "act": "join", "code": code }));

    // Each sees and hears the other.
    let there = page.sees(&mut tour, false);
    println!("Ada's camera at the page: {there}");
    let (frames, size) = seen(&mut tour, Source::Camera);
    println!("Grace's camera here: {frames} pictures in a second, {size:?}");
    both_hear(&mut tour, &mut page);
    tour.pass(Duration::from_millis(1500));
    tour.shot("cameras");
    page.shot(&mut tour, "cameras");
    let sent = page.state(&mut tour)["sent"].clone();
    println!("Grace sends: {sent}");

    // Her screen here, and then Ada's there.
    page.does(&mut tour, json!({ "act": "share" }));
    let (frames, size) = seen(&mut tour, Source::Screen);
    println!("Grace's screen here: {frames} pictures in a second, {size:?}");
    tour.pass(Duration::from_millis(1500));
    tour.shot("screen");
    page.does(&mut tour, json!({ "act": "stopSharing" }));
    tour.pass(Duration::from_millis(1000));
    tour.click("share");
    tour.click("share screen");
    tour.wait("confirm");
    tour.click("confirm");
    tour.wait("presenting");
    let there = page.sees(&mut tour, true);
    println!("Ada's screen at the page: {there}");
    page.shot(&mut tour, "screen");
    tour.click("stop-sharing");
    tour.wait_gone("presenting");

    // The network of this computer is away for some seconds. It is the same call afterwards.
    let call = |tour: &mut Tour| {
        let room = tour.update(|_, cx| Desk::of(cx).read(cx).room.clone().unwrap());
        tour.update(|_, cx| room.read(cx).id().map(str::to_owned))
    };
    let (before, reconnecting) = (call(&mut tour), "notice meet.call.media.reconnecting");
    for seconds in BREAKS {
        place.relay.cut();
        way.cut(true);
        tour.wait(reconnecting);
        tour.pass(Duration::from_secs(seconds));
        assert!(tour.sees(reconnecting), "given up within {seconds} s");
        tour.shot(&format!("away-{seconds}"));
        way.cut(false);
        place.relay.mend();
        let began = Instant::now();
        tour.wait_gone(reconnecting);
        println!(
            "away for {seconds} s, back in the call after {:?}",
            began.elapsed()
        );
        page.sees(&mut tour, false);
        seen(&mut tour, Source::Camera);
        both_hear(&mut tour, &mut page);
        println!(
            "heard and seen again, by a measure of some seconds, after {:?}",
            began.elapsed()
        );
        assert_eq!(call(&mut tour), before);
    }
    tour.shot("back");
    page.shot(&mut tour, "back");

    page.does(&mut tour, json!({ "act": "leave" }));
    leaves(&mut tour);
}

#[test]
#[ignore = "needs a workspace with a media service, and Chrome"]
fn a_call_with_the_page() {
    with_the_page(true);
}
/// What the page itself does when its network is away as long as this client's is above, to compare the two by.
#[test]
#[ignore = "needs a workspace with a media service, and Chrome"]
fn the_page_without_its_network() {
    let (Some(place), Ok(media)) = (Workspace::known(), std::env::var("OWS_CALLS_MEDIA")) else {
        return;
    };
    let way = Media::to(
        place.to.trim_start_matches("http://"),
        media.parse().unwrap(),
    );
    let relay = Relay::to(&way.workspace);
    let (code, link) = meeting(&place.api("ada"), "Garden plan", "open");
    let mut tour = place.tour("browser-away", "google:light", Language::English, SIZE);
    enter(&mut tour, &link);
    tour.wait("join");
    tour.click("camera");
    tour.wait("seen myself");
    tour.click("join");
    tour.wait("camera on");
    for seconds in BREAKS {
        let mut page = Page::new(&place, &mut tour, true, Some(&relay));
        page.does(&mut tour, json!({ "act": "join", "code": code }));
        page.sees(&mut tour, false);
        relay.cut();
        way.cut(true);
        for _ in 0..seconds {
            tour.pass(Duration::from_secs(1));
        }
        println!(
            "the page after {seconds} s without a network: {}",
            page.notice(&mut tour)
        );
        way.cut(false);
        relay.mend();
        tour.pass(Duration::from_secs(10));
        println!("10 s after it is back: {}", page.notice(&mut tour));
        page.shot(&mut tour, &format!("away-{seconds}"));
        page.does(&mut tour, json!({ "act": "leave" }));
    }
    leaves(&mut tour);
}
/// The server has to know what every device can receive, and the camera is sent anew in what all of them can.
#[test]
#[ignore = "needs a workspace with a media service, and Chrome"]
fn a_call_with_a_page_without_h264() {
    with_the_page(false);
}
