//! Apps, Calls, Business phone: a line's dialog. It asks for the connection to the provider, for whom calls ring and
//! who may call out, and says before saving whether the workspace could use it.

use super::{
    Calls,
    phone::{self, Profile, configure, connection, person},
};
use crate::common::*;
use ows_api::rtc::{PhoneConfigureInput, phone_configure::Line as Set};

pub const PROVIDERS: [&str; 3] = ["twilio", "telnyx", "sip"];
const CODECS: [&str; 5] = ["auto", "pcmu", "pcma", "g722", "opus"];

/// How a provider knows the workspace. Only an office's own exchange and a carrier's plain line take each way.
fn ways(provider: &str) -> &'static [&'static str] {
    match provider {
        "telnyx" => &["register", "ip"],
        "twilio" => &["digest", "ip", "both"],
        _ => &["register", "digest", "ip"],
    }
}
/// The provider's own words on how it is set up there.
pub fn guide(provider: &str) -> Option<&'static str> {
    match provider {
        "twilio" => Some("https://www.twilio.com/docs/sip-trunking"),
        "telnyx" => Some("https://developers.telnyx.com/docs/voice/sip-trunking/get-started"),
        _ => None,
    }
}

pub fn add(
    board: &mut Board<Calls>,
    provider: &'static str,
    window: &mut Window,
    cx: &mut Context<Board<Calls>>,
) {
    let telnyx = provider == "telnyx";
    let mut line = Set {
        provider: provider.into(),
        name: cx.text(&format!("admin.phone.{provider}")).into(),
        server: telnyx.then(|| "sip.telnyx.com".into()).unwrap_or_default(),
        auth: ways(provider)[0].into(),
        transport: "udp".into(),
        codec: Some("auto".into()),
        max_minutes: 30,
        concurrency: 1,
        ..Default::default()
    };
    if let Some(profile) = phone::profile(board)
        && let [only] = profile.extensions.as_slice()
    {
        line.recipient.clone_from(&only.user);
    }
    ask(board, line, window, cx);
}
/// Another number of a connection that is there: it shares the server and the account, and has rules of its own.
pub fn add_number(
    board: &mut Board<Calls>,
    of: Set,
    window: &mut Window,
    cx: &mut Context<Board<Calls>>,
) {
    let line = Set {
        connection: Some(connection(&of).to_owned()),
        id: String::new(),
        name: String::new(),
        number: String::new(),
        recipient: String::new(),
        group: None,
        callers: vec![],
        prefixes: vec![],
        paused: false,
        ..of
    };
    ask(board, line, window, cx);
}
pub fn edit(
    board: &mut Board<Calls>,
    id: &str,
    window: &mut Window,
    cx: &mut Context<Board<Calls>>,
) {
    let line = phone::profile(board).and_then(|profile| Some(profile.line(id)?.set.clone()));
    if let Some(line) = line {
        ask(board, line, window, cx);
    }
}

fn is_another(line: &Set) -> bool {
    line.id.is_empty() && line.connection.is_some()
}
fn ask(board: &mut Board<Calls>, line: Set, window: &mut Window, cx: &mut Context<Board<Calls>>) {
    let Some(profile) = phone::profile(board) else {
        return;
    };
    let form = Form::new(window, cx, |form| {
        connecting(form, &profile, &line);
        assigning(form, &profile, &line);
        checking(form, &profile, &line);
    });
    let title = cx.text(&format!("admin.phone.{}", line.provider));
    let ask = Ask::new(title, cx.text("admin.phone.publish")).width(600.);
    let neither = cx.text("admin.phone.neither");
    board.ask(
        ask,
        form,
        "admin.phone.saved",
        window,
        cx,
        move |api, given| {
            let line = filled(&line, given);
            if line.recipient.is_empty() && line.callers.is_empty() {
                return Err(gone(neither.clone()));
            }
            configure(api, &with_line(&profile, line))
        },
    );
}
/// The server, the account and the number.
fn connecting(form: &mut Making<'_, '_>, profile: &Profile, line: &Set) {
    let provider = line.provider.as_str();
    form.heading("admin.phone.connect")
        .note(&format!("admin.phone.{provider}Hint"));
    let shared = profile.lines.iter().filter(|other| {
        line.connection.is_some()
            && connection(&other.set) == connection(line)
            && other.set.id != line.id
    });
    let shared = shared.count();
    let another = is_another(line);
    if another {
        form.note("admin.phone.reuse");
    } else if shared > 0 {
        let affects = counted("admin.phone.affects", shared, form.app());
        form.note_of(affects);
    }
    let format = form.app().text("admin.phone.format");
    form.line("name", "admin.phone.name", &line.name)
        .needed()
        .line("number", "admin.phone.number", &line.number)
        .hint(format)
        .needed();
    if !another {
        let twilio = provider == "twilio";
        let (label, hint) = if twilio {
            ("admin.phone.termination", "admin.phone.twilioAddress")
        } else {
            ("admin.phone.server", "")
        };
        form.line("server", label, &line.server).needed();
        if twilio {
            let hint = form.app().text(hint);
            form.hint(hint);
        }
        let ways = ways(provider).iter();
        let ways = ways.map(|way| (*way, form.app().text(&format!("admin.phone.{way}"))).into());
        let ways = ways.collect();
        const WITH_ACCOUNT: &[&str] = &["register", "digest", "both"];
        form.one("auth", "admin.phone.auth", &line.auth, ways)
            .line("username", "admin.phone.username", &line.username)
            .needed()
            .when("auth", WITH_ACCOUNT)
            .secret("password", "admin.phone.password")
            .when("auth", WITH_ACCOUNT);
        if line.has_password == Some(true) {
            form.help("admin.phone.keep");
        } else {
            form.needed();
        }
        form.heading("admin.phone.advanced");
        let transports = ["udp", "tcp", "tls"].map(|way| (way, way.to_uppercase()).into());
        let codecs = CODECS.map(|codec| match codec {
            "auto" => (codec, form.app().text("admin.phone.auto")).into(),
            _ => (codec, codec.to_uppercase()).into(),
        });
        let codec = line.codec.as_deref().unwrap_or("auto");
        form.one(
            "transport",
            "admin.phone.transport",
            &line.transport,
            transports.into(),
        )
        .yes(
            "secure",
            "admin.phone.srtp",
            line.secure.unwrap_or_default(),
        )
        .when("transport", &["tls"])
        .one("codec", "admin.phone.codec", codec, codecs.into());
        if provider == "sip" {
            form.yes("office", "admin.phone.office", line.office);
        }
    }
    let region = line
        .region
        .clone()
        .unwrap_or_else(|| region_of(&line.number));
    let regions = [("", "global"), ("US", "us"), ("CN", "cn")]
        .map(|(value, name)| (value, form.app().text(&format!("admin.phone.{name}"))).into());
    form.one("region", "admin.phone.region", &region, regions.into());
    if provider == "sip" && !another {
        form.when("office", &["false"]);
    }
}
/// For whom it rings, and who may call out with it.
fn assigning(form: &mut Making<'_, '_>, profile: &Profile, line: &Set) {
    let everyone = |form: &Making<'_, '_>| -> Vec<Choice> {
        let extensions = profile.extensions.iter();
        extensions
            .map(|one| {
                Choice::from((one.user.clone(), person(&one.user, form.app())))
                    .with(one.number.clone())
            })
            .collect()
    };
    let (new, another) = (line.id.is_empty(), is_another(line));
    let incoming = new || !line.recipient.is_empty();
    let people = everyone(form);
    form.heading("admin.phone.assign")
        .yes("incoming", "admin.phone.incoming", incoming)
        .help("admin.phone.routeHint")
        .pick(
            "recipient",
            "admin.phone.recipient",
            &line.recipient,
            people.clone(),
        )
        .needed()
        .when("incoming", &["true"]);
    if people.len() > 1 {
        let group = line.group.clone().unwrap_or_default();
        form.ticks("group", "admin.phone.ringGroup", group, people.clone())
            .help("admin.phone.firstAnswer")
            .when("incoming", &["true"]);
    }
    if profile.sources.len() > 1 && !another {
        let sources = profile.sources.iter();
        let sources = sources.map(|one| (one.clone(), one.clone()).into());
        let sources = sources.collect();
        form.ticks(
            "sources",
            "admin.phone.sources",
            line.peers.clone(),
            sources,
        )
        .needed()
        .when("incoming", &["true"]);
    }
    if profile.tls_bind.is_empty() && !another {
        form.note("admin.phone.needTls").when("transport", &["tls"]);
    }
    let (minutes, at_once) = (Some(line.max_minutes), Some(line.concurrency));
    form.yes("outgoing", "admin.phone.outgoing", !line.callers.is_empty())
        .help("admin.phone.callerHint")
        .ticks(
            "callers",
            "admin.phone.callers",
            line.callers.clone(),
            people,
        )
        .needed()
        .when("outgoing", &["true"])
        .line(
            "prefixes",
            "admin.phone.prefixes",
            &line.prefixes.join(", "),
        )
        .hint("+1, +4420")
        .needed()
        .when("outgoing", &["true"])
        .number("minutes", "admin.phone.duration", minutes)
        .needed()
        .when("outgoing", &["true"])
        .number("at-once", "admin.phone.concurrent", at_once)
        .needed()
        .when("outgoing", &["true"]);
}
fn checking(form: &mut Making<'_, '_>, profile: &Profile, line: &Set) {
    let (profile, now) = (profile.clone(), line.clone());
    let target = form.app().text("admin.phone.target");
    form.heading("admin.phone.review")
        .note(&format!("admin.phone.{}Steps", line.provider))
        .note("admin.phone.caution");
    if line.auth == "register" && line.id.is_empty() && !is_another(line) {
        form.note("admin.phone.cutover").when("auth", &["register"]);
    }
    form.yes("paused", "admin.phone.pause", line.paused).check(
        "check",
        "admin.phone.check",
        move |api, given| {
            let line = filled(&now, given);
            let to = (line.auth != "register" && !line.recipient.is_empty())
                .then(|| target_of(&profile, &line));
            let mut input = with_line(&profile, line);
            input.check = Some(true);
            configure(api, &input)?;
            Ok(to)
        },
        move |to, cx| {
            let checked = cx.text("admin.phone.checked");
            match to {
                Some(to) => format!("{checked} {target}: {to}").into(),
                None => checked,
            }
        },
    );
}
/// The address a provider sends calls to that are for the workspace.
pub fn target_of(profile: &Profile, line: &Set) -> String {
    let encrypted = line.transport == "tls";
    let bind = if encrypted {
        &profile.tls_bind
    } else {
        &profile.bind
    };
    let (host, port) = bind.rsplit_once(':').unwrap_or((bind, "5060"));
    let host = Some(profile.address.as_str())
        .filter(|address| !address.is_empty())
        .unwrap_or(host);
    let end = if encrypted { ";transport=tls" } else { "" };
    format!("sip:{}@{host}:{port}{end}", line.number)
}
/// In which country a number without its code stands, as far as the number says it.
fn region_of(number: &str) -> String {
    let region = if number.starts_with("+1") {
        "US"
    } else if number.starts_with("+86") {
        "CN"
    } else {
        ""
    };
    region.into()
}

/// The line as the dialog holds it.
fn filled(line: &Set, given: &Given) -> Set {
    let mut line = line.clone();
    let typed = given.text("number");
    line.number = typed
        .chars()
        .filter(|letter| !matches!(letter, '(' | ')' | ' ' | '.' | '-'))
        .collect();
    line.name = given.text("name");
    if !is_another(&line) {
        let server = given.text("server");
        let transport = given.text("transport");
        let username = given.some("username").unwrap_or(line.username.clone());
        let moved =
            server != line.server || transport != line.transport || username != line.username;
        if moved {
            // The password belongs to the account it was given for.
            line.has_password = Some(false);
        }
        (line.server, line.transport, line.username) = (server, transport, username);
        line.auth = given.text("auth");
        line.password = given.some("password");
        line.secure = Some(line.transport == "tls" && given.yes("secure"));
        line.codec = given.some("codec");
        line.pcma = line.codec.as_deref() == Some("pcma");
        line.office = given.yes("office");
    }
    line.region = Some(given.text("region"));
    let incoming = given.yes("incoming");
    line.recipient = given.text("recipient");
    let mut group = given.many("group");
    group.retain(|user| *user != line.recipient);
    line.group = Some(group);
    let sources = given.many("sources");
    if incoming && !sources.is_empty() {
        line.peers = sources;
    }
    line.callers = given.many("callers");
    line.prefixes = given.apart("prefixes");
    if let Some(minutes) = given.whole("minutes") {
        line.max_minutes = minutes;
    }
    if let Some(at_once) = given.whole("at-once") {
        line.concurrency = at_once;
    }
    line.paused = given.yes("paused");
    line
}
/// The whole with this line in it. What it shares with the others of its connection changes for them too.
fn with_line(profile: &Profile, mut line: Set) -> PhoneConfigureInput {
    if line.peers.is_empty()
        && let [only] = profile.sources.as_slice()
    {
        line.peers.push(only.clone());
    }
    let mut input = profile.now();
    if line.id.is_empty() {
        input.lines.push(line);
        return input;
    }
    for one in &mut input.lines {
        if one.id == line.id {
            *one = line.clone();
        } else if line.connection.is_some() && one.connection == line.connection {
            *one = Set {
                id: one.id.clone(),
                name: one.name.clone(),
                number: one.number.clone(),
                region: one.region.clone(),
                recipient: one.recipient.clone(),
                group: one.group.clone(),
                callers: one.callers.clone(),
                prefixes: one.prefixes.clone(),
                paused: one.paused,
                max_minutes: one.max_minutes,
                concurrency: one.concurrency,
                has_password: one.has_password,
                password: None,
                ..line.clone()
            };
        }
    }
    input
}

#[cfg(test)]
mod tests {
    use super::{Profile, Set, target_of, with_line};
    use crate::apps::calls::phone::Line;

    fn line(id: &str, connection: &str, server: &str) -> Set {
        Set {
            id: id.into(),
            connection: Some(connection.into()),
            server: server.into(),
            name: format!("line {id}"),
            ..Default::default()
        }
    }

    #[test]
    fn a_changed_connection_changes_for_all_its_numbers_and_no_others() {
        let lines = [
            line("a", "one", "old"),
            line("b", "one", "old"),
            line("c", "two", "old"),
        ];
        let profile = Profile {
            lines: lines
                .map(|set| Line {
                    set,
                    ..Default::default()
                })
                .into(),
            sources: vec!["192.0.2.0/24".into()],
            ..Default::default()
        };
        let sent = with_line(&profile, line("a", "one", "new"));
        let servers: Vec<_> = sent.lines.iter().map(|one| one.server.as_str()).collect();
        assert_eq!(servers, ["new", "new", "old"]);
        assert_eq!(sent.lines[1].name, "line b");
        assert_eq!(sent.lines[0].peers, ["192.0.2.0/24"]);
    }

    #[test]
    fn a_provider_is_told_where_calls_come_in() {
        let mut profile = Profile {
            bind: "0.0.0.0:5060".into(),
            tls_bind: "0.0.0.0:5061".into(),
            address: "phone.example.com".into(),
            ..Default::default()
        };
        let mut line = Set {
            number: "+15550100".into(),
            transport: "udp".into(),
            ..Default::default()
        };
        assert_eq!(
            target_of(&profile, &line),
            "sip:+15550100@phone.example.com:5060"
        );
        line.transport = "tls".into();
        profile.address.clear();
        assert_eq!(
            target_of(&profile, &line),
            "sip:+15550100@0.0.0.0:5061;transport=tls"
        );
    }
}
