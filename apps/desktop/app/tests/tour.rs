//! The whole client, looked at: every app of the rail in one window, and the ways from one to another.
//! `OWS_TOUR=… OWS_TOUR_COOKIE=… cargo test -p ows-desktop --test tour -- --ignored`.

#[path = "../src/apps.rs"]
mod apps;

use ows_shell::testing::tour;
use ows_ui::{Language, tour::Tour};
use std::time::Duration;

fn all(look: &str, language: Language, size: (f32, f32)) -> Option<Tour> {
    let mut tour = tour("client", look, language, size, apps::all())?;
    tour.wait("online");
    Some(tour)
}

/// What an app reads when it opens is there.
fn read(tour: &mut Tour) {
    tour.pass(Duration::from_millis(400));
    tour.wait_gone("waiting");
    tour.pass(Duration::from_millis(200));
}

/// Opens every app of "All apps". They are many, so each of the `of` tests takes its part of them.
fn every_app(look: &str, language: Language, part: usize, of: usize) {
    let Some(mut tour) = all(look, language, (1320., 860.)) else {
        return;
    };
    tour.click("app all");
    if part == 0 {
        tour.shot("all");
    }
    let ids: Vec<_> = tour
        .names()
        .iter()
        .filter_map(|name| Some(name.strip_prefix("card ")?.to_owned()))
        // It is the page's alone, and opens there.
        .filter(|id| id != "admin")
        .collect();
    for id in ids.into_iter().skip(part).step_by(of) {
        tour.click("app all");
        tour.click(&format!("card {id}"));
        read(&mut tour);
        tour.shot(&id);
    }
}

/// The ways from one app to another.
fn ways(look: &str, language: Language) {
    let Some(mut tour) = all(look, language, (1320., 860.)) else {
        return;
    };
    tour.click("app all");
    tour.click("card tasks");
    read(&mut tour);
    tour.click("back");
    read(&mut tour);
    tour.shot("back");
    tour.click("forward");
    read(&mut tour);

    // A search result and a notice lead into the app that has the thing.
    for word in ["Globex renewal", "Team handbook", "Grace"] {
        tour.click("find");
        tour.wait("search-all");
        tour.write(word);
        let found = first(&mut tour, "found ", word);
        tour.click(&found);
        tour.wait_gone("search-all");
        read(&mut tour);
        tour.shot(&format!("found-{}", word.to_lowercase().replace(' ', "-")));
    }
    tour.click("bell");
    tour.wait("notices");
    let notice = first(&mut tour, "notice ", "");
    tour.click(&notice);
    tour.wait_gone("notices");
    read(&mut tour);
    tour.shot("noticed");
}

/// The rail as wide as the person wants it: icons alone, a name under each, a name beside each. And the agents' star,
/// which opens the assistant beside any app and takes its whole page back to the side.
fn rail(look: &str, language: Language) {
    let Some(mut tour) = all(look, language, (1320., 860.)) else {
        return;
    };
    read(&mut tour);
    let wide = |tour: &mut Tour| f32::from(tour.wait("app chat").size.width);
    assert_eq!(wide(&mut tour), 66.);
    tour.shot("rail-under");
    let draw = |tour: &mut Tour, by: f32| {
        tour.take_up("rail-edge");
        tour.carry_by(by, 0.);
        tour.let_go();
        tour.hover("find");
    };
    draw(&mut tour, 110.);
    assert!(wide(&mut tour) > 150., "{}", wide(&mut tour));
    tour.shot("rail-beside");
    draw(&mut tour, 900.);
    assert_eq!(wide(&mut tour), 224.);
    tour.click("me");
    tour.wait("account-leave");
    tour.shot("rail-widest-account");
    tour.keys("escape");
    draw(&mut tour, -600.);
    assert_eq!(wide(&mut tour), 36.);
    tour.hover("app calendar");
    tour.pass(Duration::from_millis(900));
    tour.shot("rail-icons");
    // The arrows move it too, and two clicks take it back.
    tour.click("rail-edge");
    tour.keys("right");
    assert!(wide(&mut tour) > 50.);
    tour.double_click("rail-edge");
    assert_eq!(wide(&mut tour), 66.);

    // An app is put on the rail, carried to the head of it, and all is as it was at first.
    tour.click("app all");
    tour.right_click("card tasks");
    tour.click("rail-put");
    tour.wait("app tasks");
    tour.hover("card tasks");
    tour.shot("rail-pin");
    tour.take_up("app tasks");
    let up = tour.wait("app chat").origin.y - tour.wait("app tasks").origin.y;
    tour.carry_by(0., f32::from(up));
    tour.shot("rail-carried");
    tour.let_go();
    assert!(tour.wait("app tasks").origin.y < tour.wait("app chat").origin.y);
    tour.right_click("app tasks");
    tour.wait("rail-reset");
    tour.shot("rail-menu");
    tour.click("rail-reset");
    tour.wait_gone("app tasks");

    // The star is there on every page.
    for place in ["app calendar", "app settings", "app all"] {
        tour.click(place);
        tour.wait("beside copilot");
    }
    tour.click("app calendar");
    read(&mut tour);
    tour.click("beside copilot");
    read(&mut tour);
    tour.shot("star-open");
    tour.click("app all");
    tour.click("card copilot");
    read(&mut tour);
    tour.shot("star-whole");
    tour.click("beside copilot");
    read(&mut tour);
    tour.wait("app all");
    tour.shot("star-back");
}

/// The first thing on the screen whose name begins like this and holds the word, once there is one.
fn first(tour: &mut Tour, begin: &str, word: &str) -> String {
    let mut names = Vec::new();
    for _ in 0..100 {
        names = tour.names();
        if let Some(name) = names
            .iter()
            .find(|name| name.starts_with(begin) && name.contains(word))
        {
            return name.clone();
        }
        tour.pass(Duration::from_millis(80));
    }
    panic!("no {begin}… is on the screen; there are {names:?}");
}

const LIGHT: (&str, Language) = ("slack:light", Language::Chinese);
const DARK: (&str, Language) = ("slack.emerald:dark", Language::English);

macro_rules! tours {
    ($($name:ident: $act:expr;)*) => {$(
        #[test]
        #[ignore = "needs a workspace that runs"]
        fn $name() {
            $act
        }
    )*};
}
tours! {
    apps_light_1: every_app(LIGHT.0, LIGHT.1, 0, 3);
    apps_light_2: every_app(LIGHT.0, LIGHT.1, 1, 3);
    apps_light_3: every_app(LIGHT.0, LIGHT.1, 2, 3);
    apps_dark_1: every_app(DARK.0, DARK.1, 0, 3);
    apps_dark_2: every_app(DARK.0, DARK.1, 1, 3);
    apps_dark_3: every_app(DARK.0, DARK.1, 2, 3);
    ways_light: ways(LIGHT.0, LIGHT.1);
    ways_dark: ways(DARK.0, DARK.1);
    rail_light: rail(LIGHT.0, LIGHT.1);
    rail_dark: rail("slack.plum:dark", DARK.1);
}
