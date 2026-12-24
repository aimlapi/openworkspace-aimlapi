//! One record of the audit: who did it, through what, and what it was about.

use crate::common::*;
use ows_api::admin::audit_list::{Audit, Operation};

/// Who did it: a person, the workspace, or a program, for whom and through which.
pub fn actor(record: &Audit, cx: &App) -> SharedString {
    let name = record.actor.name.clone().unwrap_or_default();
    if record.actor.kind.as_deref() == Some("system") {
        return cx.text("admin.audit.system");
    }
    let app = record
        .delegation
        .as_ref()
        .and_then(|delegation| delegation.name.clone());
    match app {
        Some(app) => cx.text_with(
            "admin.audit.byApp",
            &[("person", name.into()), ("app", app.into())],
        ),
        None => name.into(),
    }
}
/// Whether a person did it or a program for them. A record from before this was written down shows it by its actor.
pub fn acted_by(record: &Audit) -> &'static str {
    let operation = record.operation.as_ref();
    let said = record.acted_by.as_deref();
    let said = said.or(operation.and_then(|operation| operation.acted_by.as_deref()));
    let kind = record.actor.kind.as_deref();
    if said == Some("agent")
        || record.delegation.is_some()
        || matches!(kind, Some("agent" | "service"))
    {
        "agent"
    } else if kind == Some("system") {
        "system"
    } else {
        "person"
    }
}
pub fn acted_text(record: &Audit, cx: &App) -> SharedString {
    match acted_by(record) {
        "system" => cx.text("admin.audit.system"),
        "person" => cx.text("admin.audit.badge.person"),
        _ => {
            let kind = record.agent_kind.as_deref();
            let kind = kind.and_then(|kind| {
                cx.language()
                    .text_if(&format!("admin.audit.agentKind.{kind}"))
            });
            kind.unwrap_or_else(|| cx.text("admin.audit.badge.agent"))
        }
    }
}
pub fn outcome(record: &Audit, cx: &App) -> AnyElement {
    let tone = match record.outcome.as_str() {
        "done" => Tone::Good,
        "forbidden" | "internal" => Tone::Bad,
        _ => Tone::Look,
    };
    chip_in(
        cx.text(&format!("admin.outcome.{}", record.outcome)),
        tone,
        cx,
    )
}
pub fn channel(record: &Audit, cx: &App) -> SharedString {
    cx.text(&format!("admin.channel.{}", record.channel))
}

/// A code by its name. The audit also holds codes of earlier versions and of providers, which stay as they are.
fn named(head: &str, code: Option<&String>, cx: &App) -> Option<String> {
    let code = code?;
    let name = cx.language().text_if(&format!("{head}{code}"));
    Some(name.map_or_else(|| code.clone(), String::from))
}
fn change_kind(code: Option<&String>, cx: &App) -> Option<String> {
    named("admin.audit.changeKind.", code, cx)
}
fn role(code: Option<&String>, cx: &App) -> Option<String> {
    match code.map(String::as_str) {
        Some("manager") => Some(cx.text("admin.audit.role.manager").into()),
        _ => named("admin.reports.role.", code, cx),
    }
}
fn source(code: Option<&String>, cx: &App) -> Option<String> {
    let name = match code?.as_str() {
        "admin" => cx.text("admin.reports.role.admin").into(),
        "self" => cx.text("admin.audit.source.self").into(),
        "scim" => "SCIM".to_owned(),
        "csv" => "CSV".to_owned(),
        other => other.to_owned(),
    };
    Some(name)
}
fn rule_outcome(code: Option<&String>, cx: &App) -> Option<String> {
    let id = match code?.as_str() {
        "done" => "admin.task.state.done",
        "failed" => "admin.task.state.failed",
        "cancelled" => "admin.task.state.cancelled",
        "enabled" => "admin.retention.enabled",
        "disabled" => "admin.retention.disabled",
        "active" => "admin.retention.holdState.active",
        "released" => "admin.retention.holdState.released",
        "allowed" => "admin.operations.allowed",
        "blocked" => "admin.audit.deliveryStatus.blocked",
        "applied" => "admin.audit.ruleApplied",
        other => return Some(other.to_owned()),
    };
    Some(cx.text(id).into())
}
fn scopes(codes: Option<&Vec<String>>, cx: &App) -> Option<String> {
    let codes = codes?.iter();
    let names = codes.filter_map(|code| named("admin.audit.searchScope.", Some(code), cx));
    Some(names.collect::<Vec<_>>().join(", "))
}

/// What it was about, in one line: the thing itself, or the words its kind of event has.
pub fn about(record: &Audit, cx: &App) -> String {
    let Some(operation) = &record.operation else {
        return String::new();
    };
    let short = summary(operation, cx);
    if !short.is_empty() {
        return short;
    }
    let resource = operation.resource.as_ref();
    resource
        .map(|resource| resource.id.clone())
        .unwrap_or_default()
}
fn joined(parts: impl IntoIterator<Item = Option<String>>) -> String {
    let parts = parts.into_iter().flatten().filter(|part| !part.is_empty());
    parts.collect::<Vec<_>>().join(" \u{b7} ")
}
fn summary(operation: &Operation, cx: &App) -> String {
    if let Some(mail) = &operation.mail {
        let state = mail.delivery_status.as_ref();
        let state = named("admin.audit.deliveryStatus.", state, cx);
        return joined([mail.sender.clone(), state, mail.message_id.clone()]);
    }
    if let Some(change) = &operation.group_change {
        let kind = change_kind(change.action.as_ref(), cx);
        let group = change.group_name.clone().or(change.group_id.clone());
        return joined([kind, group, role(change.role.as_ref(), cx)]);
    }
    if let Some(search) = &operation.search {
        let count = search.result_count.map(|count| count.to_string());
        let scopes = scopes(search.scope.as_ref(), cx);
        return joined([scopes, count, search.query_preview.clone()]);
    }
    if let Some(change) = &operation.profile_change {
        let person = change.target_user_id.clone();
        return joined([
            change_kind(change.change_kind.as_ref(), cx),
            person.or(change.department_id.clone()),
            source(change.source.as_ref(), cx),
        ]);
    }
    if let Some(rule) = &operation.rule_execution {
        return joined([
            named("admin.audit.engine.", rule.engine.as_ref(), cx),
            rule.rule_id.clone(),
            rule.action.clone(),
            rule_outcome(rule.outcome.as_ref(), cx),
        ]);
    }
    if let Some(takeout) = &operation.takeout {
        return joined([
            named("admin.audit.takeoutScope.", takeout.scope.as_ref(), cx),
            named("admin.audit.takeoutStage.", takeout.stage.as_ref(), cx),
            takeout.apps.as_ref().map(|apps| apps.join(", ")),
        ]);
    }
    String::new()
}

/// Everything a record says, for the pane beside the list.
pub fn details(record: &Audit, cx: &App) -> Vec<(SharedString, SharedString)> {
    let mut rows: Vec<(SharedString, SharedString)> = vec![];
    let mut say = |label: &str, value: Option<String>| {
        if let Some(value) = value.filter(|value| !value.is_empty()) {
            rows.push((cx.text(label), value.into()));
        }
    };
    say("admin.audit.when", Some(when(Some(record.at), cx).into()));
    say("admin.audit.who", Some(actor(record, cx).into()));
    say("admin.audit.actedBy", Some(acted_text(record, cx).into()));
    let whom = record.on_behalf_of_user_id.as_ref();
    let whom = whom.map(|id| Known::person(id, cx).to_string());
    say("admin.audit.detail.onBehalfOf", whom);
    say(
        "admin.audit.detail.externalService",
        record.external_service.clone(),
    );
    say("admin.audit.through", Some(channel(record, cx).into()));
    let outcome = cx.text(&format!("admin.outcome.{}", record.outcome));
    say("admin.audit.outcome", Some(outcome.into()));
    if let Some(delegation) = &record.delegation {
        let app = joined([delegation.name.clone(), delegation.client.clone()]);
        say("admin.audit.app", Some(app));
        say("admin.audit.grant", delegation.grant.clone());
    }
    let operation = record.operation.clone().unwrap_or_default();
    if let Some(resource) = &operation.resource {
        let resource = joined([Some(resource.r#type.clone()), Some(resource.id.clone())]);
        say("admin.audit.about", Some(resource));
    }
    let list = |list: Option<Vec<String>>| list.map(|list| list.join(", "));
    if let Some(mail) = operation.mail {
        say("admin.audit.mail.sender", mail.sender);
        say("admin.audit.mail.recipient", list(mail.recipients));
        say("admin.audit.mail.messageId", mail.message_id);
        let state = mail.delivery_status.as_ref();
        let state = named("admin.audit.deliveryStatus.", state, cx);
        say("admin.audit.mail.deliveryStatus", state);
    }
    if let Some(change) = operation.group_change {
        let kind = joined([
            change_kind(change.action.as_ref(), cx),
            role(change.role.as_ref(), cx),
        ]);
        say("admin.audit.changeKind", Some(kind));
        let member = change
            .member_id
            .map(|id| Known::person(&id, cx).to_string());
        say("admin.audit.detail.member", member);
    }
    if let Some(search) = operation.search {
        say("admin.audit.searchScope", scopes(search.scope.as_ref(), cx));
        let count = search.result_count.map(|count| count.to_string());
        say("admin.audit.detail.resultCount", count);
        say("admin.audit.detail.queryPreview", search.query_preview);
    }
    if let Some(change) = operation.profile_change {
        let kind = joined([
            change_kind(change.change_kind.as_ref(), cx),
            source(change.source.as_ref(), cx),
        ]);
        say("admin.audit.changeKind", Some(kind));
        say("admin.audit.detail.fields", list(change.fields));
    }
    if let Some(rule) = operation.rule_execution {
        say(
            "admin.audit.ruleId",
            Some(joined([rule.rule_name, rule.rule_id])),
        );
        let done = joined([
            rule.trigger,
            rule.action,
            rule_outcome(rule.outcome.as_ref(), cx),
        ]);
        say("admin.audit.detail.ruleAction", Some(done));
    }
    if let Some(takeout) = operation.takeout {
        let stage = joined([
            named("admin.audit.takeoutStage.", takeout.stage.as_ref(), cx),
            named("admin.audit.takeoutScope.", takeout.scope.as_ref(), cx),
        ]);
        say("admin.audit.takeoutStage", Some(stage));
        say("admin.audit.detail.apps", list(takeout.apps));
    }
    say("admin.audit.task", record.task.clone());
    say("admin.audit.operation", record.operation_id.clone());
    say("admin.audit.requestId", Some(record.request_id.clone()));
    say("admin.audit.correlationId", record.correlation_id.clone());
    rows
}
