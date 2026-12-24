//! Giving administration to people and groups, whole or for a department, and taking it back.

use super::*;

/// Whether they can give someone a role that administers. An administrator of a department needs that very right in it.
pub fn may_assign(person: Option<&Member>, cx: &App) -> bool {
    Known::may(ROLES, cx) && person.is_none_or(|person| Known::is_whole(cx) || is_plain(person))
}
/// Whether they can hand a department over, to someone or at all. They need one of which they may do so.
pub fn may_delegate(person: Option<&Member>, cx: &App) -> bool {
    person.is_none_or(|person| Known::is_whole(cx) || is_plain(person))
        && !Known::departments_for(DELEGATES, cx).is_empty()
}
/// The organization's own administrators are above whoever administers a part of it.
fn is_plain(person: &Member) -> bool {
    person.role == "member"
}
/// Whether they can take a grant back: only what they hold themselves, wherever it reaches.
pub fn may_revoke(one: &Holding, cx: &App) -> bool {
    if Known::is_whole(cx) {
        return true;
    }
    let holder = Known::of(cx).people.get(&one.holder);
    if one.kind == "user" && holder.is_some_and(|person| !is_plain(person)) {
        return false;
    }
    let first = if one.delegated { DELEGATES } else { ROLES };
    let mut needed = one.privileges.iter().map(String::as_str).chain([first]);
    let known = !one.privileges.is_empty();
    known
        && match &one.places {
            None => needed.all(|privilege| Known::may_everywhere(privilege, cx)),
            Some(places) => needed.all(|privilege| {
                let mut places = places.iter();
                places.all(|(id, below)| Known::may_in(privilege, id, *below, cx))
            }),
        }
}
/// Whether they can give a role in all of the organization, or with a department in that one.
fn may_give(role: &Role, department: Option<&str>, cx: &App) -> bool {
    if Known::is_whole(cx) {
        return department.is_none() || role.department_scopable;
    }
    let mut needed = role.privileges.iter().map(String::as_str).chain([ROLES]);
    role.all_privileges != Some(true)
        && match department {
            None => needed.all(|privilege| Known::may_everywhere(privilege, cx)),
            Some(id) => {
                role.department_scopable
                    && needed.all(|privilege| Known::may_in(privilege, id, false, cx))
            }
        }
}

pub fn revoke<S: Sheet>(
    board: &mut Board<S>,
    one: Holding,
    window: &mut Window,
    cx: &mut Context<Board<S>>,
) {
    let (title, lead) = if one.delegated {
        (
            "admin.organization.adminscopes.revokeTitle",
            "admin.organization.adminscopes.revokeLead",
        )
    } else {
        (
            "admin.organization.adminroles.assignments.revokeTitle",
            "admin.organization.adminroles.assignments.revokeLead",
        )
    };
    let words = (
        with(title, "name", &one.name, cx),
        cx.text(lead),
        cx.text("admin.organization.adminscopes.revoke"),
    );
    board.sure(
        words,
        true,
        "admin.people.revoked",
        window,
        cx,
        move |api| {
            let id = one.id.clone();
            if one.delegated {
                api.call::<AdminscopeRevoke>(&AdminscopeRevokeInput { id })
                    .map(|_| ())
            } else {
                api.call::<RoleAssignmentRevoke>(&RoleAssignmentRevokeInput { id })
                    .map(|_| ())
            }
        },
    );
}
/// Whom it is given to: a person or a group. `fixed` is someone who is known beforehand.
pub(super) fn recipient(form: &mut Making<'_, '_>, fixed: Option<&str>) {
    if let Some(id) = fixed {
        let name = Known::person(id, form.app());
        form.note_of(name);
        return;
    }
    let kinds = choices(
        "admin.organization.groups.kind.",
        ["user", "group"],
        form.app(),
    );
    let mut people = Known::colleagues("", form.app());
    if !Known::is_whole(form.app()) {
        let known = Known::of(form.app()).people.clone();
        people.retain(|one| known.get(&one.value).is_some_and(is_plain));
    }
    let groups = Known::of(form.app()).standard_groups.clone();
    form.one("kind", "admin.organization.groups.kind", "user", kinds)
        .pick(
            "person",
            "admin.organization.adminscopes.principal",
            "",
            people,
        )
        .needed()
        .when("kind", &["user"])
        .pick(
            "group",
            "admin.organization.adminscopes.principal",
            "",
            groups,
        )
        .needed()
        .help("admin.organization.adminscopes.eligibleGroups")
        .when("kind", &["group"]);
}
pub(super) fn chosen(given: &Given, fixed: Option<&String>) -> (String, String) {
    match fixed {
        Some(id) => ("user".into(), id.clone()),
        None if given.text("kind") == "group" => ("group".into(), given.text("group")),
        None => ("user".into(), given.text("person")),
    }
}
pub fn assign<S: Sheet>(
    board: &mut Board<S>,
    fixed: Option<String>,
    window: &mut Window,
    cx: &mut Context<Board<S>>,
) {
    let work = |api: &Api| api.call::<RoleList>(&RoleListInput::default());
    board.act_then(window, cx, work, move |board, answer, window, cx| {
        let mut departments = Known::of(cx).departments.clone();
        let mut offered = answer.roles;
        offered.retain(|role| {
            may_give(role, None, cx)
                || departments
                    .iter()
                    .any(|one| may_give(role, Some(&one.value), cx))
        });
        departments.retain(|one| Known::may_in(ROLES, &one.value, false, cx));
        let everywhere = Known::may_everywhere(ROLES, cx);
        let roles = offered.iter().map(|role| {
            let lead = role_text(&role.id, Some(&role.description), "description", cx);
            Choice::from((
                role.id.clone(),
                role_text(&role.id, Some(&role.name), "name", cx),
            ))
            .with(lead)
        });
        let roles: Vec<_> = roles.collect();
        let form = Form::new(window, cx, |form| {
            recipient(form, fixed.as_deref());
            if roles.is_empty() {
                form.note("admin.organization.grants.noRole");
            }
            let scopes = [
                ("organization", "admin.organization.adminroles.entireOrg"),
                (
                    "department",
                    "admin.organization.adminroles.specificDepartment",
                ),
            ];
            let mut scopes =
                Vec::from(scopes.map(|(scope, name)| Choice::from((scope, form.app().text(name)))));
            scopes.retain(|scope| everywhere || scope.value == "department");
            let first = scopes[0].value.clone();
            form.pick("role", "admin.organization.role", "", roles)
                .needed()
                .one(
                    "scope",
                    "admin.organization.adminroles.scope",
                    &first,
                    scopes,
                )
                .help("admin.roles.scope.lead")
                .pick(
                    "department",
                    "admin.organization.adminscopes.department",
                    "",
                    departments,
                )
                .needed()
                .when("scope", &["department"])
                .yes(
                    "below",
                    "admin.organization.departments.includeDescendants",
                    true,
                )
                .when("scope", &["department"]);
        });
        let ask = asking(
            "admin.organization.adminroles.assignments.assign",
            "admin.roles.give",
            cx,
        );
        let fixed = fixed.clone();
        board.ask(
            ask,
            form,
            "admin.roles.given",
            window,
            cx,
            move |api, given| {
                let (principal_kind, principal_id) = chosen(given, fixed.as_ref());
                let scope_kind = given.text("scope");
                let scopes = (scope_kind == "department").then(|| {
                    vec![AssignScope {
                        department_id: given.text("department"),
                        include_descendants: given.yes("below"),
                    }]
                });
                api.call::<RoleAssignmentAssign>(&RoleAssignmentAssignInput {
                    role_id: given.text("role"),
                    principal_kind,
                    principal_id,
                    scope_kind,
                    scopes,
                    ..Default::default()
                })
            },
        );
    });
}
/// Hands a department over: to whom, and with which of the permissions there are for one.
pub fn delegate<S: Sheet>(
    board: &mut Board<S>,
    fixed: Option<String>,
    department: Option<String>,
    window: &mut Window,
    cx: &mut Context<Board<S>>,
) {
    let departments = Known::departments_for(DELEGATES, cx);
    // Who has one department to hand over need not look for it, and gives no more of it than they have.
    let department = department.or_else(|| match departments.as_slice() {
        [only] => Some(only.value.clone()),
        _ => None,
    });
    let below = departments
        .iter()
        .any(|one| Known::may_in(DELEGATES, &one.value, true, cx));
    let offered = DELEGATED.into_iter().filter(|id| *id != DELEGATES);
    let offered: Vec<_> = offered
        .filter(|id| Known::may(id, cx))
        .map(|id| {
            let text = format!("admin.organization.adminscopes.priv.{id}");
            Choice::from((id, cx.text(&text)))
        })
        .collect();
    let form = Form::new(window, cx, |form| {
        recipient(form, fixed.as_deref());
        let department = department.as_deref().unwrap_or_default();
        form.pick(
            "department",
            "admin.organization.adminscopes.department",
            department,
            departments,
        )
        .needed()
        .yes(
            "below",
            "admin.organization.departments.includeDescendants",
            below,
        )
        .ticks(
            "privileges",
            "admin.organization.adminscopes.permissions",
            ["people.manage", "departments.membership"].map(str::to_owned),
            offered,
        )
        .needed()
        .yes(DELEGATES, "admin.organization.grants.allow", false)
        .help("admin.organization.grants.delegateHint")
        .line("label", "admin.organization.grants.label", "");
    });
    let ask = asking(
        "admin.organization.adminscopes.assign",
        "admin.roles.give",
        cx,
    );
    board.ask(
        ask,
        form,
        "admin.roles.given",
        window,
        cx,
        move |api, given| {
            let (principal_kind, principal_id) = chosen(given, fixed.as_ref());
            let mut privileges = given.many("privileges");
            if given.yes(DELEGATES) {
                privileges.push(DELEGATES.into());
            }
            api.call::<AdminscopeAssign>(&AdminscopeAssignInput {
                principal_kind,
                principal_id,
                role: Some(
                    given
                        .some("label")
                        .unwrap_or_else(|| "department_admin".into()),
                ),
                scopes: vec![DelegationScope {
                    department_id: given.text("department"),
                    include_descendants: Some(given.yes("below")),
                }],
                privileges,
                ..Default::default()
            })
        },
    );
}
