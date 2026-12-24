//! The shell, looked at: `OWS_TOUR=… OWS_TOUR_COOKIE=… cargo test -p ows-shell --test tour -- --ignored`.

use gpui::{AppContext, Context, IntoElement, ParentElement, Render, Styled, Window, div, px};
use ows_shell::{
    testing::tour,
    updates::{State, Updates},
};
use ows_ui::{
    Entry, Language, Named, Page, Route, Workspace,
    beside::{self, Beside},
};

/// A place that says its name and the last address it was led to, as an app and as a panel.
struct Plain(&'static str, String);
impl Page for Plain {
    fn go(&mut self, route: &Route, _: &mut Window, cx: &mut Context<Self>) {
        self.1 = route.path.join("/");
        cx.notify();
    }
}
impl Render for Plain {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let name = format!("{} {}", self.0, self.1);
        div()
            .relative()
            .size_full()
            .p(px(16.))
            .child(name.clone())
            .named(name)
    }
}
fn plain() -> Entry {
    Entry {
        id: "plain",
        name: "shell.settings",
        icon: "settings",
        module: "chat",
        routes: &["plain"],
        pinned: true,
        admins: false,
        page: |_, cx| Box::new(cx.new(|_| Plain("app", String::new()))),
    }
}

/// The panel stays beside whatever is open, is drawn wider, gives way where there is no room, and closes.
#[test]
#[ignore = "needs a workspace that runs"]
fn a_panel_beside_the_apps() {
    beside::add(Beside {
        id: "helper",
        name: "shell.settings",
        icon: "settings",
        module: "chat",
        page: |_, cx| Box::new(cx.new(|_| Plain("panel", String::new()))),
    });
    let look = "slack:light";
    let entries = vec![plain()];
    let Some(mut tour) = tour("beside", look, Language::English, (1400., 800.), entries) else {
        return;
    };
    let app = tour.wait("app plain");
    assert!(!tour.sees("panel helper"));
    tour.click("beside helper");
    let panel = tour.wait("panel helper");
    let beside = tour.wait("app plain");
    assert!(beside.right() < panel.left(), "{beside:?} {panel:?}");
    assert!(beside.size.width < app.size.width);
    tour.shot("open");

    // An app asks it something, and it knows where the person is.
    let at = tour.update(|window, cx| {
        beside::ask(Route::of(["helper", "one"]), window, cx);
        Workspace::at(cx).and_then(|at| at.part(0).map(str::to_owned))
    });
    assert_eq!(at.as_deref(), Some("plain"));
    tour.wait("panel helper/one");

    // It stays as it is while the person goes elsewhere.
    tour.update(|window, cx| ows_ui::open(Route::of(["settings", "look"]), window, cx));
    tour.wait("settings look");
    tour.wait("panel helper/one");
    tour.update(|window, cx| ows_ui::open(Route::of(["plain"]), window, cx));
    tour.wait("app plain");

    // Drawn wider, and back with two clicks.
    let before = tour.wait("panel helper/one").size.width;
    tour.take_up("beside-grip");
    tour.carry_by(-120., 0.);
    tour.let_go();
    let wider = tour.wait("panel helper/one").size.width;
    assert!(
        f32::from((wider - before - px(120.)).abs()) < 12.,
        "{before:?} {wider:?}"
    );
    tour.double_click("beside-grip");
    assert_eq!(tour.wait("panel helper/one").size.width, before);

    // Where both have no room it lies over the app.
    tour.resize(860., 700.);
    let panel = tour.wait("panel helper/one");
    let under = tour.wait("app plain");
    assert!(under.right() > panel.left(), "{under:?} {panel:?}");
    tour.shot("narrow");

    // Escape closes it from inside, and its button from anywhere.
    tour.click("panel helper/one");
    tour.keys("escape");
    tour.wait_gone("panel helper/one");
    tour.click("beside helper");
    tour.wait("panel helper/one");
    tour.click("beside helper");
    tour.wait_gone("panel helper/one");
}

fn walk(look: &str, language: Language) {
    let Some(mut tour) = tour("shell", look, language, (1180., 760.), vec![]) else {
        return;
    };
    tour.wait("online");
    tour.click("bell");
    tour.wait("notices");
    tour.shot("notices");
    // It leaves for the page, which this shell has no app for: the list closes, and the address is the browser's.
    tour.click("notices-page");
    tour.wait_gone("notices");
    let gone = tour.opened();
    assert!(
        gone.iter().any(|at| at.ends_with("/notifications")),
        "{gone:?}"
    );
    tour.click("find");
    tour.wait("search-all");
    tour.write("globex");
    tour.wait("found Globex renewal · Demo");
    tour.shot("search");
    tour.keys("escape");
    tour.click("me");
    tour.wait("account-quiet");
    tour.shot("account-menu");
    tour.click("account-quiet");
    tour.wait("quiet");
    tour.shot("quiet");
    tour.keys("escape");
    tour.wait_gone("quiet");
    // Light or dark is chosen in the menu, which stays open for a look at the other.
    let (now, other) = match look.ends_with(":dark") {
        true => ("dark", "light"),
        false => ("light", "dark"),
    };
    tour.click("me");
    tour.wait("account-leave");
    tour.click(&format!("account shell.look.{other}"));
    tour.shot("account-menu-other");
    tour.click(&format!("account shell.look.{now}"));
    tour.keys("escape");
    tour.wait_gone("account-leave");
    // By the keys alone: the person, what disturbs them, the settings.
    tour.click("me");
    tour.wait("account-leave");
    tour.keys("down down down");
    tour.keys("enter");
    tour.wait("settings account");
    tour.shot("look");
    tour.click("settings language");
    tour.shot("language");
    tour.click("settings notices");
    tour.shot("notices-settings");
    tour.click("settings computer");
    tour.shot("computer");
    for (name, state) in [
        ("update-never", State::Never),
        (
            "update-fetching",
            State::Fetching {
                version: "0.3.0".into(),
                part: 42,
            },
        ),
        ("update-failed", State::Failed("shell.update.altered")),
        (
            "update-ready",
            State::Ready {
                version: "0.3.0".into(),
                package: "nowhere".into(),
            },
        ),
    ] {
        tour.update(move |_, cx| Updates::pretend(state, cx));
        tour.shot(name);
    }
    tour.click("settings account");
    tour.shot("account");
    tour.click("sign-out");
    tour.wait("confirm");
    tour.shot("sign-out");
    tour.click("cancel");
    tour.wait_gone("confirm");
}

#[test]
#[ignore = "needs a workspace that runs"]
fn light_in_chinese() {
    walk("slack:light", Language::Chinese);
}

#[test]
#[ignore = "needs a workspace that runs"]
fn dark_in_english() {
    walk("slack.plum:dark", Language::English);
}
