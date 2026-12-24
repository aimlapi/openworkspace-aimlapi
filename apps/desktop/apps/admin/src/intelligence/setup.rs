//! AI models, Quick set-up: first the model of each role, then the features to turn on with it.

use super::{
    asked, feature_name,
    features::recommended,
    key_of,
    page::{Intelligence, Read},
    roles::role_name,
    sends, usable,
};
use crate::common::*;
use ows_api::models::{
    FeatureList, FeatureListInput, RoleList, RoleListInput, RoleUpdate, RoleUpdateInput,
    SetupConfirm, SetupConfirmInput, feature_list::Feature, role_list::Role,
};

type Page = Board<Intelligence>;
/// The roles, which are the fields of the first step.
const ROLES: [&str; 8] = [
    "chat",
    "fast",
    "vision",
    "embedding",
    "speech",
    "transcription",
    "translation",
    "image",
];
/// How the second step is answered: with what the workspace recommends, or by choosing each feature.
const RECOMMENDED: &str = "recommended";
const OWN: &str = "own";

/// The model a role has, or the one that is suggested for it.
fn first_model(role: &Role) -> String {
    let model = role.model.as_ref().or(role.suggestion.as_ref());
    model.map(key_of).unwrap_or_default()
}
/// Whether the workspace has a suggestion for the model that answers: it is a new connection's.
fn is_guided(roles: &[Role]) -> bool {
    let mut roles = roles.iter();
    roles.any(|role| role.role == "chat" && role.suggestion.is_some())
}

pub fn begin(board: &mut Page, window: &mut Window, cx: &mut Context<Page>) {
    board.act_then(window, cx, Read::from, ask_roles);
}
/// The roles in the order they are asked for: the one that answers and the quick one, then the others.
pub fn ask_roles(board: &mut Page, read: Read, window: &mut Window, cx: &mut Context<Page>) {
    let guided = is_guided(&read.roles);
    let known = read.roles.iter().filter_map(|role| {
        let field = ROLES.into_iter().find(|name| *name == role.role)?;
        Some((field, role.clone()))
    });
    let mut roles: Vec<_> = known.collect();
    let main = roles.iter().find(|(field, _)| *field == "chat");
    let main = main.map(|(_, role)| first_model(role)).unwrap_or_default();
    let mut models = read.models.iter();
    let sees = models.any(|model| {
        super::key(&model.connection, &model.model) == main
            && model.capabilities.iter().any(|one| one == "images-in")
    });
    // The main model reads images itself, unless another was chosen for that.
    roles.retain(|(field, role)| {
        let own = first_model(role);
        *field != "vision" || !sees || !(own.is_empty() || own == main)
    });
    let is_main = |field: &str| field == "chat" || !guided && field == "fast";
    roles.sort_by_key(|(field, _)| !is_main(field));
    let others = roles.iter().filter(|(field, _)| !is_main(field));
    let others = others.filter(|(_, role)| !first_model(role).is_empty());
    let others = counted("admin.models.setup.otherRoles", others.count(), cx);
    let form = Form::new(window, cx, |form| {
        form.note(if guided {
            "admin.models.setup.suggested"
        } else {
            "admin.models.setup.rolesLead"
        });
        let mut under = false;
        for (field, role) in &roles {
            if guided && !under && !is_main(field) {
                under = true;
                form.heading("admin.models.setup.others")
                    .note_of(others.clone());
            }
            let cx = form.app();
            let fitting = usable(&read.models, &read.connections, field, &[]);
            let unset = if fitting.is_empty() {
                "admin.models.setup.noCompatible"
            } else {
                "admin.models.roles.unset"
            };
            let mut models = vec![Choice::from((String::new(), cx.text(unset)))];
            models.extend(fitting);
            let name = role_name(field, cx);
            form.pick(
                field,
                "admin.models.roles.model",
                &first_model(role),
                models,
            )
            .called(name);
            if guided && *field == "chat" {
                form.needed();
            }
        }
    });
    let none = cx.text("admin.models.setup.chooseRole");
    let ask = asking(
        "admin.models.setup.stepRoles",
        "admin.models.setup.nextFeatures",
        cx,
    );
    board.ask_then(
        ask.width(580.),
        form,
        window,
        cx,
        move |api, given| {
            if roles.iter().all(|(field, _)| given.text(field).is_empty()) {
                return Err(gone(none.clone()));
            }
            for (field, role) in &roles {
                let chosen = given.text(field);
                if chosen == role.model.as_ref().map(key_of).unwrap_or_default() {
                    continue;
                }
                api.call::<RoleUpdate>(&RoleUpdateInput {
                    role: role.role.clone(),
                    expected_version: Some(role.version),
                    model: Some(asked(&chosen)),
                    ..Default::default()
                })?;
            }
            let roles = api.call::<RoleList>(&RoleListInput {})?.roles;
            let features = api.call::<FeatureList>(&FeatureListInput {})?.features;
            Ok((roles, features))
        },
        move |board, (roles, features), window, cx| {
            let read = Read {
                roles,
                features,
                ..read.clone()
            };
            choose(board, &read, guided, window, cx);
        },
    );
}
/// A feature that can be turned on as it is: every use that is on has a model proposed.
pub fn is_ready(feature: &Feature) -> bool {
    let mut uses = feature.uses.iter().filter(|one| one.enabled).peekable();
    !feature.withheld
        && feature.setup_issue.is_none()
        && uses.peek().is_some()
        && uses.all(|one| one.proposal.is_some())
}
/// What a feature waits for before it can be turned on.
fn lacks(feature: &Feature, roles: &[Role], cx: &App) -> SharedString {
    if feature.withheld {
        return cx.text("admin.models.features.withheldWhy");
    }
    if let Some(issue) = &feature.setup_issue {
        return issue.clone().into();
    }
    let uses = feature.uses.iter().filter(|one| one.enabled);
    let mut said: Vec<String> = uses
        .filter(|one| one.proposal.is_none())
        .map(|one| {
            let role = role_name(&one.role, cx).to_string();
            let mut roles = roles.iter();
            let bound = roles.find(|bound| bound.role == one.role);
            let bound = bound.and_then(|bound| bound.model.as_ref());
            let words = match bound.filter(|_| !one.needs.is_empty()) {
                Some(model) => {
                    let needs = one.needs.iter();
                    let needs =
                        needs.map(|need| cx.text(&format!("admin.models.capability.{need}")));
                    let given = [
                        ("role", role.into()),
                        ("model", model.model.clone().into()),
                        ("needs", needs.collect::<Vec<_>>().join(", ").into()),
                    ];
                    cx.text_with("admin.models.setup.features.missingCapabilities", &given)
                }
                None => with("admin.models.setup.features.missingRole", "role", role, cx),
            };
            words.to_string()
        })
        .collect();
    said.dedup();
    if said.is_empty() {
        return cx.text("admin.models.setup.features.noModel");
    }
    said.join(" \u{b7} ").into()
}
fn choose(
    board: &mut Page,
    read: &Read,
    guided: bool,
    window: &mut Window,
    cx: &mut Context<Page>,
) {
    let features = &read.features;
    let off = features.iter().filter(|feature| !feature.enabled);
    let (ready, waiting): (Vec<_>, Vec<_>) = off.partition(|feature| is_ready(feature));
    if ready.is_empty() && waiting.is_empty() {
        return toast(cx.text("admin.models.setup.allOn"), window, cx);
    }
    let choices_of = |runs: &str| {
        let ready = ready.iter().filter(|feature| feature.runs == runs);
        let choices = ready.map(|feature| {
            let models = feature.uses.iter().filter_map(|one| one.proposal.as_ref());
            let model = models.map(|model| super::label(&read.models, model)).next();
            let told = format!(
                "{} \u{b7} {}",
                model.unwrap_or_default(),
                sends(feature, cx)
            );
            Choice::from((feature.id.clone(), feature_name(feature, cx))).with(told)
        });
        choices.collect::<Vec<_>>()
    };
    let (on_demand, by_itself) = (choices_of("asked"), choices_of("itself"));
    let proposed = ready
        .iter()
        .filter(|one| one.proposed && one.runs == "asked");
    let proposed: Vec<_> = proposed.map(|one| one.id.clone()).collect();
    let offered = ready.iter().filter(|one| one.recommended == Some(true));
    let offered: Vec<&Feature> = offered.copied().collect();
    let more = (!waiting.is_empty()).then(|| {
        let title = counted(
            "admin.models.setup.features.unavailableSummary",
            waiting.len(),
            cx,
        );
        let each = waiting.iter().map(|feature| {
            let why = lacks(feature, &read.roles, cx);
            format!("{}: {why}", feature_name(feature, cx))
        });
        format!("{title}\n{}", each.collect::<Vec<_>>().join("\n"))
    });
    let ways = [
        (RECOMMENDED, "admin.models.setup.recommendations.enable"),
        (OWN, "admin.models.setup.customize"),
    ];
    let ways: Vec<_> = ways
        .into_iter()
        .map(|(way, name)| Choice::from((way, cx.text(name))))
        .collect();
    let told = recommended(&offered, cx);
    let form = Form::new(window, cx, |form| {
        form.note("admin.models.setup.lead");
        // What is recommended goes with one press where the workspace knows the organization is new to it.
        let first = if guided { RECOMMENDED } else { OWN };
        if !offered.is_empty() {
            form.open("way", "admin.models.setup.way", first, ways);
            for words in told {
                form.note_of(words).when("way", &[RECOMMENDED]);
            }
        }
        let own = |form: &mut Making| {
            if !offered.is_empty() {
                form.when("way", &[OWN]);
            }
        };
        if !on_demand.is_empty() {
            let label = "admin.models.setup.features.groupOnDemand";
            form.ticks("asked", label, proposed, on_demand);
            own(form);
        }
        if !by_itself.is_empty() {
            let label = "admin.models.setup.features.groupBackground";
            form.ticks("itself", label, [], by_itself);
            own(form);
        }
        if let Some(more) = more {
            form.note_of(more);
            own(form);
        }
    });
    // A feature that needs another is not turned on without it, and the other is never added silently: it may send more.
    let needs = features.iter().flat_map(|feature| {
        let needed = feature.setup_requires.iter().flatten();
        needed.map(|other| (feature.id.clone(), other.clone()))
    });
    let needs: Vec<_> = needs.collect();
    let on: Vec<_> = features
        .iter()
        .filter(|one| one.enabled)
        .map(|one| one.id.clone())
        .collect();
    let words = features.iter().map(|feature| {
        let name = feature_name(feature, cx);
        let words = with(
            "admin.models.setup.features.alsoSelect",
            "feature",
            name,
            cx,
        );
        (feature.id.clone(), words)
    });
    let words: Vec<_> = words.collect();
    let suggested: Vec<_> = offered.iter().map(|one| one.id.clone()).collect();
    let ask = asking(
        "admin.models.setup.stepFeatures",
        "admin.models.setup.confirm",
        cx,
    );
    board.ask_then(
        ask.width(620.),
        form,
        window,
        cx,
        move |api, given| {
            if given.text("way") == RECOMMENDED {
                let input = SetupConfirmInput {
                    features: suggested.clone(),
                    recommended_only: Some(true),
                };
                return Ok(api.call::<SetupConfirm>(&input)?.enabled.len());
            }
            let mut chosen = given.many("asked");
            chosen.extend(given.many("itself"));
            let lacking = needs.iter().find(|(feature, other)| {
                chosen.contains(feature) && !chosen.contains(other) && !on.contains(other)
            });
            if let Some((_, other)) = lacking {
                let words = words.iter().find(|(id, _)| id == other);
                return Err(gone(
                    words.map(|(_, words)| words.clone()).unwrap_or_default(),
                ));
            }
            if chosen.is_empty() {
                return Ok(0);
            }
            let input = SetupConfirmInput {
                features: chosen,
                recommended_only: None,
            };
            Ok(api.call::<SetupConfirm>(&input)?.enabled.len())
        },
        |board, count, _, cx| {
            board.sheet.enabled = (count > 0).then_some(count);
            board.touched(cx);
        },
    );
}
/// Said over the page once features were turned on, with where to go from here.
pub fn draw_done(count: usize, cx: &mut Context<Page>) -> AnyElement {
    let words = counted("admin.models.setup.enabled", count, cx);
    let label = "admin.models.setup.tryAssistant";
    let answers = Workspace::of(cx).has("copilot");
    let attempt = answers.then(|| {
        first("assistant", label, cx, |_, window, cx| {
            ows_ui::beside::ask(Route::of(["copilot"]), window, cx);
        })
    });
    let usage = also(
        "usage",
        "admin.models.tab.usage",
        cx,
        |board, window, cx| {
            board.turn_to(Route::of(["usage"]), window, cx);
        },
    );
    note("check_circle", words, Tone::Good, cx)
        .child(usage)
        .children(attempt)
        .into_any_element()
}
