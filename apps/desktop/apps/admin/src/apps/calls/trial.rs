//! Beside the business phone's lines: how one of them does. What the provider's server last said, what to look at
//! where a call failed, and a number to try it with, which Meet calls after showing it once more.

use super::phone::{Outcome, Profile, configure};
use crate::common::*;

pub struct Trial {
    line: String,
    number: Entity<Form>,
}
impl Trial {
    pub fn new(line: String, window: &mut Window, cx: &mut App) -> Self {
        let number = Form::new(window, cx, |form| {
            let format = form.app().text("admin.phone.format");
            form.line("number", "admin.phone.testNumber", "")
                .hint(format)
                .needed()
                .help("admin.phone.charge");
        });
        Self { line, number }
    }
}

/// What to look at, of what the provider answered: the codes with a letter are a provider's own.
fn guidance(outcome: &Outcome) -> &'static str {
    if outcome.media_error {
        return "admin.phone.incompatible";
    }
    match outcome.detail.as_deref() {
        Some("D60") => return "admin.phone.verification",
        Some("D13") => return "admin.phone.country",
        Some("D38") => return "admin.phone.outboundProfile",
        Some("D35" | "D51") => return "admin.phone.identity",
        Some("D24" | "D7") => return "admin.phone.budget",
        Some("D1" | "D2" | "D3" | "D22") => return "admin.phone.limit",
        _ => {}
    }
    match outcome.status {
        Some(402) => "admin.phone.budget",
        Some(401 | 407) => "admin.phone.credentials",
        Some(403) => "admin.phone.rejected",
        Some(404 | 484) => "admin.phone.destination",
        Some(415 | 488) => "admin.phone.incompatible",
        Some(486 | 600) => "admin.phone.busy",
        _ => "admin.phone.unreachable",
    }
}
fn code(outcome: &Outcome, cx: &App) -> SharedString {
    let status = outcome.status.filter(|status| *status != 0);
    let words = [
        status.map(|status| format!("SIP {status}")),
        outcome.detail.clone().filter(|detail| !detail.is_empty()),
        Some(when(Some(outcome.at), cx).to_string()),
    ];
    let words: Vec<_> = words.into_iter().flatten().collect();
    words.join(" \u{b7} ").into()
}

impl Sheet for Trial {
    type Read = Profile;
    const FOLLOWS: &'static [&'static str] = &["rtc.phone."];

    fn read(&self, _: &Route, _: &App) -> Reading<Profile> {
        reading(|api| Ok(Profile::read(api)?.unwrap_or_default()))
    }
    fn title(&self, read: Option<&Profile>, _: &App) -> SharedString {
        let line = read.and_then(|profile| profile.line(&self.line));
        line.map(|line| line.set.name.clone().into())
            .unwrap_or_default()
    }
    fn draw(
        board: &Board<Self>,
        profile: &Profile,
        _: &mut Window,
        cx: &mut Context<Board<Self>>,
    ) -> Body {
        let Some(line) = profile.line(&board.sheet.line) else {
            return Body::Parts(vec![]);
        };
        let (set, health) = (&line.set, &line.health);
        let check = also("probe", "admin.phone.checkSip", cx, probe);
        let answer = health.probe.as_ref().map(|probe| {
            if probe.status.is_some_and(|status| status != 0) {
                words(code(probe, cx))
            } else {
                let time = when(Some(probe.at), cx);
                words(with("admin.phone.noResponse", "time", time, cx))
            }
        });
        let registration = health
            .registration
            .as_ref()
            .filter(|_| !set.recipient.is_empty())
            .map(|said| {
                let way = cx.text("admin.phone.register");
                quiet(format!("{way} \u{b7} {}", code(said, cx)), cx)
            });
        let signal = block(
            cx.text("admin.phone.probe"),
            Some(cx.text("admin.phone.noDial")),
            vec![check],
            cx,
        )
        .children(answer)
        .children(registration);
        let next = match &health.failure {
            Some(failure) => {
                let said = format!("{}\n{}", code(failure, cx), cx.text(guidance(failure)));
                note("warning", said, Tone::Look, cx)
            }
            None => {
                let steps = cx.text(&format!("admin.phone.{}Steps", set.provider));
                note("info", steps, Tone::Plain, cx)
            }
        };
        let mut parts = vec![signal.into_any_element(), next.into_any_element()];
        if !set.recipient.is_empty() {
            let mut coming = block(cx.text("admin.phone.incoming"), None, vec![], cx).child(words(
                with("admin.phone.receiveTest", "number", &set.number, cx),
            ));
            if set.auth != "register" {
                coming = coming
                    .child(quiet(cx.text("admin.phone.target"), cx))
                    .child(copied(
                        "target",
                        super::connect::target_of(profile, set),
                        cx,
                    ));
            }
            parts.push(coming.into_any_element());
        }
        if set.callers.contains(&profile.me) {
            let try_it = also("preview", "admin.phone.preview", cx, preview);
            let calls = block(cx.text("admin.phone.outgoing"), None, vec![], cx)
                .child(board.sheet.number.clone())
                .child(row().child(try_it));
            parts.push(calls.into_any_element());
        }
        Body::Parts(parts)
    }
}
/// Asks the provider's server for a sign of life. Nobody is called.
fn probe(board: &mut Board<Trial>, window: &mut Window, cx: &mut Context<Board<Trial>>) {
    let Some(profile) = board.read.ready() else {
        return;
    };
    let mut input = profile.now();
    (input.check, input.probe) = (Some(true), Some(board.sheet.line.clone()));
    let work = move |api: &Api| configure(api, &input);
    board.act_then(window, cx, work, |_, _, _, _| {});
}
/// Meet shows the number and with which one it calls, and the person begins the call there.
fn preview(board: &mut Board<Trial>, window: &mut Window, cx: &mut Context<Board<Trial>>) {
    let given = board.sheet.number.update(cx, |form, cx| form.given(cx));
    if let Some(given) = given {
        let route = Route::of(["meet", "phone"])
            .with("line", board.sheet.line.clone())
            .with("number", given.text("number"));
        open(route, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::{Outcome, guidance};

    #[test]
    fn a_providers_own_code_says_more_than_the_status() {
        let outcome = |status, detail: &str| Outcome {
            status: Some(status),
            detail: Some(detail.to_owned()),
            ..Default::default()
        };
        assert_eq!(guidance(&outcome(403, "D13")), "admin.phone.country");
        assert_eq!(guidance(&outcome(403, "")), "admin.phone.rejected");
        assert_eq!(guidance(&outcome(0, "")), "admin.phone.unreachable");
        let media = Outcome {
            media_error: true,
            ..outcome(200, "")
        };
        assert_eq!(guidance(&media), "admin.phone.incompatible");
    }
}
