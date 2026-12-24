//! A reason why a person may or may not do something with a file, worded from what the server found. Its own sentence
//! is in English, for programs, and stands only where nothing else is known.

use crate::common::*;
use ows_api::admin::AccessExplainOutput as Answered;
use serde::Deserialize;

/// The description of the capability leaves out what a detail holds, so it is read from the answer as it came.
#[derive(Clone, Deserialize)]
pub struct Reason {
    kind: String,
    allows: Option<bool>,
    message: String,
    detail: Option<Detail>,
    role: Option<String>,
    setting: Option<String>,
    r#where: Option<String>,
    at: Option<f64>,
    by: Option<String>,
}
#[derive(Clone, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Detail {
    #[serde(rename_all = "camelCase")]
    Protection {
        on_file: bool,
        setting: Protection,
    },
    Browser {
        name: String,
        system: String,
        state: String,
        until: Option<f64>,
        #[serde(default)]
        hardware: bool,
        #[serde(default)]
        stale: bool,
    },
    GrantRemoved {
        subject: Option<String>,
        everyone: bool,
    },
    Administrative {
        capability: String,
    },
    #[serde(other)]
    Other,
}
#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Protection {
    approvers: String,
    approval_days: i64,
    reverify_hours: i64,
    export_verify: bool,
}

/// The reasons that stand at a place of the answer, such as `/actions/open/reasons`.
pub fn at_place(answer: &Value, place: &str) -> Vec<Reason> {
    let reasons = answer.pointer(place).cloned().unwrap_or_default();
    serde_json::from_value(reasons).unwrap_or_default()
}
pub fn role(role: &str, cx: &App) -> SharedString {
    let named = match role {
        "owner" => cx.language().text_if("admin.workspace.share.owner"),
        role => cx
            .language()
            .text_if(&format!("admin.workspace.share.role.{role}")),
    };
    named.unwrap_or_else(|| role.to_owned().into())
}
fn role_in_workspace(role: Option<&str>, cx: &App) -> SharedString {
    let named = role.and_then(|role| {
        cx.language()
            .text_if(&format!("admin.workspace.account.role.{role}"))
    });
    named.unwrap_or_else(|| cx.text("admin.operations.unknown"))
}

/// Where the role comes from, one word for each source.
fn sources(answer: &Answered, cx: &App) -> String {
    let sources = answer.sources.iter().map(|source| {
        let of = |field: &str| source.get(field).and_then(Value::as_str);
        let within = |kind: &str| {
            let given = [
                ("kind", cx.text(kind).into()),
                ("id", of("on").unwrap_or_default().into()),
            ];
            cx.text_with("admin.access.source", &given)
        };
        match of("via").unwrap_or_default() {
            "owner" => cx.text("admin.workspace.share.owner"),
            "direct" => cx.text("admin.access.direct"),
            "group" => cx.text("admin.workspace.people.source.group"),
            "role" => cx.text("admin.workspace.people.source.role"),
            "members" => cx.text("admin.notices.kind.organization"),
            "folder" => within("admin.workspace.kind.folder.label"),
            "drive" => within("admin.access.kind.drive"),
            other => other.to_owned().into(),
        }
    });
    let sources: Vec<_> = sources.map(String::from).collect();
    sources.join(", ")
}

impl Reason {
    fn by(&self, cx: &App) -> SharedString {
        let by = self.by.clone().map(SharedString::from);
        by.unwrap_or_else(|| cx.text("admin.operations.unknown"))
    }
    fn detailed(&self, detail: &Detail, cx: &App) -> Option<String> {
        let unknown = || cx.text("admin.operations.unknown");
        let words = match detail {
            Detail::Protection { on_file, setting } => {
                let place = if *on_file {
                    cx.text("admin.access.file")
                } else {
                    let place = self.r#where.clone().map(SharedString::from);
                    place.unwrap_or_else(unknown)
                };
                let approval = cx.text(if setting.approvers == "managers" {
                    "admin.access.managers"
                } else {
                    "admin.access.admins"
                });
                let given = [
                    ("place", place.into()),
                    ("approval", approval.into()),
                    ("days", setting.approval_days.into()),
                    ("hours", setting.reverify_hours.into()),
                ];
                let mut said = vec![cx.text_with("admin.access.protected", &given)];
                if setting.export_verify {
                    said.push(cx.text("admin.access.verifyExport"));
                }
                said.push(cx.text("admin.access.noPrograms"));
                said.join(" ")
            }
            Detail::Browser {
                name,
                system,
                state,
                until,
                hardware,
                stale,
            } => {
                let given = [("name", name.into()), ("system", system.into())];
                let browser = cx.text_with("admin.access.browser", &given);
                if state != "approved" {
                    let id = format!("admin.access.browser.{state}");
                    with(&id, "browser", browser, cx).to_string()
                } else {
                    let given = [
                        ("browser", browser.into()),
                        ("until", when(*until, cx).into()),
                    ];
                    let held = if *hardware {
                        "admin.access.hardware"
                    } else {
                        "admin.access.inBrowser"
                    };
                    let mut said = vec![cx.text_with(held, &given)];
                    said.extend(stale.then(|| cx.text("admin.access.reverify")));
                    said.join(" ")
                }
            }
            Detail::GrantRemoved { subject, everyone } => {
                let subject = if *everyone {
                    cx.text("admin.notices.kind.organization")
                } else {
                    let subject = subject.clone().map(SharedString::from);
                    subject.unwrap_or_else(unknown)
                };
                let given = [("subject", subject.into()), ("by", self.by(cx).into())];
                cx.text_with("admin.access.removed", &given).to_string()
            }
            Detail::Administrative { capability } => {
                let given = [
                    ("capability", capability.into()),
                    ("by", self.by(cx).into()),
                ];
                cx.text_with("admin.access.adminChange", &given).to_string()
            }
            Detail::Other => return None,
        };
        Some(words)
    }
    fn words(&self, answer: &Answered, cx: &App) -> String {
        if let Some(words) = self
            .detail
            .as_ref()
            .and_then(|detail| self.detailed(detail, cx))
        {
            return words;
        }
        let person = &answer.person;
        match (self.kind.as_str(), self.allows) {
            ("membership", _) if !person.member => cx.text("admin.access.inactive").into(),
            ("membership", _) => {
                let role = role_in_workspace(person.role.as_deref(), cx);
                with("admin.access.active", "role", role, cx).into()
            }
            ("role", Some(true)) if answer.owner => cx.text("admin.access.owner").into(),
            ("role", Some(true)) => {
                let held = answer.role.as_deref().unwrap_or_default();
                let given = [
                    ("role", role(held, cx).into()),
                    ("sources", sources(answer, cx).into()),
                ];
                cx.text_with("admin.access.granted", &given).into()
            }
            ("role", _) if answer.role.is_none() => {
                let words = if person.member {
                    "admin.access.notShared"
                } else {
                    "admin.access.inactiveRole"
                };
                cx.text(words).into()
            }
            ("browser", Some(false)) => cx.text("admin.access.noneApproved").into(),
            (kind, Some(false)) => {
                let rule = cx.text(&format!("admin.access.kind.{kind}"));
                let mut said = vec![with("admin.access.limited", "rule", rule, cx).to_string()];
                said.extend(self.setting.clone());
                let needed = self.role.as_deref();
                let needed =
                    needed.map(|held| with("admin.access.needs", "role", role(held, cx), cx));
                said.extend(needed.map(String::from));
                let place = self.r#where.clone();
                let place = place.map(|place| with("admin.access.where", "where", place, cx));
                said.extend(place.map(String::from));
                said.join(" ")
            }
            _ => self.message.clone(),
        }
    }
    /// The whole line: what it is about, the reason, and when it was.
    pub fn said(&self, answer: &Answered, cx: &App) -> String {
        let kind = cx.text(&format!("admin.access.kind.{}", self.kind));
        let given = [
            ("kind", kind.into()),
            ("reason", self.words(answer, cx).into()),
        ];
        let said = cx.text_with("admin.why.reason", &given);
        format!("{said} {}", when(self.at, cx)).trim().to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_reason_keeps_what_its_detail_holds() {
        let answer = json!({ "more": [
            { "kind": "browser", "message": "", "detail": { "type": "browser", "name": "Chrome", "system": "macOS",
                "state": "approved", "until": 1.0, "hardware": true, "stale": false } },
            { "kind": "protection", "message": "", "detail": { "type": "protection", "onFile": true, "setting": {
                "approvers": "managers", "approvalDays": 90, "reverifyHours": 16, "exportVerify": true } } },
            { "kind": "revocation", "message": "", "detail": { "type": "later" } },
        ] });
        let reasons = at_place(&answer, "/more");
        assert!(matches!(
            &reasons[0].detail,
            Some(Detail::Browser { hardware: true, .. })
        ));
        assert!(matches!(
            &reasons[1].detail,
            Some(Detail::Protection { on_file: true, .. })
        ));
        assert!(matches!(&reasons[2].detail, Some(Detail::Other)));
        assert!(at_place(&answer, "/revocations").is_empty());
    }
}
