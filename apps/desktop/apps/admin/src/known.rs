//! What the whole console knows: who is here and what they may do, the organization's settings, and the names of its
//! departments and groups. It is read once for all pages and again when something changed.

use gpui::{App, AppContext, Context, Entity, Global, SharedString, Subscription};
use ows_api::{
    admin::{
        RoleAssignmentList, RoleAssignmentListInput, SettingList, SettingListInput,
        setting_list::Setting,
    },
    organization::{
        AdminscopeList, AdminscopeListInput, DepartmentList, DepartmentListInput, GroupList,
        GroupListInput, MemberList, MemberListInput, member_list::Member,
    },
};
use ows_client::Api;
use ows_ui::{Calls, Loaded, Workspace, form::Choice, workspace::Organization};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

/// What `GET /workspace-api/session` says beyond who is signed in.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Session {
    pub enabled_suites: Vec<String>,
    pub models_configured: bool,
    /// The parts of the workspace that are off for the person.
    pub services_off: Vec<String>,
    pub workspaces: Vec<Organization>,
    pub methods: Vec<Method>,
}
/// A way to sign in. The workspace's own accounts begin somewhere; a deployment for one person has none.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Method {
    pub start: Option<serde_json::Value>,
}

/// What someone who is no administrator of the organization was given: the privileges in all of it, and in which
/// departments. Without grants the console is whole, or closed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Grants {
    pub organization: BTreeSet<String>,
    pub departments: BTreeMap<String, Vec<Place>>,
    /// Whether the role is the one that gives all there is, as an administrator of the organization has it.
    all: bool,
}
const EVERYTHING: &str = "prebuilt:super_admin";
/// A department, and whether what is below it belongs to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub department: String,
    pub below: bool,
}
impl Grants {
    pub fn is_empty(&self) -> bool {
        self.organization.is_empty() && self.departments.is_empty()
    }
    fn holds(&self, privilege: &str) -> bool {
        self.organization.contains(privilege) || self.departments.contains_key(privilege)
    }
    /// Whether a privilege reaches a department, and with `below` all that is under it too. The departments' paths
    /// say what is under what.
    fn reaches(&self, privilege: &str, at: &Place, paths: &BTreeMap<String, String>) -> bool {
        let under = |root: &str| match (paths.get(&at.department), paths.get(root)) {
            (Some(path), Some(root)) => is_in(path, root),
            _ => false,
        };
        let given = self.departments.get(privilege).into_iter().flatten();
        self.organization.contains(privilege)
            || given.into_iter().any(|given| {
                let same = given.department == at.department;
                (same && (given.below || !at.below)) || (given.below && under(&given.department))
            })
    }
    fn add(&mut self, privileges: Vec<String>, places: &[Place]) {
        for privilege in privileges {
            let known = self.departments.entry(privilege).or_default();
            known.extend(places.iter().cloned());
        }
    }
}
/// Whether a department is another one or somewhere under it, by their paths.
pub fn is_in(path: &str, root: &str) -> bool {
    path == root || path.starts_with(&format!("{}/", root.trim_end_matches('/')))
}

pub struct Known {
    pub session: Loaded<Session>,
    pub grants: Grants,
    /// None where the person has no part in the settings.
    pub settings: Loaded<Rc<Vec<Setting>>>,
    pub departments: Vec<Choice>,
    /// Where each of them stands in the tree.
    paths: BTreeMap<String, String>,
    pub groups: Vec<Choice>,
    /// Those whose members are kept by hand: the only ones that can be given administration.
    pub standard_groups: Vec<Choice>,
    /// Everyone in the organization, by their ids.
    pub people: Rc<BTreeMap<String, Member>>,
    /// Whether the names were read.
    has_names: bool,
    _heard: Subscription,
}
struct Shared(Entity<Known>);
impl Global for Shared {}

impl Known {
    pub fn begin(cx: &mut App) -> Entity<Self> {
        let known = cx.new(|cx| {
            let mut known = Self {
                session: Loaded::Waiting,
                grants: Grants::default(),
                settings: Loaded::Waiting,
                departments: vec![],
                paths: BTreeMap::new(),
                groups: vec![],
                standard_groups: vec![],
                people: Rc::default(),
                has_names: false,
                _heard: cx.follow(
                    &[
                        "admin.",
                        "organization.",
                        "workspace.",
                        "models.",
                        "authorization.",
                    ],
                    Self::again,
                ),
            };
            known.again(cx);
            known
        });
        cx.set_global(Shared(known.clone()));
        known
    }
    pub fn of(cx: &App) -> &Self {
        cx.global::<Shared>().0.read(cx)
    }
    pub fn entity(cx: &App) -> Entity<Self> {
        cx.global::<Shared>().0.clone()
    }
    /// Whether a page can be made. One that is made before the names are there offers nobody in its forms, and one
    /// that is made before the session leaves out what needs a model.
    pub fn is_ready(&self) -> bool {
        self.has_names && !matches!(self.session, Loaded::Waiting)
    }
    /// Reads everything again, after a change that is made here.
    pub fn refresh(cx: &mut App) {
        Self::entity(cx).update(cx, |known, cx| known.again(cx));
    }

    pub fn again(&mut self, cx: &mut Context<Self>) {
        let whole = Workspace::of(cx).me.administers();
        cx.work(
            move |api| {
                let grants = if whole {
                    Ok(Grants::default())
                } else {
                    granted(&api)
                };
                (api.get::<Session>("/workspace-api/session"), grants)
            },
            |known, (session, grants), _| {
                known.session.take(session);
                if let Ok(grants) = grants {
                    known.grants = grants;
                }
            },
        );
        let organization = SettingListInput {
            scope: "organization".into(),
            department_id: None,
            group_id: None,
        };
        cx.call::<SettingList>(organization, |known, answer, _| {
            known.settings.take(answer.map(Rc::new));
        });
        cx.work(
            |api| {
                let departments = api.call::<DepartmentList>(&DepartmentListInput::default());
                let groups = api.call::<GroupList>(&GroupListInput::default());
                let people = api.call::<MemberList>(&MemberListInput::default());
                (departments, groups, people)
            },
            |known, (departments, groups, people), _| {
                known.has_names = true;
                if let Ok(people) = people {
                    let people = people.into_iter();
                    let people = people.map(|person| (person.user_id.clone(), person));
                    known.people = Rc::new(people.collect());
                }
                if let Ok(answer) = departments {
                    let paths = answer.departments.iter();
                    let paths = paths.map(|one| (one.id.clone(), one.path.clone()));
                    known.paths = paths.collect();
                    known.departments = answer
                        .departments
                        .into_iter()
                        .filter(|department| department.state == "active")
                        .map(|department| {
                            let path = department.display_path.unwrap_or(department.name);
                            Choice::from((department.id, path_words(&path)))
                        })
                        .collect();
                }
                if let Ok(groups) = groups {
                    let by_hand = groups.iter().filter(|group| {
                        group.kind.as_deref().is_none_or(|kind| kind == "standard")
                    });
                    known.standard_groups = by_hand
                        .map(|group| Choice::from((group.id.clone(), group.name.clone())))
                        .collect();
                    known.groups = groups
                        .into_iter()
                        .map(|group| Choice::from((group.id, group.name)))
                        .collect();
                }
            },
        );
    }

    /// The whole console, as the organization's administrators have it.
    pub fn is_whole(cx: &App) -> bool {
        Workspace::of(cx).me.administers() || Self::of(cx).grants.all
    }
    /// Whether they run the deployment, and not only the organization.
    pub fn is_deployment(cx: &App) -> bool {
        let me = &Workspace::of(cx).me;
        me.scopes.iter().any(|scope| scope == "admin")
    }
    /// Whether they may do what is the organization's owners' alone.
    pub fn is_owner(cx: &App) -> bool {
        let organization = Workspace::of(cx).me.workspace.as_ref();
        Self::is_deployment(cx) || organization.is_some_and(|one| one.role == "owner")
    }
    /// Whether people sign in with accounts here.
    pub fn has_accounts(cx: &App) -> bool {
        let session = Self::of(cx).session.ready();
        session.is_some_and(|session| session.methods.iter().any(|one| one.start.is_some()))
    }
    /// Whether they hold a privilege, in the organization or in some department.
    pub fn may(privilege: &str, cx: &App) -> bool {
        Self::is_whole(cx) || Self::of(cx).grants.holds(privilege)
    }
    /// Whether they hold it in all of the organization.
    pub fn may_everywhere(privilege: &str, cx: &App) -> bool {
        Self::is_whole(cx) || Self::of(cx).grants.organization.contains(privilege)
    }
    /// Whether they hold it in one department, and with `below` in all that is under it too.
    pub fn may_in(privilege: &str, department: &str, below: bool, cx: &App) -> bool {
        let known = Self::of(cx);
        let department = department.to_owned();
        let at = Place { department, below };
        Self::is_whole(cx) || known.grants.reaches(privilege, &at, &known.paths)
    }
    /// The departments in which they hold a privilege.
    pub fn departments_for(privilege: &str, cx: &App) -> Vec<Choice> {
        let mut departments = Self::of(cx).departments.clone();
        departments.retain(|one| Self::may_in(privilege, &one.value, false, cx));
        departments
    }
    /// The organization a change is meant for, so that one sent after switching is refused.
    pub fn organization(cx: &App) -> Option<String> {
        let organization = Workspace::of(cx).me.workspace.as_ref();
        organization.map(|organization| organization.id.clone())
    }
    pub fn organization_name(cx: &App) -> SharedString {
        let organization = Workspace::of(cx).me.workspace.as_ref();
        organization
            .map(|organization| organization.name.clone())
            .unwrap_or_default()
            .into()
    }
    pub fn department(id: &str, cx: &App) -> SharedString {
        name_of(id, &Self::of(cx).departments)
    }
    pub fn group(id: &str, cx: &App) -> SharedString {
        name_of(id, &Self::of(cx).groups)
    }
    /// Someone's name, or their id where they are no one the console knows.
    pub fn person(id: &str, cx: &App) -> SharedString {
        let person = Self::of(cx).people.get(id);
        person
            .map_or(id, |person| person.name.as_str())
            .to_owned()
            .into()
    }
    /// Everyone who is active, but for one: for a field that chooses among them.
    pub fn colleagues(without: &str, cx: &App) -> Vec<Choice> {
        let people = Self::of(cx).people.values();
        let mut people: Vec<_> = people
            .filter(|person| {
                person.state == "active" && person.role != "guest" && person.user_id != without
            })
            .map(|person| {
                Choice::from((person.user_id.clone(), person.name.clone()))
                    .with(person.email.clone().unwrap_or_default())
            })
            .collect();
        people.sort_by(|a, b| a.name.cmp(&b.name));
        people
    }
    pub fn setting<'a>(key: &str, cx: &'a App) -> Option<&'a Setting> {
        let settings = Self::of(cx).settings.ready()?;
        settings.iter().find(|setting| setting.key == key)
    }
}

fn name_of(id: &str, choices: &[Choice]) -> SharedString {
    choices
        .iter()
        .find(|choice| choice.value == id)
        .map_or_else(|| id.to_owned().into(), |choice| choice.name.clone())
}

/// What the person's admin roles give, from both places that hold them.
fn granted(api: &Api) -> ows_client::api::Answer<Grants> {
    let mut grants = Grants::default();
    let scopes = api.call::<AdminscopeList>(&AdminscopeListInput {
        mine: Some(true),
        ..Default::default()
    })?;
    for scope in scopes.scopes {
        let places = scope.scopes.into_iter().map(|one| Place {
            department: one.department_id,
            below: one.include_descendants,
        });
        grants.add(scope.privileges, &places.collect::<Vec<_>>());
    }
    let roles = api.call::<RoleAssignmentList>(&RoleAssignmentListInput {
        mine: Some(true),
        ..Default::default()
    })?;
    for role in roles.assignments {
        let privileges = role.effective_privileges.unwrap_or_default();
        if role.scope_kind == "department" {
            let places = role.scopes.into_iter().map(|one| Place {
                department: one.department_id,
                below: one.include_descendants,
            });
            grants.add(privileges, &places.collect::<Vec<_>>());
        } else {
            grants.all |= role.role_id == EVERYTHING;
            grants.organization.extend(privileges);
        }
    }
    Ok(grants)
}

/// `/Sales/Field` as `Sales / Field`.
pub fn path_words(path: &str) -> String {
    let parts: Vec<_> = path.split('/').filter(|part| !part.is_empty()).collect();
    parts.join(" / ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(department: &str, below: bool) -> Place {
        let department = department.to_owned();
        Place { department, below }
    }

    #[test]
    fn a_privilege_reaches_what_is_below_only_where_it_was_given_with_it() {
        let paths = [
            ("sales", "/sales"),
            ("field", "/sales/field"),
            ("salesmen", "/salesmen"),
        ];
        let paths = paths.map(|(id, path)| (id.to_owned(), path.to_owned()));
        let paths = BTreeMap::from(paths);
        let mut grants = Grants::default();
        grants.add(vec!["people.manage".into()], &[place("sales", true)]);
        grants.add(vec!["groups.department".into()], &[place("sales", false)]);
        let reaches = |privilege: &str, at: Place| grants.reaches(privilege, &at, &paths);
        assert!(reaches("people.manage", place("field", true)));
        assert!(reaches("people.manage", place("sales", true)));
        assert!(!reaches("people.manage", place("salesmen", false)));
        assert!(reaches("groups.department", place("sales", false)));
        assert!(!reaches("groups.department", place("sales", true)));
        assert!(!reaches("groups.department", place("field", false)));
        assert!(!reaches("departments.manage", place("sales", false)));
        let everywhere = Grants {
            organization: BTreeSet::from(["departments.manage".to_owned()]),
            ..Default::default()
        };
        assert!(everywhere.reaches("departments.manage", &place("salesmen", true), &paths));
    }
}
