//! The person's own page of signing in and security. The walk that changes something needs a workspace that keeps the
//! accounts itself, and the password of the account in `OWS_TOUR_PASSWORD`: a made-up one, for this walk alone.

mod support;

use ows_shell::testing::tour;
use ows_ui::{Language, Route, tour::Tour};
use sha1::{Digest, Sha1};
use std::time::{Duration, SystemTime};
use support::Walk;

const PASSWORD: &str = "OWS_TOUR_PASSWORD";

fn page(name: &str, look: &str, language: Language) -> Option<Tour> {
    let entries = vec![ows_admin::security()];
    let mut tour = tour(name, look, language, (1360., 860.), entries)?;
    let route = Route::parse("#/security", "").expect("an address");
    tour.update(|window, cx| ows_ui::open(route, window, cx));
    tour.wait("password");
    Some(tour)
}
fn copied(tour: &mut Tour) -> String {
    let copied = tour.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    copied.expect("something copied")
}

/// The code a phone would show now for a key, as RFC 6238 says.
fn code(key: &str) -> String {
    let (mut bits, mut held, mut secret) = (0_u32, 0, vec![]);
    for letter in key.bytes().filter(u8::is_ascii_alphanumeric) {
        let value = match letter.to_ascii_uppercase() {
            letter @ b'A'..=b'Z' => letter - b'A',
            digit => digit - b'2' + 26,
        };
        bits = bits << 5 | u32::from(value);
        held += 5;
        if held >= 8 {
            held -= 8;
            secret.push((bits >> held) as u8);
            bits &= (1 << held) - 1;
        }
    }
    let now = SystemTime::UNIX_EPOCH.elapsed().expect("a clock").as_secs();
    secret.resize(64, 0);
    let padded = |with: u8| secret.iter().map(|byte| byte ^ with).collect::<Vec<_>>();
    let inner = Sha1::new().chain_update(padded(0x36));
    let inner = inner.chain_update((now / 30).to_be_bytes()).finalize();
    let sum = Sha1::new().chain_update(padded(0x5c)).chain_update(inner);
    let sum = sum.finalize();
    let at = usize::from(sum[19] & 15);
    let four = [sum[at] & 127, sum[at + 1], sum[at + 2], sum[at + 3]];
    format!("{:06}", u32::from_be_bytes(four) % 1_000_000)
}

fn security((look, language): (&str, Language)) {
    let Some(mut tour) = page("own-security", look, language) else {
        return;
    };
    tour.later("page");
    tour.step("password", "confirm", "password");
    tour.click("cancel");
    tour.wait_gone("confirm");
    tour.scroll("password", 600.);
    tour.later("rest");
    tour.click("passkey");
    let opened = tour.opened();
    assert!(
        opened.iter().any(|address| address.contains("#/security")),
        "{opened:?}"
    );
}
walks!(own, security);

fn changes((look, language): (&str, Language)) {
    let Ok(password) = std::env::var(PASSWORD) else {
        return;
    };
    let Some(mut tour) = page("own-changes", look, language) else {
        return;
    };
    tour.later("page");
    // Two that differ are told apart here, and a wrong one by the workspace.
    let new = format!("{password} again");
    tour.click("password");
    tour.fill("current", "not the password");
    tour.fill("new", &new);
    tour.fill("again", &password);
    tour.click("confirm");
    tour.wait("problem");
    tour.shot("differ");
    tour.fill("again", &new);
    tour.click("confirm");
    tour.pass(Duration::from_millis(1500));
    tour.shot("wrong");
    tour.fill("current", &password);
    tour.agree();
    tour.settle("changed");
    // The second step: the key, the code a phone makes of it, and the codes for the day the phone is lost.
    tour.step("second-step", "step-key", "key");
    tour.click("step-key");
    let key = copied(&mut tour);
    tour.click("code");
    tour.fill("code", "000000");
    tour.click("confirm");
    tour.wait("problem");
    tour.shot("wrong-code");
    tour.fill("code", &code(&key));
    tour.click("confirm");
    tour.wait("done");
    tour.shot("codes");
    tour.click("copy-secret");
    assert!(copied(&mut tour).lines().count() >= 8);
    tour.click("done");
    tour.wait_gone("done");
    tour.wait("second-step-off");
    tour.settle("on");
    tour.step("second-step-off", "confirm", "off");
    tour.agree();
    tour.wait("second-step");
    tour.step("no-password", "confirm", "no-password");
    tour.click("cancel");
    tour.wait_gone("confirm");
}
walks!(own_changes, changes);
