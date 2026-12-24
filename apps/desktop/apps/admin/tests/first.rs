//! The first model of a new workspace, from its connection to the features that use it. It needs a workspace without
//! any connection, and the address of a model's stand-in in `OWS_TOUR_MODEL`.

mod support;

use ows_ui::Language;
use support::{Walk, console};

/// What the stand-in of `tests/support/model-stub.mjs` takes for a key.
const KEY: &str = "stub-key-for-tests";

fn begin((look, language): (&str, Language)) {
    let Ok(model) = std::env::var("OWS_TOUR_MODEL") else {
        return;
    };
    let Some(mut tour) = console("first-model", look, language) else {
        return;
    };
    tour.later("home");
    tour.go("/p/models.ai", "start");
    tour.later("empty");
    tour.step("start", "confirm", "start");
    tour.choose("preset", "self-hosted");
    // An own server has no address that is known.
    tour.click("confirm");
    tour.wait("problem");
    tour.shot("address");
    tour.fill("address", &model);
    tour.fill("key", KEY);
    tour.click("confirm");
    // The model has said a word, and its roles are asked for.
    tour.wait("chat ");
    tour.settle("roles");
    // The next dialog takes the place of this one.
    tour.click("confirm");
    tour.wait("way recommended");
    tour.settle("features");
    tour.agree();
    tour.wait("usage");
    tour.settle("enabled");
    assert!(tour.sees("assistant"));
    tour.go("/p/models.ai/connections", "connect");
    tour.later("connected");
    let test = tour.first("test ").expect("a connection to test");
    tour.click(&test);
    tour.later("tested");
    tour.go("/p/models.ai/features", "search-console");
    tour.later("on");
    tour.go("/p/copilot.settings", "tab members");
    tour.later("assistant");
}
walks!(first_model, begin);
