//! The rules agents keep to in one area, for the organization, a department or a group. Each is a setting, which the
//! layers below can make narrower and never wider.

use crate::{common::*, intelligence::feature_name};
use ows_api::models::feature_list::Feature;
use ows_ui::parts::button;

#[derive(Clone, Copy, PartialEq)]
pub enum Area {
    Meetings,
    Spaces,
    Pending,
}
/// What an area is called in the texts, its rules, its limits, and the AI features it depends on.
struct Kind {
    name: &'static str,
    rules: &'static [&'static str],
    limits: &'static [&'static str],
    features: &'static [&'static str],
}
const MEETINGS: Kind = Kind {
    name: "meetings",
    rules: &[
        "copilot.agentHosts",
        "copilot.agentAttends",
        "copilot.agentHearsMeetings",
        "copilot.agentHearsWithGuests",
        "copilot.agentHostRemoveParticipant",
        "copilot.agentHostEndCall",
        "copilot.agentHostRecord",
        "copilot.agentHostAdmit",
        "copilot.agentHostMute",
        "copilot.agentHostLock",
        "copilot.agentHostMessage",
        "copilot.agentHostAgenda",
    ],
    limits: &[
        "models.budget.meetingLimit",
        "copilot.callUnpromptedPerHour",
        "copilot.callUnpromptedCooldownSeconds",
        "copilot.callSpeakingShare",
        "meet.agentHostingMinutes",
    ],
    features: &[
        "copilot.callHosting",
        "meet.agentSpeech",
        "transcription.live",
    ],
};
const SPACES: Kind = Kind {
    name: "spaces",
    rules: &[
        "copilot.agentManagesSpaces",
        "copilot.agentSpaceManagedMode",
        "copilot.agentOrganizationAgentSpaces",
        "copilot.agentSpacePin",
        "copilot.agentSpaceDecisionLog",
        "copilot.agentSpaceAdmit",
        "copilot.agentSpaceTodos",
        "copilot.agentSpaceSummaries",
        "copilot.agentSpaceAnswer",
    ],
    limits: &[
        "models.budget.spaceMonthlyLimit",
        "chat.agents.perHour",
        "chat.agents.perDay",
        "chat.agents.perThread",
        "chat.agents.waitSeconds",
    ],
    features: &[
        "chat.spaceSummaries",
        "chat.spaceTodos",
        "knowledge.answers",
    ],
};
const PENDING: Kind = Kind {
    name: "pending",
    rules: &[
        "copilot.pendingChanges.ownRequests",
        "copilot.pendingChanges.autonomous",
        "copilot.pendingChanges.detailDeleteCells",
        "copilot.pendingChanges.detailDeleteParagraphs",
    ],
    limits: &[
        "office.worktree.staleResyncDays",
        "office.worktree.staleDiscardDays",
    ],
    features: &[],
};
fn kind(area: Area) -> &'static Kind {
    match area {
        Area::Meetings => &MEETINGS,
        Area::Spaces => &SPACES,
        Area::Pending => &PENDING,
    }
}

/// The settings of a page's areas for one scope. The limits are the organization's alone.
pub struct Controls {
    /// Whom the rules that are shown are for. The tabs share it, as they are of one place.
    pub scope: Scope,
    areas: &'static [Area],
    rules: Vec<Entity<Settings>>,
    limits: Vec<Entity<Settings>>,
}
/// A page that shows rules of agents and lets one choose for whom.
pub trait Ruled: Sheet {
    fn controls(&mut self) -> &mut Controls;
}
impl Controls {
    pub fn new(areas: &'static [Area], scope: Scope, window: &mut Window, cx: &mut App) -> Self {
        let mut of = |scope: Scope, keys: &'static [&'static str]| {
            let keep = move |setting: &ows_api::admin::setting_list::Setting| {
                keys.contains(&setting.key.as_str())
            };
            Settings::new(scope, keep, window, cx)
        };
        let kinds = || areas.iter().map(|area| kind(*area));
        Self {
            rules: kinds().map(|kind| of(scope.clone(), kind.rules)).collect(),
            limits: kinds()
                .map(|kind| of(Scope::Organization, kind.limits))
                .collect(),
            areas,
            scope,
        }
    }
    pub fn draw<S: Ruled>(
        &self,
        area: Area,
        features: &[Feature],
        cx: &mut Context<Board<S>>,
    ) -> Parts {
        let Some(at) = self.areas.iter().position(|one| *one == area) else {
            return vec![];
        };
        let area = kind(area);
        let words =
            |part: &str| cx.text(&format!("admin.copilot.adminControls.{}.{part}", area.name));
        let hint = cx.text("admin.copilot.adminControls.narrowingHint");
        let mut parts = vec![
            quiet(words("lead"), cx).into_any_element(),
            block(words("rulesHeading"), Some(hint), vec![], cx)
                .child(self.rules[at].clone())
                .into_any_element(),
        ];
        if self.scope == Scope::Organization {
            let label = "admin.copilot.adminControls.openAiModels";
            let models = also("models", label, cx, |_, window, cx| {
                open(
                    Route::of(["admin", "p", "models.ai", "policies"]),
                    window,
                    cx,
                );
            });
            let lead = cx.text("admin.copilot.adminControls.budgetsLinkLead");
            let limits = block(words("limitsHeading"), Some(lead), vec![models], cx);
            parts.push(limits.child(self.limits[at].clone()).into_any_element());
        }
        let ours = features
            .iter()
            .filter(|one| area.features.contains(&one.id.as_str()));
        let ours: Parts = ours.map(|one| draw_feature(one, cx)).collect();
        if !ours.is_empty() {
            let manage = also(
                "features",
                "admin.assistant.features",
                cx,
                |_, window, cx| {
                    open(
                        Route::of(["admin", "p", "models.ai", "features"]),
                        window,
                        cx,
                    );
                },
            );
            let title = cx.text("admin.copilot.adminControls.featuresHeading");
            let part = block(title, None, vec![manage], cx).child(lines(ours, cx));
            parts.push(part.into_any_element());
        }
        parts
    }
}
fn draw_feature(feature: &Feature, cx: &App) -> AnyElement {
    let (words, tone) = match feature.availability.state.as_str() {
        _ if !feature.enabled => (cx.text("admin.copilot.adminControls.off"), Tone::Plain),
        "ready" => (cx.text("admin.copilot.adminControls.ready"), Tone::Good),
        other => (
            cx.text(&format!("admin.copilot.adminControls.outcome.{other}")),
            Tone::Look,
        ),
    };
    let reason = feature
        .availability
        .reason
        .clone()
        .filter(|_| feature.enabled);
    let back = vec![state(words, tone, cx).into_any_element()];
    let reason = reason.map(SharedString::from);
    line(None, feature_name(feature, cx), reason, back, cx).into_any_element()
}

/// A scope as the capabilities name it.
pub fn place(scope: &Scope) -> (&'static str, Option<String>) {
    match scope {
        Scope::Organization | Scope::Deployment => ("organization", None),
        Scope::Department(id) => ("department", Some(id.clone())),
        Scope::Group(id) => ("group", Some(id.clone())),
    }
}
/// The button that says whom the rules are for, and asks for another.
pub fn draw_scope<S: Ruled>(scope: &Scope, cx: &Context<Board<S>>) -> AnyElement {
    let name = match scope {
        Scope::Department(id) => Known::department(id, cx),
        Scope::Group(id) => Known::group(id, cx),
        _ => cx.text("admin.copilot.adminControls.scope.organization"),
    };
    let label = cx.text("admin.copilot.adminControls.scope");
    button("scope")
        .label(format!("{label}: {name}"))
        .on_click(cx.listener(|board, _, window, cx| ask_scope(board, window, cx)))
        .named("scope")
        .into_any_element()
}
fn ask_scope<S: Ruled>(board: &mut Board<S>, window: &mut Window, cx: &mut Context<Board<S>>) {
    let known = Known::of(cx);
    let groups = known.groups.clone();
    let departments = known.departments.clone();
    let mut kinds = vec![(
        "organization",
        "admin.copilot.adminControls.scope.organization",
    )];
    if !departments.is_empty() {
        kinds.push((
            "department",
            "admin.copilot.adminControls.cadence.scopeDepartment",
        ));
    }
    if !groups.is_empty() {
        kinds.push(("group", "admin.copilot.adminControls.scope.group"));
    }
    let kinds = kinds
        .into_iter()
        .map(|(kind, name)| Choice::from((kind, cx.text(name))));
    let kinds: Vec<_> = kinds.collect();
    let (now, id) = place(&board.sheet.controls().scope);
    let id = id.unwrap_or_default();
    let form = Form::new(window, cx, |form| {
        form.one("kind", "admin.copilot.adminControls.scope", now, kinds)
            .pick(
                "department",
                "admin.copilot.adminControls.cadence.department",
                if now == "department" { &id } else { "" },
                departments,
            )
            .needed()
            .when("kind", &["department"])
            .pick(
                "group",
                "admin.copilot.adminControls.group",
                if now == "group" { &id } else { "" },
                groups,
            )
            .needed()
            .when("kind", &["group"]);
    });
    let ask = asking(
        "admin.copilot.adminControls.scope",
        "admin.assistant.show",
        cx,
    );
    let work = |_: &Api, given: &Given| {
        Ok(match given.text("kind").as_str() {
            "department" => Scope::Department(given.text("department")),
            "group" => Scope::Group(given.text("group")),
            _ => Scope::Organization,
        })
    };
    board.ask_then(ask, form, window, cx, work, |board, scope, window, cx| {
        let controls = board.sheet.controls();
        *controls = Controls::new(controls.areas, scope, window, cx);
    });
}
