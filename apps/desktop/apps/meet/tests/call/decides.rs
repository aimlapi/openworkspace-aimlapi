//! What a host decides from inside the call: who else is asked to it, whether it is noted who is there, and where the
//! minutes go.

use super::{
    activities::{bring, panel},
    *,
};
use ows_ui::Words;

fn decides(look: &str, language: Language) {
    let Some(place) = Workspace::known() else {
        return;
    };
    let ada = place.api("ada");
    let made = ada
        .call_value(
            "meet.meeting.create",
            &json!({ "title": "Plans for the garden", "access": "open" }),
        )
        .unwrap();
    let text = |name: &str| made["meeting"][name].as_str().unwrap().to_owned();
    let (id, code) = (text("id"), text("code"));
    let grace = Other::joins(place.api("grace"), &code, &[Control::Camera], false);
    let mut tour = place.tour("decides", look, language, SIZE);
    enter(&mut tour, &text("link"));
    tour.click("join");
    tour.wait(&format!("seen {}", grace.participant));

    panel(&mut tour, "people");
    tour.click("add-people");
    tour.wait("invite-external");
    tour.click("external");
    tour.write("gardener@example.com");
    tour.click("invite-external");
    tour.wait("revoke gardener@example.com");
    tour.pass(Duration::from_millis(400));
    tour.shot("invited");
    tour.click("revoke gardener@example.com");
    tour.pass(Duration::from_millis(400));
    if tour.sees("confirm") {
        tour.click("confirm");
    }
    tour.wait_gone("revoke gardener@example.com");

    // Everything is asked of the server, and what it then has is what counts.
    let reads = |tour: &mut Tour, what: &str, capability: &'static str, input: Value, to: Value| {
        let (api, place) = (ada.clone(), what.to_owned());
        tour.until(what, move |_| {
            let read = api.call_value(capability, &input).ok()?;
            let found = read
                .pointer(&place)
                .or_else(|| read.pointer(&format!("/meeting{place}")));
            (found == Some(&to)).then_some(())
        });
    };
    panel(&mut tour, "host");
    bring(&mut tour, "track");
    tour.click("track");
    let attendance = json!({ "meeting": id, "call": grace.id });
    reads(
        &mut tour,
        "/enabled",
        "meet.attendance.get",
        attendance,
        true.into(),
    );
    tour.pass(Duration::from_millis(400));
    tour.shot("tracks");

    let meeting = json!({ "meeting": id });
    let review = "/postMinutes/reviewBeforePost";
    let read = ada.call_value("meet.meeting.get", &meeting).unwrap();
    let was = read.pointer(&format!("/meeting{review}")) == Some(&true.into());
    bring(&mut tour, "review");
    tour.click("review");
    reads(
        &mut tour,
        review,
        "meet.meeting.get",
        meeting.clone(),
        (!was).into(),
    );
    bring(&mut tour, "share-access");
    tour.click("share-access");
    tour.pass(Duration::from_millis(300));
    tour.shot("share-choice");
    let edits = tour.update(|_, cx| cx.text("meet.afterMeeting.shareEditor"));
    tour.click(&format!("choose {edits}"));
    reads(
        &mut tour,
        "/postMinutes/share",
        "meet.meeting.get",
        meeting,
        "editor".into(),
    );
    tour.pass(Duration::from_millis(400));
    tour.shot("minutes");
    end_for_all(&mut tour);
    tour.wait("over meet.ended.ended");
}

#[test]
#[ignore = "needs a workspace with a media service"]
fn a_host_decides_in_the_light() {
    decides("google:light", Language::Chinese);
}
#[test]
#[ignore = "needs a workspace with a media service"]
fn a_host_decides_in_the_dark() {
    decides("slack:dark", Language::English);
}
