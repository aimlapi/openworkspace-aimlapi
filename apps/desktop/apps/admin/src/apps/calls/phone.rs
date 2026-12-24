//! Apps, Calls, Business phone: who has an extension, the lines to the public network with what they may do, and
//! whether they work. The workspace takes all of it at once, by the revision it was read in, so every change here
//! sends the whole with the one part changed.

use super::{Calls, connect, trial::Trial};
use crate::common::*;
use gpui_component::switch::Switch;
use ows_api::{
    Capability,
    rtc::{
        PhoneConfigure, PhoneConfigureInput, PhoneSettings,
        phone_configure::{Extension, Line as Set},
    },
};
use ows_ui::workspace::open_link;
use serde::Deserialize;
use serde_json::json;
use std::collections::BTreeSet;

const SAVED: &str = "admin.phone.saved";
/// The refusals of a workspace whose phone is not this person's to see. Anything else is a failure to be told.
const UNSHOWN: [&str; 2] = ["forbidden", "not_found"];
/// The first extension that is given, and those that begin like a number for emergencies.
const FIRST: u32 = 1001;
const EMERGENCY: [&str; 6] = ["110", "112", "119", "120", "911", "999"];

/// What the workspace says of its phone.
#[derive(Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Profile {
    /// Whether the deployment has the service at all, whether it answers, and whether it reaches the public network.
    pub installed: bool,
    pub ready: bool,
    pub sip: bool,
    pub enabled: bool,
    pub revision: i64,
    /// For how many days the history of calls is kept.
    pub retention: i64,
    pub extensions: Vec<Extension>,
    pub lines: Vec<Line>,
    pub usage: Vec<Usage>,
    /// Who asked.
    #[serde(rename = "self")]
    pub me: String,
    /// The networks a provider may call from.
    pub sources: Vec<String>,
    pub address: String,
    pub bind: String,
    pub tls_bind: String,
}
/// A number with its connection to a provider, and how it does.
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Line {
    #[serde(flatten)]
    pub set: Set,
    pub registered: Option<bool>,
    pub health: Health,
}
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Health {
    pub probe: Option<Outcome>,
    pub registration: Option<Outcome>,
    pub failure: Option<Outcome>,
}
#[derive(Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Outcome {
    pub at: f64,
    pub media_error: bool,
    pub status: Option<i64>,
    pub detail: Option<String>,
}
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
pub struct Usage {
    pub line: String,
    pub revision: i64,
    pub incoming: bool,
    pub calls: i64,
    pub seconds: f64,
    pub latest: Option<f64>,
}

impl Profile {
    /// None where the person has no part in it.
    pub fn read(api: &Api) -> Answer<Option<Self>> {
        match api.call_value(PhoneSettings::ID, &json!({})) {
            Ok(said) => Ok(Some(taken(said)?)),
            Err(CallError::Refused(refused)) if UNSHOWN.contains(&refused.code.as_str()) => {
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }
    /// All of it as it stands, to be sent with one part changed.
    pub fn now(&self) -> PhoneConfigureInput {
        PhoneConfigureInput {
            revision: self.revision,
            enabled: self.enabled,
            extensions: self.extensions.clone(),
            retention: self.retention,
            lines: self.lines.iter().map(|line| line.set.clone()).collect(),
            ..Default::default()
        }
    }
    pub fn line(&self, id: &str) -> Option<&Line> {
        self.lines.iter().find(|line| line.set.id == id)
    }
    /// The next extension nobody has.
    fn free(taken: &BTreeSet<String>) -> String {
        let mut numbers = (FIRST..).map(|number| number.to_string());
        let free = |number: &String| {
            !taken.contains(number) && !EMERGENCY.iter().any(|begin| number.starts_with(begin))
        };
        numbers.find(free).unwrap_or_default()
    }
}
/// What the workspace describes only as the phone's information.
fn taken(said: Value) -> Answer<Profile> {
    serde_json::from_value(said).map_err(|error| CallError::Unreadable(error.to_string()))
}
pub fn configure(api: &Api, input: &PhoneConfigureInput) -> Answer<()> {
    api.call::<PhoneConfigure>(input).map(|_| ())
}

/// Someone who has or had an extension.
pub fn person(id: &str, cx: &App) -> SharedString {
    let person = Known::of(cx).people.get(id);
    person
        .map(|person| person.name.clone().into())
        .unwrap_or_else(|| cx.text("admin.phone.former"))
}
pub fn people<'a>(ids: impl IntoIterator<Item = &'a String>, cx: &App) -> String {
    let names = ids.into_iter().map(|id| person(id, cx).to_string());
    names.collect::<Vec<_>>().join(", ")
}
/// What stands together: the numbers of one connection share its server and its account.
pub fn connection(line: &Set) -> &str {
    line.connection.as_deref().unwrap_or(&line.id)
}

pub fn extensions(
    window: &mut Window,
    cx: &mut Context<Board<Calls>>,
) -> Entity<Records<Extension>> {
    let edit = on_one(cx, ask_number);
    let remove = on_one(cx, remove_extension);
    cx.new(|cx| {
        Records::<Extension>::new(
            |one| one.user.clone(),
            |api, _| {
                let profile = Profile::read(api)?.unwrap_or_default();
                Ok(profile.extensions.into())
            },
            window,
            cx,
        )
        .column("admin.organization.name", |one, cx| person(&one.user, cx))
        .drawn(|one, cx| {
            let known = Known::of(cx).people.get(&one.user);
            let picture = known.and_then(|known| known.picture.as_ref());
            who(&one.user, &person(&one.user, cx), picture, None, cx)
        })
        .column("admin.phone.extension", |one, _| one.number.clone().into())
        .searched("ui.search", window, cx)
        .act("number", "edit", "admin.phone.changeNumber", edit)
        .act("remove", "delete", "admin.phone.remove", remove)
        .says(
            "call",
            "admin.phone.noExtensions",
            Some("admin.phone.intro"),
        )
        .follows(&["rtc.phone."], cx)
    })
}

/// Turns the phone on, or off after asking: that ends every call at once.
fn turn(on: bool, board: &mut Board<Calls>, window: &mut Window, cx: &mut Context<Board<Calls>>) {
    let Some(profile) = profile(board) else {
        return;
    };
    let input = PhoneConfigureInput {
        enabled: on,
        terminate: (!on).then_some(true),
        ..profile.now()
    };
    let work = move |api: &Api| configure(api, &input);
    if on {
        return board.act(SAVED, window, cx, work);
    }
    let words = (
        cx.text("admin.phone.stop"),
        cx.text("admin.phone.disconnect"),
        cx.text("admin.phone.confirmStop"),
    );
    board.sure(words, true, SAVED, window, cx, work);
}
pub fn profile(board: &Board<Calls>) -> Option<Profile> {
    board.read.ready()?.phone.clone()
}

/// Who has an extension. A new one gets the next number that is free.
pub fn ask_extensions(
    board: &mut Board<Calls>,
    window: &mut Window,
    cx: &mut Context<Board<Calls>>,
) {
    let Some(profile) = profile(board) else {
        return;
    };
    let members = Known::colleagues("", cx);
    let had = profile.extensions.iter().map(|one| one.user.clone());
    let chosen: Vec<_> = had
        .filter(|id| members.iter().any(|member| member.value == *id))
        .collect();
    let form = Form::new(window, cx, |form| {
        form.ticks("members", "admin.phone.members", chosen, members)
            .help("admin.phone.membersHelp");
    });
    let ask = asking("admin.phone.extensions", "admin.phone.save", cx);
    let used = cx.text("admin.phone.inUse");
    board.ask(ask, form, SAVED, window, cx, move |api, given| {
        let chosen = given.many("members");
        let mut input = profile.now();
        input.extensions.retain(|one| chosen.contains(&one.user));
        refuse_used(&profile, &input.extensions, &used)?;
        let mut taken: BTreeSet<_> = input.extensions.iter().map(|x| x.number.clone()).collect();
        for user in chosen {
            if input.extensions.iter().all(|one| one.user != user) {
                let number = Profile::free(&taken);
                taken.insert(number.clone());
                input.extensions.push(Extension { user, number });
            }
        }
        configure(api, &input)
    });
}
/// A line that rings someone or lets them call out needs their extension: the workspace would only say no.
fn refuse_used(profile: &Profile, left: &[Extension], used: &SharedString) -> Answer<()> {
    let has = |id: &String| left.iter().any(|one| one.user == *id);
    let lines = profile.lines.iter().map(|line| &line.set);
    let mut ids = lines.flat_map(|line| {
        let group = line.group.iter().flatten();
        let ringing = Some(&line.recipient).filter(|id| !id.is_empty());
        ringing.into_iter().chain(group).chain(&line.callers)
    });
    if ids.all(has) {
        Ok(())
    } else {
        Err(gone(used.clone()))
    }
}
fn ask_number(
    board: &mut Board<Calls>,
    one: Extension,
    window: &mut Window,
    cx: &mut Context<Board<Calls>>,
) {
    let Some(profile) = profile(board) else {
        return;
    };
    let form = Form::new(window, cx, |form| {
        form.line("number", "admin.phone.extension", &one.number)
            .needed()
            .help("admin.phone.numberHelp");
    });
    let title = with("admin.phone.for", "name", person(&one.user, cx), cx);
    let ask = Ask::new(title, cx.text("admin.phone.save"));
    board.ask(ask, form, SAVED, window, cx, move |api, given| {
        let mut input = profile.now();
        for extension in &mut input.extensions {
            if extension.user == one.user {
                extension.number = given.text("number");
            }
        }
        configure(api, &input)
    });
}
fn remove_extension(
    board: &mut Board<Calls>,
    one: Extension,
    window: &mut Window,
    cx: &mut Context<Board<Calls>>,
) {
    let Some(profile) = profile(board) else {
        return;
    };
    let words = (
        with("admin.phone.for", "name", person(&one.user, cx), cx),
        cx.text("admin.phone.removeLead"),
        cx.text("admin.phone.remove"),
    );
    let used = cx.text("admin.phone.inUse");
    board.sure(words, true, SAVED, window, cx, move |api| {
        let mut input = profile.now();
        input.extensions.retain(|other| other.user != one.user);
        refuse_used(&profile, &input.extensions, &used)?;
        configure(api, &input)
    });
}
fn ask_retention(board: &mut Board<Calls>, window: &mut Window, cx: &mut Context<Board<Calls>>) {
    let Some(profile) = profile(board) else {
        return;
    };
    let form = Form::new(window, cx, |form| {
        let days = Some(profile.retention);
        form.number("days", "admin.phone.retention", days).needed();
    });
    let ask = asking("admin.phone.retention", "admin.phone.save", cx);
    board.ask(ask, form, SAVED, window, cx, move |api, given| {
        let mut input = profile.now();
        input.retention = given.whole("days").unwrap_or(input.retention);
        configure(api, &input)
    });
}

/// What the page says under Business phone.
pub fn draw(board: &Board<Calls>, profile: &Profile, cx: &mut Context<Board<Calls>>) -> Parts {
    let title = cx.text("admin.phone.title");
    if !profile.installed {
        let how = cx.text("admin.phone.install");
        return vec![
            block(title, None, vec![], cx)
                .child(note("info", how, Tone::Plain, cx))
                .into_any_element(),
        ];
    }
    let name = if profile.enabled {
        "admin.phone.on"
    } else {
        "admin.phone.off"
    };
    let switch = Switch::new("phone")
        .checked(profile.enabled)
        .disabled(board.busy || !profile.ready && !profile.enabled)
        .on_click(cx.listener(|board, on: &bool, window, cx| turn(*on, board, window, cx)));
    let switch = row()
        .gap(px(8.))
        .child(quiet(cx.text(name), cx))
        .child(div().relative().child(switch).named("phone"))
        .into_any_element();
    let intro = (profile.ready).then(|| cx.text("admin.phone.intro"));
    let offline = (!profile.ready).then(|| {
        let ask = cx.text("admin.phone.offline");
        note("warning", ask, Tone::Look, cx)
    });
    let mut head = block(title, intro, vec![switch], cx).children(offline);
    if profile.enabled {
        head = head.child(facts(
            vec![
                (
                    cx.text("admin.phone.extensions"),
                    profile.extensions.len().to_string().into(),
                ),
                (
                    cx.text("admin.phone.retention"),
                    profile.retention.to_string().into(),
                ),
            ],
            cx,
        ));
        let keep = also(
            "retention",
            "admin.phone.changeRetention",
            cx,
            ask_retention,
        );
        head = head.child(row().child(keep));
    }
    let mut parts = vec![head.into_any_element()];
    if !profile.enabled {
        return parts;
    }
    let mut seen = BTreeSet::new();
    for line in &profile.lines {
        let id = connection(&line.set);
        if seen.insert(id.to_owned()) {
            parts.push(draw_connection(board, profile, id, cx));
        }
    }
    parts.push(draw_providers(board, profile, cx));
    parts
}
fn draw_providers(
    board: &Board<Calls>,
    profile: &Profile,
    cx: &mut Context<Board<Calls>>,
) -> AnyElement {
    let lead = if profile.sip {
        "admin.phone.lineHint"
    } else {
        "admin.phone.noSip"
    };
    let ready = profile.ready && !profile.extensions.is_empty() && !board.busy;
    let add = |provider: &'static str| {
        press(provider, &format!("admin.phone.{provider}"), cx)
            .icon(symbol("add"))
            .disabled(!ready)
            .on_click(cx.listener(move |board, _, window, cx| {
                connect::add(board, provider, window, cx);
            }))
    };
    let providers = profile.sip.then(|| {
        let each = connect::PROVIDERS.map(add);
        row().flex_wrap().gap(px(8.)).children(each)
    });
    let guides = connect::PROVIDERS.into_iter().filter_map(|provider| {
        let guide = connect::guide(provider)?;
        let name = cx.text(&format!("admin.phone.{provider}"));
        let label = cx.text("admin.phone.guide");
        let id = format!("guide {provider}");
        Some(
            Button::new(SharedString::from(id.clone()))
                .ghost()
                .icon(symbol("open_in_new"))
                .label(format!("{name} \u{b7} {label}"))
                .on_click(move |_, window, cx| open_link(guide, window, cx))
                .named(id),
        )
    });
    let guides = profile
        .sip
        .then(|| row().flex_wrap().gap(px(8.)).children(guides));
    let title = cx.text("admin.phone.lines");
    block(title, Some(cx.text(lead)), vec![], cx)
        .children(providers)
        .children(guides)
        .into_any_element()
}
/// One connection to a provider with its numbers.
fn draw_connection(
    board: &Board<Calls>,
    profile: &Profile,
    id: &str,
    cx: &mut Context<Board<Calls>>,
) -> AnyElement {
    let numbers = profile.lines.iter();
    let numbers: Vec<_> = numbers.filter(|line| connection(&line.set) == id).collect();
    let first = numbers[0];
    let registers = first.set.auth == "register"
        && numbers
            .iter()
            .any(|line| !line.set.paused && !line.set.recipient.is_empty());
    let registration = registers.then(|| {
        let (words, tone) = match first.registered {
            None => ("admin.phone.pending", Tone::Look),
            Some(true) => ("admin.phone.registered", Tone::Good),
            Some(false) => ("admin.phone.failedRegistration", Tone::Bad),
        };
        chip_in(cx.text(words), tone, cx)
    });
    let encrypted = if first.set.secure == Some(true) {
        " + SRTP"
    } else {
        ""
    };
    let transport = first.set.transport.to_uppercase();
    let where_ = format!("{} \u{b7} {transport}{encrypted}", first.set.server);
    let from = first.set.clone();
    let name = SharedString::from(format!("add-number {id}"));
    let more = Button::new(name.clone())
        .icon(symbol("add"))
        .label(cx.text("admin.phone.addNumber"))
        .disabled(board.busy || !profile.ready)
        .on_click(cx.listener(move |board, _, window, cx| {
            connect::add_number(board, from.clone(), window, cx);
        }))
        .named(name);
    let rows = numbers
        .iter()
        .map(|one| draw_line(board, profile, &one.set, cx));
    let title = cx.text(&format!("admin.phone.{}", first.set.provider));
    block(
        title,
        Some(where_.into()),
        vec![more.into_any_element()],
        cx,
    )
    .children(registration.map(|chip| row().child(chip)))
    .child(lines(rows.collect(), cx))
    .into_any_element()
}
fn draw_line(
    board: &Board<Calls>,
    profile: &Profile,
    set: &Set,
    cx: &Context<Board<Calls>>,
) -> AnyElement {
    let id = set.id.clone();
    let mut under = Vec::new();
    if set.paused {
        under.push(cx.text("admin.phone.paused"));
    } else {
        if !set.recipient.is_empty() {
            let ringing = std::iter::once(&set.recipient).chain(set.group.iter().flatten());
            let coming = cx.text("admin.phone.incoming");
            let who = people(ringing, cx);
            let how = heard(profile, &id, true, cx);
            under.push(format!("{coming} \u{2192} {who} \u{b7} {how}").into());
        }
        if !set.callers.is_empty() {
            let callers = counted("admin.phone.authorized", set.callers.len(), cx);
            let how = heard(profile, &id, false, cx);
            under.push(format!("{callers} \u{b7} {how}").into());
        }
    }
    under.extend(used(profile, &id, cx));
    let calls_out = |line: &&Line| !line.set.paused && !line.set.callers.is_empty();
    let outgoing: Vec<_> = profile.lines.iter().filter(calls_out).collect();
    let place = outgoing.iter().position(|line| line.set.id == id);
    let mut tools: Parts = Vec::new();
    if outgoing.len() > 1 {
        match place {
            Some(0) => tools.push(chip_in(cx.text("admin.phone.primary"), Tone::Plain, cx)),
            Some(_) => {
                let label = "admin.phone.makePrimary";
                let line = id.clone();
                let name = format!("primary {}", set.number);
                tools.push(tool(name, "star", label, board, cx, move |board, w, cx| {
                    change(board, w, cx, |input| {
                        // The first line that lets people call out is the one they call with.
                        input.lines.sort_by_key(|one| one.id != line);
                    });
                }));
            }
            None => {}
        }
    }
    let (icon, label) = if set.paused {
        ("play_arrow", "admin.phone.resume")
    } else {
        ("pause", "admin.phone.suspend")
    };
    let line_id = id.clone();
    let name = format!("pause {}", set.number);
    tools.push(tool(name, icon, label, board, cx, move |board, w, cx| {
        change(board, w, cx, |input| {
            for one in &mut input.lines {
                if one.id == line_id {
                    one.paused = !one.paused;
                }
            }
        });
    }));
    if !set.paused {
        let (line_id, label) = (id.clone(), "admin.phone.diagnostics");
        let name = format!("try {}", set.number);
        tools.push(tool(
            name,
            "monitoring",
            label,
            board,
            cx,
            move |board, w, cx| {
                let line = line_id.clone();
                board.beside::<Trial>(line_id.clone(), w, cx, move |w, cx| Trial::new(line, w, cx));
            },
        ));
    }
    let (line_id, label) = (id.clone(), "admin.phone.manage");
    let name = format!("edit {}", set.number);
    tools.push(tool(name, "edit", label, board, cx, move |board, w, cx| {
        connect::edit(board, &line_id, w, cx);
    }));
    let (line_id, label) = (id, "admin.phone.remove");
    let name = format!("remove {}", set.number);
    tools.push(tool(
        name,
        "delete",
        label,
        board,
        cx,
        move |board, w, cx| {
            remove_line(board, &line_id, w, cx);
        },
    ));
    let icon = if set.secure == Some(true) {
        "lock"
    } else {
        "call"
    };
    let title = format!("{} \u{b7} {}", set.name, set.number);
    line(Some(front(icon, cx)), title, under, tools, cx).into_any_element()
}
/// When it last connected someone, in one direction and as it is set now.
fn heard(profile: &Profile, line: &str, incoming: bool, cx: &App) -> SharedString {
    let last = profile.usage.iter().find(|used| {
        used.line == line && used.incoming == incoming && used.revision == profile.revision
    });
    match last.and_then(|used| used.latest) {
        Some(latest) => with("admin.phone.connected", "time", when(Some(latest), cx), cx),
        None => cx.text("admin.phone.unverified"),
    }
}
fn used(profile: &Profile, line: &str, cx: &App) -> Option<SharedString> {
    let rows: Vec<_> = profile.usage.iter().filter(|x| x.line == line).collect();
    if rows.is_empty() {
        return None;
    }
    let minutes = rows.iter().map(|row| row.seconds).sum::<f64>() / 60.;
    let calls = rows.iter().map(|row| row.calls).sum::<i64>();
    let given = [
        ("days", profile.retention.min(30).into()),
        ("count", calls.into()),
        ("minutes", format!("{minutes:.1}").into()),
    ];
    Some(cx.text_with("admin.phone.usage", &given))
}
/// Sends the whole with a part changed.
fn change(
    board: &mut Board<Calls>,
    window: &mut Window,
    cx: &mut Context<Board<Calls>>,
    edit: impl FnOnce(&mut PhoneConfigureInput),
) {
    let Some(profile) = profile(board) else {
        return;
    };
    let mut input = profile.now();
    edit(&mut input);
    board.act(SAVED, window, cx, move |api| configure(api, &input));
}
fn remove_line(
    board: &mut Board<Calls>,
    id: &str,
    window: &mut Window,
    cx: &mut Context<Board<Calls>>,
) {
    let Some(profile) = profile(board) else {
        return;
    };
    let Some(line) = profile.line(id) else {
        return;
    };
    let title = format!("{} \u{b7} {}", line.set.name, line.set.number);
    let words = (
        title.into(),
        cx.text("admin.phone.removeLineLead"),
        cx.text("admin.phone.remove"),
    );
    let mut input = profile.now();
    input.lines.retain(|one| one.id != id);
    board.sure(words, true, SAVED, window, cx, move |api| {
        configure(api, &input)
    });
}

#[cfg(test)]
mod tests {
    use super::{Profile, taken};
    use serde_json::json;
    use std::collections::BTreeSet;

    #[test]
    fn a_new_extension_is_the_next_free_one_and_none_for_emergencies() {
        let taken = |all: std::ops::Range<u32>| -> BTreeSet<String> {
            all.map(|number| number.to_string()).collect()
        };
        assert_eq!(Profile::free(&BTreeSet::new()), "1001");
        assert_eq!(Profile::free(&taken(1001..1005)), "1005");
        assert_eq!(Profile::free(&taken(1001..1100)), "1110");
        assert_eq!(Profile::free(&taken(1001..1120)), "1130");
    }

    #[test]
    fn a_line_keeps_what_is_sent_back_apart_from_how_it_does() {
        let said = json!({
            "installed": true, "revision": 4, "self": "ada",
            "lines": [{ "id": "a", "name": "Front desk", "maxMinutes": 30, "hasPassword": true,
                "registered": false, "health": { "failure": { "at": 5, "status": 403 } } }],
        });
        let profile = taken(said).expect("a profile");
        let line = profile.line("a").expect("the line");
        assert_eq!(line.registered, Some(false));
        assert_eq!(
            line.health.failure.as_ref().and_then(|x| x.status),
            Some(403)
        );
        let sent = serde_json::to_value(profile.now()).expect("an input");
        assert_eq!(sent["lines"][0]["maxMinutes"], 30);
        assert_eq!(sent["lines"][0]["hasPassword"], true);
        assert!(sent["lines"][0].get("health").is_none());
    }
}
