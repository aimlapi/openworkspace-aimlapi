//! A picture of any place of the client, to look at it and to lay it beside the page: `OWS_SCREENS` names a file with
//! a list of `{"name", "route", "clicks"}`, where `route` is the page's own address after the `#`, and `clicks` what
//! is clicked there first. `OWS_LOOKS` are the palettes, `OWS_LANGUAGE` the language, and `OWS_PART=1/4` takes every
//! fourth place. It is a way to look and checks nothing: a place that is not there says so and leaves the next alone.

#[path = "../src/apps.rs"]
mod apps;

use ows_shell::testing::tour;
use ows_ui::{Language, Route, open, tour::Tour};
use std::{env, fs, time::Duration};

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

#[test]
#[ignore = "takes pictures of the places a file names"]
fn of_a_list() {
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
        let Some(mut tour) = tour("screen", look, language, (1440., 900.), apps::all()) else {
            return;
        };
        tour.wait("online");
        settle(&mut tour, 300);
        for screen in list.iter().skip(part - 1).step_by(of) {
            let address = env::var("OWS_TOUR").unwrap_or_default();
            let link = format!("{address}/{}", screen.route);
            let route = Route::parse(&link, &address).expect("a place of the workspace");
            tour.update(|window, cx| open(route, window, cx));
            settle(&mut tour, 700);
            for click in &screen.clicks {
                if let Some(text) = click.strip_prefix("write ") {
                    tour.write(text);
                } else if let Some(name) = tour.first(click) {
                    tour.click(&name);
                } else {
                    println!("{}: no {click} among {:?}", screen.name, tour.names());
                    break;
                }
                settle(&mut tour, 400);
            }
            tour.shot(&screen.name);
        }
    }
}
