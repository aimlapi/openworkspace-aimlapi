//! What is shown while the workspace does not answer: each place says so and offers to try again, which works once the
//! workspace is back.

use crate::{common::*, project::new_for_atlas};
use ows_ui::{Route, tour::Tour};

/// Finds the template and opens its paper with Enter. `between` is done right before.
fn write_one(tour: &mut Tour, between: impl FnOnce(&mut Tour)) {
    opens(tour, "find-template");
    tour.click("find-template");
    tour.write("customer");
    tour.wait("template Time with a customer");
    settle(tour);
    between(tour);
    tour.keys("enter");
}

#[test]
#[ignore = "needs a workspace that runs"]
fn says_that_nothing_answers() {
    for (look, language) in LOOKS {
        let name = "approvals-unanswered";
        let Some((mut tour, relay)) = begin_on_a_line(name, look, language) else {
            return;
        };
        cut(&mut tour, &relay);
        tour.click("card approvals");
        again(&mut tour, &relay, "list", "requests");
        // What the app asks for as it opens comes by itself.
        tour.wait("analytics");
        let request = tour.first("request ").expect("a request in the list");

        cut(&mut tour, &relay);
        tour.click(&request);
        again(&mut tour, &relay, "request", "close-request");

        let new = new_for_atlas(&mut tour);
        cut(&mut tour, &relay);
        go(&mut tour, new);
        tour.wait("definitions-again");
        settle(&mut tour);
        tour.shot("definitions");
        relay.mend();
        tour.click("definitions-again");
        tour.wait_gone("definitions-again");
        // Neither the way it goes nor what the project has comes.
        write_one(&mut tour, |tour| cut(tour, &relay));
        again(&mut tour, &relay, "way", "project file Supplier offer.txt");

        go(&mut tour, Route::of(["approvals", "new"]));
        write_one(&mut tour, |_| {});
        tour.wait("paper");
        settle(&mut tour);
        reach(&mut tour, "paper", "link-requests");
        cut(&mut tour, &relay);
        tour.click("link-requests");
        again(&mut tour, &relay, "to-link", "find-request");
        tour.keys("escape");
        tour.wait_gone("find-request");

        cut(&mut tour, &relay);
        go(&mut tour, Route::of(["approvals", "delegations"]));
        again(&mut tour, &relay, "delegations", "agent-approve");
        cut(&mut tour, &relay);
        go(&mut tour, Route::of(["approvals", "analytics"]));
        again(&mut tour, &relay, "analytics", "export");
    }
}

/// These share what the app reads when it opens, so each begins anew.
#[test]
#[ignore = "needs a workspace that runs"]
fn says_that_no_template_came() {
    for (look, language) in LOOKS {
        for (place, shown) in [
            ("templates", "new-template"),
            ("categories", "new-category"),
            ("new", "find-template"),
        ] {
            let name = "approvals-unanswered";
            let Some((mut tour, relay)) = begin_on_a_line(name, look, language) else {
                return;
            };
            cut(&mut tour, &relay);
            go(&mut tour, Route::of(["approvals", place]));
            again(&mut tour, &relay, place, shown);
        }
    }
}
