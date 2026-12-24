//! Pictures of any places of the client, to look at them and to lay them beside the page's: `OWS_SCREENS` names a file
//! with a list of `{"name", "route", "clicks"}`, where `route` is the page's own address, `#/tasks`, and `clicks` what
//! is clicked there first, by the names of the tour; `write some words` types and `pass 3` waits, as for a
//! scroll bar to go. `OWS_LOOKS` are the palettes, such as
//! `slack:light,slack:dark`, `OWS_LANGUAGE` the language, and `OWS_PART=1/4` takes every fourth place, so that several
//! go at once. `OWS_NAMES` prints what can be clicked. It checks nothing: a place that is not there says so.

use super::tour;
use gpui_component::WindowExt;
use ows_ui::{Entry, Language, Route, open, tour::Tour};
use std::{env, fs, time::Duration};

/// The page's pictures are taken in a window of the same size.
const SCREEN: (f32, f32) = (1440., 900.);

struct Screen {
    name: String,
    route: String,
    clicks: Vec<String>,
}
impl Screen {
    fn read(value: &serde_json::Value) -> Self {
        let text = |name: &str| value[name].as_str().unwrap_or_default().to_owned();
        let clicks = value["clicks"].as_array().into_iter().flatten();
        Self {
            name: text("name"),
            route: text("route"),
            clicks: clicks
                .filter_map(|click| Some(click.as_str()?.to_owned()))
                .collect(),
        }
    }
}

fn settle(tour: &mut Tour, long: u64) {
    tour.pass(Duration::from_millis(long));
    for _ in 0..40 {
        if !tour.sees("waiting") {
            break;
        }
        tour.pass(Duration::from_millis(100));
    }
    tour.pass(Duration::from_millis(250));
}

/// Takes the pictures of the places that the file of `OWS_SCREENS` names, with the apps of `entries`.
pub fn screens(entries: fn() -> Vec<Entry>) {
    let Ok(list) = env::var("OWS_SCREENS") else {
        return;
    };
    let list = fs::read_to_string(list).expect("the list of places is there");
    let list: Vec<serde_json::Value> = serde_json::from_str(&list).expect("a list of places");
    let list: Vec<_> = list.iter().map(Screen::read).collect();
    let part = env::var("OWS_PART").unwrap_or_else(|_| "1/1".into());
    let (part, of) = part.split_once('/').expect("a part, such as 1/4");
    let (part, of): (usize, usize) = (part.parse().unwrap(), of.parse().unwrap());
    let looks = env::var("OWS_LOOKS").unwrap_or_else(|_| "slack:light,slack:dark".into());
    let language = env::var("OWS_LANGUAGE").unwrap_or_else(|_| "zh-CN".into());
    let language = Language::of([language]);
    for look in looks.split(',') {
        let Some(mut tour) = tour("screen", look, language, SCREEN, entries()) else {
            return;
        };
        tour.wait("online");
        settle(&mut tour, 300);
        for screen in list.iter().skip(part - 1).step_by(of) {
            let address = env::var("OWS_TOUR").unwrap_or_default();
            let link = format!("{address}/{}", screen.route);
            let route = Route::parse(&link, &address).expect("a place of the workspace");
            // What the place before left open, such as a menu or a dialog, is not part of this one.
            tour.update(|window, cx| {
                window.close_all_dialogs(cx);
                window.blur(cx);
            });
            tour.update(|window, cx| open(route, window, cx));
            settle(&mut tour, 700);
            for click in &screen.clicks {
                let named = tour.names().contains(click).then(|| click.clone());
                if let Some(text) = click.strip_prefix("write ") {
                    tour.write(text);
                } else if let Some(seconds) = click.strip_prefix("pass ") {
                    tour.pass(Duration::from_secs(seconds.parse().expect("seconds")));
                } else if let Some(name) = named.or_else(|| tour.first(click)) {
                    tour.click(&name);
                } else {
                    println!("{}: no {click} among {:?}", screen.name, tour.names());
                    break;
                }
                settle(&mut tour, 400);
            }
            if env::var("OWS_NAMES").is_ok() {
                println!("{}: {:?}", screen.name, tour.names());
            }
            tour.shot(&screen.name);
        }
    }
}
