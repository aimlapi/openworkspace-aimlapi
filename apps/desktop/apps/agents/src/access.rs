//! What acts for the person: their own agent and the apps they connected, in every organization, with what each may
//! do. Permissions are narrowed and taken back here, apps disconnected, and the agent paused.

use crate::{
    draw::{nothing, section},
    narrow, phrase,
};
use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, Role, SharedString, Styled, Window, div,
    prelude::*, px,
};
use gpui_component::{Disableable, button::ButtonVariants};
use ows_api::identity::{
    AgentList, AgentListInput, AgentPause, AgentPauseInput, AgentResume, AgentResumeInput,
    AppGrantRevoke, AppGrantRevokeInput, AppList, AppListInput, AppRevoke, AppRevokeInput,
    AppTrustEnd, AppTrustEndInput, DelegationList, DelegationListInput, DelegationRevoke,
    DelegationRevokeInput,
    agent_list::{Agent, Item, Rule},
    app_list::App as Connected,
    delegation_list::Appointment,
};
use ows_client::Api;
use ows_ui::{
    Language, Named, Paints, Route, When, Words, Workspace,
    board::{Board, Body, Reading, Sheet, press, reading},
    cards::{Tone, front, line, lines, listed, state},
    open,
    parts::{Parts, Pressed, card, column, confirm, glyph, heading, quiet, row, symbol},
    people::{Face, agent as face},
};
use serde_json::Value;

/// The item an app was given that asked for scopes alone.
const EVERYTHING: &str = "*";

pub struct Access;

pub struct Found {
    agents: Vec<Agent>,
    apps: Vec<Connected>,
    rules: Vec<Rule>,
    appointments: Vec<Appointment>,
}

/// Whether a permission still counts.
fn stands(item: &Item, now: i64) -> bool {
    item.revoked_at.is_none() && item.expires_at.is_none_or(|end| end > now)
}

fn organization(agent: &Agent) -> &str {
    agent.workspace_name.as_ref().unwrap_or(&agent.workspace)
}

/// Whether it acts in the organization the person works in: only there it can be changed.
fn is_here(agent: &Agent, cx: &App) -> bool {
    let workspace = Workspace::of(cx).me.workspace.as_ref();
    workspace.is_some_and(|workspace| workspace.id == agent.workspace)
}

impl Sheet for Access {
    type Read = Found;
    const FOLLOWS: &'static [&'static str] = &["identity.", "copilot.agent."];

    fn read(&self, _: &Route, _: &App) -> Reading<Found> {
        reading(|api| {
            let found = api.call::<AgentList>(&AgentListInput::default())?;
            // What these add is left out where they cannot be read, as the page leaves it out.
            let apps = api.call::<AppList>(&AppListInput::default());
            let appointments = api.call::<DelegationList>(&DelegationListInput::default());
            Ok(Found {
                agents: found.agents,
                rules: found.rules,
                apps: apps.unwrap_or_default(),
                appointments: appointments
                    .map(|found| found.appointments)
                    .unwrap_or_default(),
            })
        })
    }
    fn title(&self, _: Option<&Found>, cx: &App) -> SharedString {
        cx.text("agents.title")
    }
    fn lead(&self, cx: &App) -> Option<SharedString> {
        Some(cx.text("agents.lead"))
    }
    fn actions(_: &Board<Self>, _: &Found, cx: &mut Context<Board<Self>>) -> Parts {
        let connect = press("connect-one", "agents.own.connect", cx)
            .on_click(|_, window, cx| open(Route::of(["connect"]), window, cx));
        vec![connect.into_any_element()]
    }

    fn draw(
        board: &Board<Self>,
        read: &Found,
        _: &mut Window,
        cx: &mut Context<Board<Self>>,
    ) -> Body {
        let mut agents: Vec<_> = read.agents.iter().collect();
        agents.sort_by_key(|agent| !is_here(agent, cx));
        let mut parts: Parts = agents
            .into_iter()
            .map(|agent| {
                let grant = agent.grant.as_ref();
                let app = read.apps.iter().find(|app| Some(&app.grant) == grant);
                acting(board, agent, app, cx)
            })
            .collect();
        if parts.is_empty() {
            let none = cx.text("agents.none");
            parts.push(nothing("verified_user", none, cx).into_any_element());
        }
        parts.extend(appointed(board, &read.appointments, cx));
        // The rules are changed where the settings of the person's own agent are.
        let own = |agent: &Agent| agent.kind == "inside" && is_here(agent, cx);
        parts.push(ruled(&read.rules, read.agents.iter().any(own), cx));
        Body::Parts(parts)
    }
}

/// One of them, with what it may do.
fn acting(
    board: &Board<Access>,
    agent: &Agent,
    app: Option<&Connected>,
    cx: &mut Context<Board<Access>>,
) -> AnyElement {
    let inside = agent.kind == "inside";
    let here = is_here(agent, cx);
    let kind = match agent.kind.as_str() {
        "inside" => "agents.insideKind",
        _ if agent.sign_in == Some(true) => "agents.signInKind",
        _ => "agents.appKind",
    };
    let place = [("organization", organization(agent).into())];
    let under = format!(
        "{} \u{00b7} {}",
        cx.text(kind),
        cx.text_with("agents.inOrganization", &place)
    );
    let picture = if agent.kind == "app" {
        front("apps", cx)
    } else {
        let shape = agent.face.as_ref().map(|face| Face {
            shape: face.shape.clone(),
            color: face.color.clone(),
            eyes: face.eyes.clone(),
        });
        face(&agent.id, agent.name.clone(), shape, "idle", 40.).into_any_element()
    };
    let tone = match agent.state.as_str() {
        "active" => Tone::Good,
        "paused" => Tone::Look,
        _ => Tone::Bad,
    };
    let standing = cx.text(&format!("agents.state.{}", agent.state));
    let head = row()
        .w_full()
        .gap(px(12.))
        .px(px(16.))
        .pt(px(16.))
        .child(picture)
        .child(
            column()
                .flex_1()
                .min_w_0()
                .child(heading(&agent.name).truncate())
                .child(quiet(under, cx).truncate()),
        )
        .child(state(standing, tone, cx));
    let mut body = card(cx)
        .id(SharedString::from(&agent.id))
        .relative()
        .w_full()
        .child(head);
    let mut about = column().w_full().px(px(16.)).py(px(12.)).gap(px(12.));
    about = if inside {
        about.child(own(agent, here, cx))
    } else {
        about.children(connected(board, agent, app, here, cx))
    };
    if !here {
        about = about.child(quiet(cx.text_with("agents.elsewhere", &place), cx));
    }
    body = body.child(about);
    body.children(actions(board, agent, here, cx))
        .named(format!("agent {}", agent.name))
        .into_any_element()
}

/// What the person's own agent is doing, or since when it is not.
fn own(agent: &Agent, here: bool, cx: &App) -> AnyElement {
    let said = match (agent.state.as_str(), agent.paused_at) {
        ("paused", Some(at)) => {
            let day = [("date", cx.clock().date(at as i64).into())];
            cx.text_with("agents.pausedSince", &day)
        }
        ("suspended", _) => cx.text("agents.suspended"),
        _ => cx.text("agents.insideMay"),
    };
    let pausable = agent.pausable == Some(true) && agent.state == "active" && here;
    let effect = pausable.then(|| {
        let named = [("agent", (&agent.name).into())];
        quiet(cx.text_with("agents.pauseEffect", &named), cx)
    });
    column()
        .gap(px(4.))
        .child(said)
        .children(effect)
        .into_any_element()
}

/// Since when an app is connected, what its tokens cover, its latest acts, and each permission of its own.
fn connected(
    board: &Board<Access>,
    agent: &Agent,
    app: Option<&Connected>,
    here: bool,
    cx: &mut Context<Board<Access>>,
) -> Parts {
    let day = |at: f64, cx: &App| [("date", cx.clock().date(at as i64).into())];
    let mut parts: Parts = vec![];
    let granted = agent
        .granted_at
        .map(|at| cx.text_with("agents.granted", &day(at, cx)));
    let used = match agent.used_at {
        Some(at) => cx.text_with("agents.lastUsed", &day(at, cx)),
        None => cx.text("agents.neverUsed"),
    };
    let since: Vec<_> = granted.into_iter().chain([used]).collect();
    parts.push(quiet(since.join(" \u{00b7} "), cx).into_any_element());
    let scopes = agent.scopes.iter().flatten().map(|scope| {
        let id = match scope.as_str() {
            "openid" => "agents.scopeKnowsYou",
            "profile" => "agents.scopeSeesProfile",
            "email" => "agents.scopeSeesEmail",
            "groups" => "agents.scopeSeesGroups",
            "read" => "agents.scopeCanRead",
            "write" => "agents.scopeCanWrite",
            _ => "agents.scopeCanAdminister",
        };
        cx.text(id)
    });
    let scopes: Vec<_> = scopes.collect();
    if !scopes.is_empty() {
        let given = [("scopes", scopes.join(" \u{00b7} ").into())];
        parts.push(quiet(cx.text_with("agents.scopes", &given), cx).into_any_element());
    }
    if let Some(rules) = app.and_then(|app| app.rules.as_ref()) {
        let list = |id: &str, names: &Option<Vec<String>>| {
            let names = names.as_ref().filter(|names| !names.is_empty())?;
            Some(cx.text_with(id, &[("list", names.join(", ").into())]))
        };
        let read_only = rules.read_only == Some(true);
        let said: Vec<_> = read_only
            .then(|| cx.text("agents.app.ruleReadOnly"))
            .into_iter()
            .chain(list("agents.app.ruleToolsets", &rules.allowed_toolsets))
            .chain(list(
                "agents.app.ruleBlockedLabels",
                &rules.blocked_sensitivity_labels,
            ))
            .collect();
        if !said.is_empty() {
            parts.push(quiet(said.join(" \u{00b7} "), cx).into_any_element());
        }
    }
    if let Some(until) = agent.trusted_until {
        let time = [("time", cx.clock().long(until as i64).into())];
        let time = cx.text_with("agents.trustedUntil", &time);
        let grant = agent.grant.clone();
        let stop = press("stop-trusting", "agents.stopTrusting", cx)
            .disabled(board.busy)
            .on_click(cx.listener(move |board, _, window, cx| {
                let input = AppTrustEndInput {
                    grant: grant.clone(),
                };
                board.act("agents.own.untrusted", window, cx, move |api| {
                    api.call::<AppTrustEnd>(&input)
                });
            }));
        let trusted = row()
            .gap(px(12.))
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(time)
                    .child(quiet(cx.text("agents.trustedLead"), cx)),
            )
            .children(here.then_some(stop));
        parts.push(trusted.into_any_element());
    }
    let now = cx.clock().now().timestamp().as_millisecond();
    let live = agent.items.iter().filter(|item| stands(item, now));
    let live: Parts = live
        .map(|item| permission(board, agent, item, here, cx))
        .collect();
    if agent.sign_in == Some(true) {
        parts.push(cx.text("agents.signInOnly").into_any_element());
    } else if live.is_empty() {
        parts.push(cx.text("agents.noItems").into_any_element());
    } else {
        parts.push(lines(live, cx).into_any_element());
    }
    let ended = agent.items.iter().filter(|item| !stands(item, now));
    let ended: Parts = ended
        .map(|item| permission(board, agent, item, false, cx))
        .collect();
    if !ended.is_empty() {
        let title = cx.text_with("agents.ended", &[("count", ended.len().into())]);
        parts.push(quiet(title, cx).into_any_element());
        parts.push(lines(ended, cx).into_any_element());
    }
    parts
}

/// What a permission allows, in words. What the person may not see by name is said so, never by its code.
fn allows(item: &Item, agent: &Agent, cx: &App) -> String {
    let every = item.resource.kind == EVERYTHING && item.resource.id.is_none();
    if every && item.acts.iter().any(|act| act == EVERYTHING) {
        let writes = agent.scopes.iter().flatten().any(|scope| scope == "write");
        let id = if writes {
            "agents.everything"
        } else {
            "agents.everythingRead"
        };
        return cx.text(id).into();
    }
    let language = Workspace::of(cx).clock.language;
    let resource = match (&item.resource_name, &item.resource.id) {
        (Some(name), _) => name.clone().into(),
        (None, Some(_)) => cx.text("agents.unnamed"),
        (None, None) => language
            .text_if(&format!("agents.grantEvery.{}", item.resource.kind))
            .unwrap_or_else(|| cx.text("agents.grantAllResources")),
    };
    phrase::acts(item.acts.iter().map(String::as_str), &resource, cx)
}

fn permission(
    board: &Board<Access>,
    agent: &Agent,
    item: &Item,
    can_change: bool,
    cx: &mut Context<Board<Access>>,
) -> AnyElement {
    let words = SharedString::from(allows(item, agent, cx));
    let day = |at: i64| [("date", cx.clock().date(at).into())];
    let granter = match (item.source.as_str(), &item.granted_by_name) {
        ("consent", Some(name)) => Some(cx.text_with("agents.grantedBy", &[("name", name.into())])),
        ("consent", None) => None,
        (source, _) => Some(cx.text(&format!("agents.source.{source}"))),
    };
    let now = cx.clock().now().timestamp().as_millisecond();
    let ends = match (item.revoked_at, item.expires_at) {
        (Some(at), _) => cx.text_with("agents.takenBack", &day(at)),
        (None, None) => cx.text("agents.untilRevoked"),
        (None, Some(at)) if at <= now => cx.text_with("agents.expired", &day(at)),
        (None, Some(at)) => cx.text_with("agents.ends", &day(at)),
    };
    let used = match item.used_at {
        Some(at) => cx.text_with("agents.lastUsed", &day(at)),
        None => cx.text("agents.neverUsed"),
    };
    let facts: Vec<_> = granter.into_iter().chain([ends, used]).collect();
    let toward = item.audience.as_ref().map(|audience| match audience {
        Value::Array(names) => {
            let names: Vec<_> = names.iter().filter_map(Value::as_str).collect();
            cx.text_with(
                "agents.toward.recipients",
                &[("names", names.join(", ").into())],
            )
        }
        _ => cx.text("agents.toward.organization"),
    });
    let under = toward.into_iter().chain([facts.join(" \u{00b7} ").into()]);
    let under = under.chain(item.confirm.then(|| cx.text("agents.confirms")));
    let mut back: Parts = vec![];
    if can_change {
        let shown = item.clone();
        let phrase = words.clone();
        let narrow = press("narrow", "agents.narrow", cx)
            .disabled(board.busy)
            .on_click(cx.listener(move |board, _, window, cx| {
                narrow::ask(board, shown.clone(), phrase.clone(), window, cx);
            }))
            .named(format!("narrow {}", item.id));
        let input = AppGrantRevokeInput {
            id: item.id.clone(),
        };
        let take = press("take-back", "agents.takeBack", cx)
            .disabled(board.busy)
            .on_click(cx.listener(move |board, _, window, cx| {
                let input = input.clone();
                board.act("agents.own.takenBack", window, cx, move |api| {
                    api.call::<AppGrantRevoke>(&input)
                });
            }))
            .named(format!("take back {}", item.id));
        back = vec![narrow.into_any_element(), take.into_any_element()];
    }
    div()
        .id(SharedString::from(&item.id))
        .relative()
        .w_full()
        .child(line(None, words, under, back, cx))
        .named(format!("permission {}", item.id))
        .into_any_element()
}

fn actions(
    board: &Board<Access>,
    agent: &Agent,
    here: bool,
    cx: &mut Context<Board<Access>>,
) -> Option<AnyElement> {
    let mut left = None;
    let mut actions: Parts = vec![];
    if here && agent.sign_in != Some(true) {
        let to = Route::of(["agents", "activity", &agent.id]);
        let activity = press("activity", "agents.tab.activity", cx)
            .ghost()
            // Its sign begins where the words above do.
            .ml(px(-10.))
            .icon(glyph("history"))
            .on_click(move |_, window, cx| open(to.clone(), window, cx))
            .named(format!("activity {}", agent.name));
        left = Some(activity);
    }
    if here && agent.pausable == Some(true) && agent.state != "suspended" {
        let paused = agent.state == "paused";
        let id = if paused {
            "agents.resumeOf"
        } else {
            "agents.pauseOf"
        };
        let label = cx.text_with(id, &[("agent", (&agent.name).into())]);
        let turn = press("pause", "agents.pauseOf", cx)
            .label(label)
            .disabled(board.busy)
            .on_click(cx.listener(move |board, _, window, cx| pause(board, paused, window, cx)));
        // Beside the settings it is the lesser of the two. What brings a paused agent back is not.
        let turn = if paused { turn } else { turn.ghost() };
        actions.push(turn.into_any_element());
    }
    if agent.kind == "inside" {
        let settings = press("own-rules", "agents.own.settings", cx)
            .on_click(|_, window, cx| open(Route::of(["agent", "permissions"]), window, cx));
        actions.extend(here.then(|| settings.into_any_element()));
    }
    if let Some(grant) = agent.grant.clone() {
        let name = agent.name.clone();
        let disconnect = press("disconnect", "agents.disconnect", cx)
            .disabled(board.busy)
            .on_click(cx.listener(move |board, _, window, cx| {
                let named = [("agent", (&name).into())];
                let title = cx.text_with("agents.own.disconnect", &named);
                let sure = (
                    title,
                    cx.text("agents.own.disconnect.lead"),
                    cx.text("agents.disconnect"),
                );
                let input = AppRevokeInput {
                    grant: grant.clone(),
                };
                board.sure(
                    sure,
                    true,
                    "agents.own.disconnected",
                    window,
                    cx,
                    move |api| api.call::<AppRevoke>(&input),
                );
            }))
            .named(format!("disconnect {}", agent.name));
        actions.push(disconnect.into_any_element());
    }
    if left.is_none() && actions.is_empty() {
        return None;
    }
    let foot = row()
        .flex_wrap()
        .gap(px(8.))
        .px(px(16.))
        .py(px(8.))
        .border_t_1()
        .border_color(cx.paint().divider_soft)
        .children(left)
        .child(div().flex_1())
        .children(actions);
    Some(foot.into_any_element())
}

/// Pausing also ends what the agent was appointed to, so it is asked first. Going on is not.
fn pause(
    board: &mut Board<Access>,
    paused: bool,
    window: &mut Window,
    cx: &mut Context<Board<Access>>,
) {
    if paused {
        return board.act("agents.own.resumed", window, cx, |api: &Api| {
            api.call::<AgentResume>(&AgentResumeInput::default())
        });
    }
    let view = cx.entity();
    confirm(
        cx.text("agents.own.pause"),
        cx.text("agents.own.pause.lead"),
        cx.text("agents.own.pauseIt"),
        false,
        move |window, cx| {
            view.update(cx, |board, cx| {
                board.act("agents.own.paused", window, cx, |api: &Api| {
                    api.call::<AgentPause>(&AgentPauseInput::default())
                });
            });
        },
        window,
        cx,
    );
}

/// Where the person's agent acts for them in one meeting or one space.
fn appointed(
    board: &Board<Access>,
    all: &[Appointment],
    cx: &mut Context<Board<Access>>,
) -> Option<AnyElement> {
    if all.is_empty() {
        return None;
    }
    let mut rows: Parts = vec![];
    for one in all {
        let place = match &one.place_name {
            Some(name) => name.clone().into(),
            None => cx.text(&format!("agents.appointment.place.{}", one.place.r#type)),
        };
        let given = [("role", (&one.role).into()), ("place", (&*place).into())];
        let title = cx.text_with("agents.appointment.title", &given);
        let source = [("source", (&one.source).into())];
        let source = cx.text_with("agents.appointment.source", &source);
        let time = |at: i64| cx.clock().long(at);
        let ends = match (one.ended_at, one.expires_at) {
            (Some(at), _) => {
                let why = one.ended.as_deref().unwrap_or("other");
                let given = [("date", time(at).into()), ("reason", why.into())];
                cx.text_with("agents.appointment.ended", &given)
            }
            (None, Some(at)) => cx.text_with("agents.ends", &[("date", time(at).into())]),
            (None, None) => cx.text("agents.untilRevoked"),
        };
        let mut under = vec![SharedString::from(format!("{source} \u{00b7} {ends}"))];
        for list in ["free", "ask", "never"] {
            let acts = one.acts.iter().filter(|act| act.list == list);
            let acts = acts.map(|act| act.description.as_ref().unwrap_or(&act.capability).into());
            let acts: Vec<SharedString> = acts.collect();
            if !acts.is_empty() {
                let given = [("acts", phrase::joined(acts, cx).into())];
                under.push(cx.text_with(&format!("agents.appointment.{list}"), &given));
            }
        }
        let mut back: Parts = vec![];
        if one.in_force {
            let input = DelegationRevokeInput {
                delegation: one.id.clone(),
            };
            let revoke = press("revoke", "agents.revoke", cx)
                .disabled(board.busy)
                .on_click(cx.listener(move |board, _, window, cx| {
                    let input = input.clone();
                    board.act("agents.own.revoked", window, cx, move |api| {
                        api.call::<DelegationRevoke>(&input)
                    });
                }));
            back.push(revoke.into_any_element());
        }
        let icon = Some(front("assignment_ind", cx));
        let id = SharedString::from(&one.id);
        let row = line(icon, title.clone(), under, back, cx);
        let row = div().id(id).relative().w_full().child(row);
        rows.push(row.named(format!("appointment {title}")).into_any_element());
    }
    let title = cx.text("agents.appointments");
    let lead = Some(cx.text("agents.appointmentsLead"));
    let rows = listed(rows, cx);
    Some(section(title, lead, vec![], rows, cx).into_any_element())
}

/// The rules that bound every agent and app here. That a rule is the workspace's default is said once for all of them,
/// and only what somebody set names them. One that may be changed leads to where that is done.
fn ruled(rules: &[Rule], changeable: bool, cx: &App) -> AnyElement {
    const DEFAULT: &str = "default";
    let paint = cx.paint();
    let language = Workspace::of(cx).clock.language;
    let rows = rules.iter().map(|rule| {
        let own = rule.key.strip_prefix(concat!("copilot", "."));
        let name = own.unwrap_or(&rule.key);
        let label = match own {
            Some(key) => language.text_if(&format!("agents.policy.{key}")),
            None => language.text_if(&format!("agents.effect.{}", rule.key)),
        };
        let label = label.unwrap_or_else(|| rule.label.clone().into());
        let (value, tone) = match &rule.value {
            Value::Bool(true) => (cx.text("agents.rule.on"), Tone::Good),
            Value::Bool(false) => (cx.text("agents.rule.off"), Tone::Plain),
            Value::String(value) => {
                let words = language
                    .text_if(&format!("agents.policyValue.{value}"))
                    .or_else(|| language.text_if(&format!("agents.rule.{value}")))
                    .unwrap_or_else(|| value.clone().into());
                let tone = match value.as_str() {
                    "allowed" => Tone::Good,
                    "ask" => Tone::Look,
                    "forbidden" => Tone::Bad,
                    _ => Tone::Plain,
                };
                (words, tone)
            }
            value => (value.to_string().into(), Tone::Plain),
        };
        let level = (rule.level != DEFAULT).then(|| {
            let level = language.text_if(&format!("agents.level.{}", rule.level));
            level.unwrap_or_else(|| rule.level.clone().into())
        });
        let locked = rule.locked.as_ref().map(|locked| match &locked.reason {
            Some(reason) => cx.text_with("agents.lockedWhy", &[("reason", reason.into())]),
            None => cx.text("agents.locked"),
        });
        let opens = changeable && locked.is_none();
        // The sign at the edge: that the rule is changed behind it, or that nobody here changes it.
        let sign = match (opens, locked.is_some()) {
            (true, _) => Some("chevron_right"),
            (_, true) => Some("lock"),
            _ => None,
        };
        let sign = sign.map(|sign| {
            symbol(sign)
                .size(px(18.))
                .text_color(paint.on_surface_variant)
        });
        let said = format!("{label}. {value}");
        let row = row()
            .id(SharedString::from(&rule.key))
            .w_full()
            .min_h(px(44.))
            .px(px(16.))
            .py(px(6.))
            .gap(px(12.))
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(label)
                    .children(locked.map(|locked| quiet(locked, cx))),
            )
            .children(level.map(|level| quiet(level, cx).flex_none()))
            .child(row().flex_none().child(state(value, tone, cx)))
            .children((changeable || sign.is_some()).then(|| {
                // The states stand under each other whether a sign follows or not.
                row()
                    .flex_none()
                    .w(px(18.))
                    .ml(px(-4.))
                    .mr(px(-4.))
                    .children(sign)
            }));
        if !opens {
            return row.into_any_element();
        }
        row.role(Role::Link)
            .aria_label(said)
            .pressed(paint.focus_ring)
            .hover(|row| row.bg(paint.state_hover))
            .on_click(|_, window, cx| open(Route::of(["agent", "permissions"]), window, cx))
            .relative()
            .named(format!("rule {name}"))
            .into_any_element()
    });
    let rows = card(cx)
        .w_full()
        .py(px(4.))
        .overflow_hidden()
        .child(lines(rows.collect(), cx));
    let workspace = Workspace::of(cx).me.workspace.as_ref();
    let name = workspace.map(|workspace| workspace.name.clone());
    let given = [("organization", name.unwrap_or_default().into())];
    let mut lead = cx.text_with("agents.rulesLead", &given).to_string();
    if rules.iter().any(|rule| rule.level == DEFAULT) {
        // Two sentences: Chinese ones follow each other without a space.
        if cx.language() == Language::English {
            lead.push(' ');
        }
        lead += &cx.text("agents.own.rulesDefault");
    }
    let title = cx.text("agents.rules");
    section(title, Some(lead.into()), vec![], rows, cx).into_any_element()
}
