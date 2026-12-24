//! What every walk needs: opening the app, scrolling to a control, and answering a dialog.

use gpui_component::WindowExt;
use ows_client::{Address, Api, Client, testing::Relay};
use ows_shell::testing::{tour, tour_at};
use ows_ui::{Language, Route, tour::Tour};
use serde_json::{Value, json};
use std::time::Duration;

pub const LOOKS: [(&str, Language); 2] = [
    ("slack:light", Language::Chinese),
    ("slack.emerald:dark", Language::English),
];

/// Opens the app in one language and look.
pub fn begin(name: &str, look: &str, language: Language) -> Option<Tour> {
    let mut tour = tour(
        name,
        look,
        language,
        (1360., 860.),
        vec![ows_approvals::entry()],
    )?;
    tour.wait("card approvals");
    tour.click("card approvals");
    tour.wait("awaiting_me");
    Some(tour)
}
/// Opens the client on a way to the workspace that the walk cuts and mends, at the card of the app.
pub fn begin_on_a_line(name: &str, look: &str, language: Language) -> Option<(Tour, Relay)> {
    let (address, cookie) = Tour::at()?;
    let relay = Relay::to(address.strip_prefix("http://").expect("without encryption"));
    let entries = vec![ows_approvals::entry()];
    let by_relay = relay.address.to_string();
    let mut tour = tour_at(
        &by_relay,
        &cookie,
        name,
        look,
        language,
        (1360., 860.),
        entries,
    );
    tour.wait("card approvals");
    Some((tour, relay))
}
pub fn cut(tour: &mut Tour, relay: &Relay) {
    relay.cut();
    tour.wait("offline");
}
/// Takes the picture of a place that got no answer, and presses its own button once the workspace is there again.
pub fn again(tour: &mut Tour, relay: &Relay, shot: &str, shown: &str) {
    tour.wait("retry");
    settle(tour);
    tour.shot(shot);
    relay.mend();
    // Several parts of a page may have got none, and each has its button.
    for _ in 0..8 {
        if !tour.sees("retry") {
            break;
        }
        tour.click("retry");
        settle(tour);
    }
    tour.wait_gone("retry");
    tour.wait(shown);
}
pub fn go(tour: &mut Tour, route: Route) {
    tour.update(|window, cx| ows_ui::open(route, window, cx));
}
pub fn settle(tour: &mut Tour) {
    tour.pass(Duration::from_millis(500));
}

/// A name of its own for what a tour makes.
pub fn of_now(words: &str) -> String {
    let now = std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap();
    format!("{words} {}", now.as_millis())
}
/// Scrolls a pane until something in it can be clicked, clear of the messages in the corner. What is out of sight is
/// not drawn, so it is looked for downwards first and then upwards.
pub fn reach(tour: &mut Tour, pane: &str, name: &str) {
    let within = tour.wait(pane);
    let mut before = None;
    for step in 0..60 {
        if tour.sees(name) {
            let at = tour.wait(name);
            let below = f32::from(at.bottom() - within.bottom()) + 84.;
            let above = f32::from(within.top() - at.top()) + 12.;
            // At an end of the pane nothing moves any more: that is as far as it goes.
            if (below <= 0. && above <= 0.) || before == Some(at) {
                return;
            }
            tour.scroll(pane, if below > 0. { below } else { -above });
            before = Some(at);
        } else {
            tour.scroll(pane, if step < 20 { 300. } else { -300. });
        }
        tour.pass(Duration::from_millis(40));
    }
    panic!("{name} does not come into view: {:?}", tour.names());
}
pub fn press(tour: &mut Tour, pane: &str, name: &str) {
    reach(tour, pane, name);
    tour.click(name);
}
/// Chooses a day for a field of the paper.
pub fn some_day(tour: &mut Tour, name: &str) {
    press(tour, "paper", name);
    settle(tour);
    in_the_month(tour, name);
}
/// Takes a day of the month that a field shows below itself: the third week of a month always has every day.
pub fn in_the_month(tour: &mut Tour, name: &str) {
    let field = tour.wait(name);
    // Low in the window the calendar opens upwards.
    let down = if field.top() > gpui::px(575.) {
        -86.
    } else {
        172.
    };
    tour.click_at(gpui::point(
        field.left() + gpui::px(83.),
        field.top() + gpui::px(down),
    ));
    settle(tour);
}
/// Waits until a dialog stands still: it slides in.
pub fn opens(tour: &mut Tour, name: &str) {
    tour.wait(name);
    settle(tour);
}
/// The first thing on the screen whose name begins so, for what is named after the data.
pub fn first(tour: &mut Tour, begins: &str) -> String {
    for _ in 0..20 {
        settle(tour);
        let shown = tour.names();
        if let Some(found) = shown.into_iter().find(|name| name.starts_with(begins)) {
            return found;
        }
    }
    panic!("nothing begins with {begins}: {:?}", tour.names());
}
/// Presses the button of a dialog that does what it says.
pub fn agree(tour: &mut Tour) {
    opens(tour, "confirm");
    tour.click("confirm");
}
/// Closes what is said in the corners: it covers what stands below it for a while.
pub fn clear(tour: &mut Tour) {
    tour.update(|window, cx| window.clear_notifications(cx));
    settle(tour);
}
/// Opens a button's menu and takes one of its entries.
pub fn pick(tour: &mut Tour, pane: &str, name: &str, label: &str) {
    press(tour, pane, name);
    settle(tour);
    let wanted = format!("choose {label}");
    // A long menu scrolls: what is below its edge is not drawn yet. It is as long as there are templates.
    for _ in 0..60 {
        if tour.sees(&wanted) {
            break;
        }
        let some = tour.first("choose ").expect("an open menu");
        tour.scroll(&some, 200.);
        tour.pass(Duration::from_millis(80));
    }
    settle(tour);
    tour.click(&wanted);
}
/// Whether the workspace has a model to ask.
pub fn has_model() -> bool {
    let (address, cookie) = Tour::at().expect("a workspace that runs");
    let address = Address::parse(&address).expect("OWS_TOUR is an address");
    let api = Api::with_cookie(&Client::default(), address.unencrypted(), &cookie, "en-US");
    let session = api.get::<Value>("/workspace-api/session");
    session.expect("the workspace answers")["modelsConfigured"] == true
}
/// Tells the stand-in for a model, `tests/support/model-stub.mjs` at `OWS_TOUR_MODEL`, what to answer the questions
/// that say `mark`, in this order. False where there is none.
pub fn answers(mark: &str, responses: impl IntoIterator<Item = Value>) -> bool {
    let Ok(model) = std::env::var("OWS_TOUR_MODEL") else {
        return false;
    };
    let responses = responses.into_iter().map(|mut response| {
        response["promptIncludes"] = mark.into();
        response
    });
    let script = json!({ "model": "gpt-4.1", "responses": responses.collect::<Vec<_>>() });
    let address = Address::parse(&model).expect("OWS_TOUR_MODEL is an address");
    let stub = Api::with_cookie(&Client::default(), address.unencrypted(), "", "en-US");
    stub.post::<Value>("/stub/script", &script)
        .expect("the stand-in takes a script");
    true
}
/// A provider that asks for two seconds. The workspace waits and asks again, which leaves time to look at the wait.
pub fn busy() -> Value {
    json!({ "status": 429, "retryAfter": 2 })
}
