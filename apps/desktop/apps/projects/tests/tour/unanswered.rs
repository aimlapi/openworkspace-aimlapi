//! What is shown while the workspace does not answer: each place says so and offers to try again, which works once the
//! workspace is back.

use crate::common::*;
use ows_ui::Route;

#[test]
#[ignore = "needs a workspace that runs"]
fn says_that_nothing_answers() {
    for (look, language) in LOOKS {
        let name = "projects-unanswered";
        let Some((mut tour, relay)) = begin_on_a_line(name, look, language) else {
            return;
        };
        cut(&mut tour, &relay);
        tour.click("card projects");
        again(&mut tour, &relay, "list", "project Atlas launch");
        // What the app asks for as it opens comes by itself.
        tour.wait("new-project");
        tour.wait("my-policies");

        cut(&mut tour, &relay);
        tour.click("project Atlas launch");
        tour.wait("retry");
        settle(&mut tour);
        tour.shot("project");
        relay.mend();
        tour.click("retry");
        // What stands around the project was asked for at the same time.
        tour.wait("section progress");
        reach(&mut tour, "project overview", "retry");
        again(&mut tour, &relay, "parts", "section progress");

        cut(&mut tour, &relay);
        tour.click("share-project");
        again(&mut tour, &relay, "share", "share-person");
        tour.keys("escape");
        tour.wait_gone("share-person");
        section(&mut tour, "communication");
        cut(&mut tour, &relay);
        tour.click("link-chat");
        again(&mut tour, &relay, "to-link", "confirm");
        tour.keys("escape");
        tour.wait_gone("confirm");

        section(&mut tour, "graph");
        cut(&mut tour, &relay);
        tour.click("compare-projects");
        again(&mut tour, &relay, "to-compare", "compare with Atlas site");
        cut(&mut tour, &relay);
        tour.click("compare with Atlas site");
        tour.wait("graph-again");
        settle(&mut tour);
        tour.shot("compared");
        relay.mend();
        tour.click("graph-again");
        tour.wait_gone("graph-again");
        tour.wait("graph-common");
        settle(&mut tour);
        tour.shot("compared-after-all");

        cut(&mut tour, &relay);
        go(&mut tour, Route::of(["projects", "policies"]));
        again(&mut tour, &relay, "policies", "policy-question");
    }
}
