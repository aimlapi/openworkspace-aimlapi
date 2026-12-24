//! Reporting, Backup and restore: the last restore with what it applied again and passed over, the release of its
//! hold, and the journal of revocations. Backups themselves are taken on the server's machine.

use crate::common::*;
use ows_api::{
    Capability,
    workspace::{
        JournalCheck, JournalCheckInput, JournalCheckOutput as Journal, RestoreGet, RestoreRelease,
        RestoreReleaseInput,
        restore_get::{AppliedItem as Step, Problem, Restore as Report},
    },
};

pub struct Restore;
impl Made for Restore {
    fn new(_: &mut Window, _: &mut Context<Board<Self>>) -> Self {
        Self
    }
}

impl Sheet for Restore {
    type Read = (Option<Report>, Journal);
    const FOLLOWS: &'static [&'static str] = &["workspace.restore"];

    fn read(&self, _: &Route, _: &App) -> Reading<Self::Read> {
        reading(|api| {
            // Nothing is answered where nothing was ever restored, which the capability's description leaves out.
            let report = api.call_value(RestoreGet::ID, &Value::Null)?;
            let report = serde_json::from_value(report).unwrap_or_default();
            Ok((report, api.call::<JournalCheck>(&JournalCheckInput {})?))
        })
    }
    fn title(&self, _: Option<&Self::Read>, cx: &App) -> SharedString {
        cx.text("admin.restore.title")
    }
    fn lead(&self, cx: &App) -> Option<SharedString> {
        Some(cx.text("admin.restore.lead"))
    }
    fn draw(
        board: &Board<Self>,
        (report, journal): &Self::Read,
        _: &mut Window,
        cx: &mut Context<Board<Self>>,
    ) -> Body {
        let mut parts = match report {
            Some(report) => draw_report(board, report, cx),
            None => {
                let how = "ows backup --to /backups/nightly --key-file /etc/workspace/backup.key";
                let last = block(cx.text("admin.restore.last"), None, vec![], cx)
                    .child(cx.text("admin.restore.never"))
                    .child(quiet(cx.text("admin.restore.howToBackUp"), cx))
                    .child(copied("backup-command", how, cx));
                vec![last.into_any_element()]
            }
        };
        parts.push(draw_journal(journal, cx));
        Body::Parts(parts)
    }
}
fn problem_words(problem: &Problem, cx: &App) -> SharedString {
    let entry = |id: &str, seq: i64| with(id, "seq", seq.to_string(), cx);
    match (problem.kind.as_str(), problem.seq, problem.from, problem.to) {
        ("unreadable", ..) => cx.text("admin.restore.problem.unreadable"),
        ("gap", _, Some(from), Some(to)) if from == to => {
            entry("admin.restore.problem.missing", from)
        }
        ("gap", _, Some(from), Some(to)) => {
            let given = [("from", from.into()), ("to", to.into())];
            cx.text_with("admin.restore.problem.gap", &given)
        }
        ("signature", Some(seq), ..) => entry("admin.restore.problem.signature", seq),
        ("chain", Some(seq), ..) => {
            let given = [("seq", seq.into()), ("previous", (seq - 1).into())];
            cx.text_with("admin.restore.problem.chain", &given)
        }
        _ => problem.message.clone().into(),
    }
}
/// What an entry of the journal asked for. A report from before the parts were kept says it in the server's words.
fn step_words(step: &Step, cx: &App) -> SharedString {
    let Some(action) = &step.action else {
        return step.summary.clone().into();
    };
    let given = step.parameters.clone().unwrap_or_default();
    // Every name an action may lack has words that stand for it.
    let everyone = cx.text("admin.notices.kind.organization").to_string();
    let unknown = cx.text("admin.operations.unknown").to_string();
    let missing = match action.as_str() {
        "access" => Some(("subject", everyone)),
        "event" => Some(("subject", unknown)),
        "delegation" => Some(("place", unknown)),
        _ => None,
    };
    let mut given: Vec<(&str, _)> = given
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str().into()))
        .collect();
    if let Some((name, words)) = &missing
        && !given.iter().any(|(known, _)| known == name)
    {
        given.push((name, words.as_str().into()));
    }
    let id = format!("admin.restore.action.{action}");
    if cx.language().text_if(&id).is_none() {
        return step.summary.clone().into();
    }
    cx.text_with(&id, &given)
}
fn problems(problems: &[Problem], cx: &App) -> Parts {
    let problems = problems.iter();
    let problems = problems.map(|problem| {
        note("warning", problem_words(problem, cx), Tone::Bad, cx).into_any_element()
    });
    problems.collect()
}
fn draw_report(board: &Board<Restore>, report: &Report, cx: &mut Context<Board<Restore>>) -> Parts {
    let is_held = report.state == "held";
    let words = if is_held {
        cx.text(if report.apart.is_some() {
            "admin.restore.heldApart"
        } else {
            "admin.restore.held"
        })
    } else {
        let when = report.released_at.unwrap_or(report.restored_at);
        let by = report.released_by.as_deref().unwrap_or_default();
        let by = Known::person(by, cx).to_string();
        let given = [
            ("when", cx.long(when as i64).to_string().into()),
            ("who", by.into()),
        ];
        cx.text_with("admin.restore.released", &given)
    };
    let mut actions = vec![];
    if is_held {
        let id = report.id.clone();
        let release = press_first("release", "admin.restore.release", cx)
            .disabled(board.busy)
            .on_click(cx.listener(move |board, _, window, cx| {
                let words = (
                    cx.text("admin.restore.release"),
                    cx.text("admin.restore.releaseConfirm"),
                    cx.text("admin.restore.releaseNow"),
                );
                let id = id.clone();
                board.sure(words, true, "ui.saved", window, cx, move |api| {
                    api.call::<RestoreRelease>(&RestoreReleaseInput { id: id.clone() })
                });
            }));
        actions.push(release.into_any_element());
    }
    let apart = match &report.apart {
        Some(apart) => match &apart.address {
            Some(address) => address.clone().into(),
            None => cx.text("admin.restore.yes"),
        },
        None => cx.text("admin.restore.no"),
    };
    let journal = if report.journal.source.is_some() {
        counted(
            "admin.restore.journalRead",
            report.journal.read as usize,
            cx,
        )
    } else {
        cx.text("admin.restore.noJournal")
    };
    let invalidated = report.invalidated.iter().map(|(what, count)| {
        let what = cx.text(&format!("admin.restore.invalidated.{what}"));
        let given = [("label", what.into()), ("count", (*count).into())];
        cx.text_with("admin.restore.itemCount", &given).to_string()
    });
    let invalidated: Vec<_> = invalidated.collect();
    let mut rows = vec![
        (
            cx.text("admin.restore.restoredAt"),
            when(Some(report.restored_at), cx),
        ),
        (
            cx.text("admin.restore.backup"),
            format!(
                "{} ({})",
                when(Some(report.backup.taken_at), cx),
                report.backup.id
            )
            .into(),
        ),
        (cx.text("admin.restore.apart"), apart),
        (cx.text("admin.restore.journal"), journal),
        (
            cx.text("admin.restore.invalidated"),
            invalidated.join(", ").into(),
        ),
    ];
    if report.apart.is_some() {
        rows.push((
            cx.text("admin.restore.paused"),
            report.paused.to_string().into(),
        ));
    }
    let tone = if is_held { Tone::Look } else { Tone::Good };
    let last = block(cx.text("admin.restore.last"), None, actions, cx)
        .child(note("info", words, tone, cx))
        .child(facts(rows, cx))
        .children(problems(&report.journal.problems, cx))
        .into_any_element();
    let applied = draw_steps(
        "admin.restore.applied",
        "admin.restore.noneApplied",
        &report.applied,
        false,
        cx,
    );
    let passed = draw_steps(
        "admin.restore.passedOver",
        "admin.restore.nonePassedOver",
        &report.passed_over,
        true,
        cx,
    );
    vec![last, applied, passed]
}
fn draw_steps(title: &str, none: &str, steps: &[Step], reasons: bool, cx: &App) -> AnyElement {
    let mut columns = vec![
        ("admin.restore.seq", Some(70.)),
        ("admin.restore.when", Some(170.)),
        ("admin.restore.what", None),
    ];
    if reasons {
        columns.push(("admin.restore.why", None));
    }
    let rows = steps.iter().map(|step| {
        let mut row = vec![
            words(step.seq.to_string()),
            words(when(Some(step.at), cx)),
            two(step_words(step, cx), step.r#type.clone(), cx),
        ];
        if reasons {
            let known = step.skipped.as_ref();
            let known =
                known.and_then(|why| cx.language().text_if(&format!("admin.restore.skip.{why}")));
            let why = known.unwrap_or_else(|| step.reason.clone().unwrap_or_default().into());
            row.push(words(why));
        }
        row
    });
    let rows: Vec<_> = rows.collect();
    let card = block(cx.text(title), None, vec![], cx);
    if rows.is_empty() {
        return card.child(quiet(cx.text(none), cx)).into_any_element();
    }
    card.child(table(heads(&columns, cx), rows, cx))
        .into_any_element()
}
fn draw_journal(journal: &Journal, cx: &App) -> AnyElement {
    let card = block(cx.text("admin.restore.journalTitle"), None, vec![], cx);
    let Some(target) = &journal.target else {
        let words = cx.text("admin.restore.journalNone");
        return card
            .child(note("info", words, Tone::Plain, cx))
            .into_any_element();
    };
    let entries = if journal.readable {
        journal.entries.to_string().into()
    } else {
        cx.text("admin.restore.journalElsewhere")
    };
    let mut rows = vec![
        (cx.text("admin.restore.journalWhere"), target.clone().into()),
        (cx.text("admin.restore.journalEntries"), entries),
    ];
    if let Some(last) = journal.last.as_ref().filter(|_| journal.readable) {
        let given = [
            ("seq", last.seq.into()),
            ("when", when(Some(last.at), cx).to_string().into()),
        ];
        let words = cx.text_with("admin.restore.journalLastEntry", &given);
        rows.push((cx.text("admin.restore.journalLast"), words));
    }
    let whole = (journal.readable && journal.problems.is_empty()).then(|| {
        note(
            "check_circle",
            cx.text("admin.restore.journalWhole"),
            Tone::Good,
            cx,
        )
    });
    card.child(facts(rows, cx))
        .children(whole)
        .children(problems(&journal.problems, cx))
        .into_any_element()
}
