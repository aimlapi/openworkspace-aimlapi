//! "Signing in and security": the person's own passkeys, password and second step, and the browsers in which they may
//! open protected files. The workspace takes a new way of signing in from its own page alone, so that no other program
//! can bring one in: what is added or replaced opens there, and what is there is seen, renamed and removed here.

use gpui::{AnyElement, App, AppContext, Context, IntoElement, SharedString, Window, prelude::*};
use ows_api::identity::{
    AccountGet, AccountGetInput, AccountGetOutput as Account, BrowserList, BrowserListInput,
    PasskeyRemove, PasskeyRemoveInput, PasskeyRename, PasskeyRenameInput, PasswordRemove,
    PasswordRemoveInput, SecondstepDisable, SecondstepDisableInput, account_get::Passkey,
    browser_list::Browser,
};
use ows_client::{CallError, api::Answer};
use ows_ui::{
    Entry, Named, Route, When, Words,
    board::{Board, Body, Reading, Sheet, also, asking, reading, with},
    cards::{Tone, block, front, line, lines, note, state},
    form::Form,
    parts::{Parts, button, quiet},
    workspace::open_in_browser,
};

pub fn entry() -> Entry {
    ows_ui::texts::add(
        include_str!("../texts/en.json"),
        include_str!("../texts/zh-CN.json"),
    );
    Entry {
        id: "security",
        name: "security.title",
        module: "identity",
        routes: &["security"],
        pinned: false,
        page: |window, cx| Box::new(cx.new(|cx| Board::new(window, cx, |_, _| Security))),
    }
}

struct Security;
struct Read {
    /// Nothing for an account that signs in another way, such as through the organization's own directory.
    account: Option<Account>,
    browsers: Option<Vec<Browser>>,
}
type Page = Board<Security>;

fn text(id: &str, cx: &App) -> SharedString {
    cx.text(&format!("security.{id}"))
}
fn at_browsers(id: &str, cx: &App) -> SharedString {
    cx.text(&format!("security.browsers.{id}"))
}
/// A moment of the workspace as a date and a time, and its date alone.
fn moment(ms: f64, cx: &App) -> SharedString {
    cx.long(ms as i64)
}
fn date(ms: impl Into<Option<f64>>, cx: &App) -> SharedString {
    let ms = ms.into();
    ms.map(|ms| cx.clock().date(ms as i64).into())
        .unwrap_or_default()
}
/// What an account without a way in of the workspace's own is refused is no failure of the page.
fn if_any<T>(answer: Answer<T>) -> Answer<Option<T>> {
    match answer {
        Ok(answer) => Ok(Some(answer)),
        Err(CallError::Refused(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

impl Sheet for Security {
    type Read = Read;
    const FOLLOWS: &'static [&'static str] = &["identity."];

    fn read(&self, _: &Route, _: &App) -> Reading<Read> {
        reading(|api| {
            let browsers = if_any(api.call::<BrowserList>(&BrowserListInput {}))?;
            Ok(Read {
                account: if_any(api.call::<AccountGet>(&AccountGetInput {}))?,
                browsers: browsers.map(|found| found.browsers),
            })
        })
    }
    fn title(&self, _: Option<&Read>, cx: &App) -> SharedString {
        text("title", cx)
    }
    fn lead(&self, cx: &App) -> Option<SharedString> {
        Some(text("lead", cx))
    }
    fn tab_of<'a>(&self, _: &'a Route) -> &'a str {
        ""
    }
    fn draw(_: &Page, read: &Read, _: &mut Window, cx: &mut Context<Page>) -> Body {
        let mut parts = vec![];
        match &read.account {
            Some(account) => {
                parts.extend(account.bound_to.as_ref().map(|provider| {
                    let id = "security.boundTo";
                    let words = with(id, "provider", provider, cx);
                    note("info", words, Tone::Plain, cx).into_any_element()
                }));
                parts.push(draw_passkeys(&account.passkeys, cx));
                parts.push(draw_password(account, cx));
                parts.push(draw_second_step(account, cx));
                let words = cx.text("security.onlyOnPage");
                parts.push(quiet(words, cx).into_any_element());
            }
            None => {
                let words = text("notOwn", cx);
                parts.push(note("info", words, Tone::Plain, cx).into_any_element());
            }
        }
        parts.push(draw_browsers(read.browsers.as_deref(), cx));
        Body::Parts(parts)
    }
}

fn draw_passkeys(passkeys: &[Passkey], cx: &mut Context<Page>) -> AnyElement {
    let rows = passkeys.iter().map(|passkey| {
        let id = passkey.id.clone();
        let created = with("security.created", "date", date(passkey.created_at, cx), cx);
        let used = passkey.used_at.map(|at| {
            let date = date(at, cx);
            with("security.lastUsed", "date", date, cx)
        });
        let under = match used {
            Some(used) => format!("{created} \u{b7} {used}").into(),
            None => created,
        };
        let (one, other) = (passkey.clone(), passkey.clone());
        let rename = button(SharedString::from(format!("rename-{id}")))
            .label(text("rename", cx))
            .on_click(cx.listener(move |board, _, window, cx| rename(board, &one, window, cx)))
            .named(format!("rename {}", passkey.name));
        let remove = button(SharedString::from(format!("remove-{id}")))
            .label(text("remove", cx))
            .on_click(cx.listener(move |board, _, window, cx| {
                let name = other.name.clone();
                let words = (
                    with("security.removeOf", "name", name, cx),
                    cx.text("security.passkeyLead"),
                    text("remove", cx),
                );
                let input = PasskeyRemoveInput {
                    id: other.id.clone(),
                };
                let said = "security.passkeyGone";
                board.sure(words, true, said, window, cx, move |api| {
                    api.call::<PasskeyRemove>(&input)
                });
            }))
            .named(format!("remove {}", passkey.name));
        let back = vec![rename.into_any_element(), remove.into_any_element()];
        line(
            Some(front("key", cx)),
            passkey.name.clone(),
            Some(under),
            back,
            cx,
        )
        .into_any_element()
    });
    let mut rows: Parts = rows.collect();
    if rows.is_empty() {
        let none = cx.text("security.noPasskeys");
        rows.push(line(None, none, None, vec![], cx).into_any_element());
    }
    let create = in_browser("passkey", "security.createPasskey", cx);
    block(
        text("passkeys", cx),
        Some(text("passkeysLead", cx)),
        vec![create],
        cx,
    )
    .child(lines(rows, cx))
    .into_any_element()
}
/// What the workspace takes from its own page alone.
fn in_browser(id: &'static str, label: &str, cx: &mut Context<Page>) -> AnyElement {
    also(id, label, cx, |_, _, cx| {
        open_in_browser(&Route::of(["security"]), cx);
    })
}
fn rename(board: &mut Page, passkey: &Passkey, window: &mut Window, cx: &mut Context<Page>) {
    let id = passkey.id.clone();
    let form = Form::new(window, cx, |form| {
        form.line("name", "security.passkeyName", &passkey.name)
            .needed();
    });
    let ask = asking("security.rename", "ui.save", cx);
    board.ask(ask, form, "ui.saved", window, cx, move |api, given| {
        api.call::<PasskeyRename>(&PasskeyRenameInput {
            id: id.clone(),
            name: given.text("name"),
        })
    });
}

fn draw_password(account: &Account, cx: &mut Context<Page>) -> AnyElement {
    let has = account.password.is_some();
    let label = if has {
        "security.changePassword"
    } else {
        "security.choosePassword"
    };
    let mut actions = vec![in_browser("password", label, cx)];
    if has {
        let label = "security.removePassword";
        actions.push(also("no-password", label, cx, |board, window, cx| {
            let words = (
                text("removePassword", cx),
                cx.text("security.passwordLead"),
                text("removePassword", cx),
            );
            let said = "security.passwordGone";
            board.sure(words, true, said, window, cx, |api| {
                api.call::<PasswordRemove>(&PasswordRemoveInput {})
            });
        }));
    }
    let changed = account.password.as_ref().map(|password| {
        let date = date(password.changed_at, cx);
        with("security.passwordChangedOn", "date", date, cx)
    });
    let said = changed.unwrap_or_else(|| text("noPassword", cx));
    block(text("password", cx), Some(said), actions, cx).into_any_element()
}
fn draw_second_step(account: &Account, cx: &mut Context<Page>) -> AnyElement {
    let (said, action) = match &account.second_step {
        Some(step) => {
            let given = [
                ("date", date(step.since, cx).to_string().into()),
                ("count", step.recovery_codes_left.unwrap_or_default().into()),
            ];
            let said = cx.text_with("security.twoStepOn", &given);
            let label = "security.turnOff";
            let off = also("second-step-off", label, cx, |board, window, cx| {
                let words = (
                    cx.text("security.stepOffTitle"),
                    cx.text("security.stepOffLead"),
                    text("turnOff", cx),
                );
                let said = "security.stepOff";
                board.sure(words, true, said, window, cx, |api| {
                    api.call::<SecondstepDisable>(&SecondstepDisableInput {})
                });
            });
            (said, Some(off))
        }
        // The step belongs to a password: a passkey proves both at once.
        None if account.password.is_none() => (text("twoStepNeedsPassword", cx), None),
        None => {
            let set_up = in_browser("second-step", "security.setUpStep", cx);
            (text("twoStepOff", cx), Some(set_up))
        }
    };
    let actions = action.into_iter().collect();
    block(text("twoStep", cx), Some(said), actions, cx).into_any_element()
}
fn draw_browsers(browsers: Option<&[Browser]>, cx: &mut Context<Page>) -> AnyElement {
    let manage = also("browsers", "security.manageBrowsers", cx, |_, _, cx| {
        open_in_browser(&Route::of(["security"]), cx);
    });
    let part = |actions, cx: &App| {
        block(
            at_browsers("title", cx),
            Some(at_browsers("lead", cx)),
            actions,
            cx,
        )
    };
    let Some(browsers) = browsers else {
        let none = quiet(at_browsers("unavailable", cx), cx);
        return part(vec![], cx).child(none).into_any_element();
    };
    if browsers.is_empty() {
        let none = quiet(at_browsers("none", cx), cx);
        return part(vec![], cx).child(none).into_any_element();
    }
    let rows = browsers.iter().map(|browser| {
        let given = [
            ("name", browser.name.clone().into()),
            ("system", browser.system.clone().into()),
        ];
        let name = cx.text_with("security.browsers.name", &given);
        let has = |state: &str| browser.approvals.iter().any(|one| one.state == state);
        let (words, tone) = if let Some(at) = browser.revoked_at {
            let date = moment(at, cx);
            let words = with("security.browsers.revoked", "date", date, cx);
            (words, Tone::Plain)
        } else if has("approved") {
            (at_browsers("approved", cx), Tone::Good)
        } else if has("pending") {
            (at_browsers("waiting", cx), Tone::Look)
        } else {
            (at_browsers("notApproved", cx), Tone::Plain)
        };
        let key = at_browsers(
            if browser.hardware {
                "hardware"
            } else {
                "software"
            },
            cx,
        );
        let date = moment(browser.verified_at, cx);
        let verified = with("security.browsers.verified", "date", date, cx);
        let under = format!("{key} \u{b7} {verified}");
        let back = vec![state(words, tone, cx).into_any_element()];
        line(
            Some(front("computer", cx)),
            name,
            Some(under.into()),
            back,
            cx,
        )
        .into_any_element()
    });
    let rows: Parts = rows.collect();
    part(vec![manage], cx)
        .child(lines(rows, cx))
        .child(quiet(cx.text("security.browsersInBrowser"), cx))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    #[test]
    fn texts_are_complete() {
        ows_ui::texts::check(
            include_str!("../texts/en.json"),
            include_str!("../texts/zh-CN.json"),
            &[include_str!("lib.rs")],
            &["security."],
        );
    }
}
