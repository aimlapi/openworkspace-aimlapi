//! Publishing a form: who may fill it in, its address, and closing it again.

use crate::{Forms, link_of, place};
use gpui::{
    AnyElement, AppContext, ClipboardItem, Context, Entity, IntoElement, ParentElement, Render,
    SharedString, Styled, Window, div, px,
};
use gpui_component::{
    Disableable, WindowExt, button::ButtonVariants, menu::DropdownMenu, radio::Radio,
};
use ows_api::{
    forms::{
        FormGet, FormGetInput, FormGetOutput, FormPublish, FormPublishInput, FormUnpublish,
        FormUnpublishInput, FormUpdate, FormUpdateInput, PolicyGet, PolicyGetInput,
        form_create::{Audience as Audience2, Department, Publishing as Publishing2},
        form_get::Audience,
        form_list::Form,
    },
    organization::{DepartmentList, DepartmentListInput, RoleList, RoleListInput},
};
use ows_ui::{
    Calls, Loaded, Named, Paints, Words, fields,
    parts::{
        Ask, banner, column, failed, field, menu_item, row, small_button, switch, symbol,
        tiny_icon_button, toast, toast_problem, waiting,
    },
    pick::People,
};

/// Whom a form can be for, in the page's order, with their texts.
const KINDS: [(&str, &str); 6] = [
    ("organization", "forms.audience.organization"),
    ("users", "forms.audience.users"),
    ("groups", "forms.audience.groups"),
    ("org_roles", "forms.audience.orgRoles"),
    ("departments", "forms.audience.departments"),
    ("public", "forms.audience.public"),
];

/// Departments or roles: those there are, and those the form is for.
struct Units {
    offered: Loaded<Vec<(String, SharedString)>>,
    chosen: Vec<String>,
}
impl Default for Units {
    fn default() -> Self {
        Self {
            offered: Loaded::Waiting,
            chosen: vec![],
        }
    }
}
/// Which of the two, with the name and the texts of its field.
#[derive(Clone, Copy)]
struct Which {
    name: &'static str,
    label: &'static str,
    add: &'static str,
    icon: &'static str,
    of: fn(&mut Publish) -> &mut Units,
}
const ROLES: Which = Which {
    name: "pick-role",
    label: "forms.audience.orgRoles",
    add: "forms.publish.selectRole",
    icon: "badge",
    of: |publish| &mut publish.roles,
};
const DEPARTMENTS: Which = Which {
    name: "pick-department",
    label: "forms.audience.departments",
    add: "forms.publish.selectDepartment",
    icon: "domain",
    of: |publish| &mut publish.departments,
};

pub struct Publish {
    forms: Entity<Forms>,
    form: Form,
    read: Loaded<FormGetOutput>,
    kind: String,
    people: Entity<People>,
    groups: Entity<People>,
    roles: Units,
    departments: Units,
    /// Whether the people of the departments under the chosen ones may fill it in too.
    those_under: bool,
    /// Whether the organization allows forms anyone on the internet may fill in.
    public: bool,
    accepting: bool,
    /// Whether it was to be published for people, and none was chosen.
    nobody: bool,
}

impl Forms {
    pub(crate) fn publish(&mut self, form: &Form, window: &mut Window, cx: &mut Context<Self>) {
        let forms = cx.entity();
        let (form, published) = (form.clone(), form.status == "published");
        let dialog = cx.new(|cx| Publish::new(forms, form, window, cx));
        let shown = dialog.clone();
        let action = if published {
            "forms.save"
        } else {
            "forms.publish"
        };
        Ask::new(cx.text("forms.publishAndShare"), cx.text(action))
            .width(520.)
            .open(
                move |_, _| shown.clone().into_any_element(),
                move |window, cx| dialog.update(cx, |dialog, cx| dialog.publish(window, cx)),
                window,
                cx,
            );
    }
}

impl Publish {
    fn new(forms: Entity<Forms>, form: Form, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (say_people, say_groups) = (cx.text("forms.findPeople"), cx.text("forms.findGroups"));
        let people = cx.new(|cx| People::new(say_people, window, cx));
        let groups = cx.new(|cx| People::new(say_groups, window, cx).finds(&["group"], &["group"]));
        for field in [&people, &groups] {
            cx.observe(field, |this, field, cx| {
                if this.nobody && !field.read(cx).chosen().is_empty() {
                    this.nobody = false;
                    cx.notify();
                }
            })
            .detach();
        }
        cx.read::<PolicyGet>("", PolicyGetInput {}, |this: &mut Self, answer, cx| {
            this.public = answer.is_ok_and(|policy| policy.public_allowed["value"] == true);
            cx.notify();
        });
        let mut this = Self {
            forms,
            form,
            read: Loaded::Waiting,
            kind: "organization".into(),
            people,
            groups,
            roles: Units::default(),
            departments: Units::default(),
            those_under: true,
            public: false,
            accepting: true,
            nobody: false,
        };
        this.read(cx);
        this.read_units(cx);
        this
    }

    fn read_units(&mut self, cx: &mut Context<Self>) {
        self.roles.offered = Loaded::Waiting;
        self.departments.offered = Loaded::Waiting;
        cx.read::<RoleList>("", RoleListInput::default(), |this, answer, cx| {
            this.roles.offered.take(answer.map(|answer| {
                let roles = answer.roles.into_iter();
                roles.map(|one| (one.id, one.name.into())).collect()
            }));
            cx.notify();
        });
        let input = DepartmentListInput {
            include_archived: Some(false),
            ..Default::default()
        };
        cx.read::<DepartmentList>("", input, |this, answer, cx| {
            this.departments.offered.take(answer.map(|answer| {
                let all = answer.departments.into_iter().map(|one| {
                    // The path of a department begins with a slash, which says nothing to a reader.
                    let path = one.display_path.unwrap_or(one.name);
                    let name = path.trim_start_matches('/').to_owned();
                    (one.id, SharedString::from(name))
                });
                let mut all: Vec<_> = all.collect();
                all.sort_by(|one, other| one.1.cmp(&other.1));
                all
            }));
            cx.notify();
        });
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let input = FormGetInput {
            id: self.form.id.clone(),
        };
        cx.read::<FormGet>("", input, |this, answer, cx| {
            this.read.take(answer);
            let publishing = this
                .read
                .ready()
                .and_then(|read| read.form.as_ref()?.publishing.clone());
            if let Some(publishing) = publishing {
                this.accepting = publishing.accepting_responses.unwrap_or(true);
                if let Some(audience) = publishing.audience {
                    this.take(audience, cx);
                }
            }
            cx.notify();
        });
    }

    fn take(&mut self, audience: Audience, cx: &mut Context<Self>) {
        let (people, groups) = (audience.user_ids, audience.group_ids);
        self.people.update(cx, |field, cx| {
            field.set_ids("person", people.unwrap_or_default(), cx);
        });
        self.groups.update(cx, |field, cx| {
            field.set_ids("group", groups.unwrap_or_default(), cx);
        });
        self.roles.chosen = audience.org_role_ids.unwrap_or_default();
        let departments = audience.departments.unwrap_or_default();
        // The page has one answer for all of them, the first one's.
        self.those_under = departments
            .first()
            .is_none_or(|department| department.include_descendants);
        let ids = departments.into_iter().map(|one| one.department_id);
        self.departments.chosen = ids.collect();
        self.kind = audience.kind;
    }

    fn audience(&self, cx: &gpui::App) -> Audience2 {
        let mut audience = Audience2 {
            kind: self.kind.clone(),
            ..Default::default()
        };
        match self.kind.as_str() {
            "users" => audience.user_ids = Some(self.people.read(cx).ids()),
            "groups" => audience.group_ids = Some(self.groups.read(cx).ids()),
            "org_roles" => audience.org_role_ids = Some(self.roles.chosen.clone()),
            "departments" => {
                let chosen = self.departments.chosen.iter().map(|id| Department {
                    department_id: id.clone(),
                    include_descendants: self.those_under,
                });
                audience.departments = Some(chosen.collect());
            }
            _ => {}
        }
        audience
    }

    /// Answers whether the dialog may close: it stays when nobody was chosen, or while the form is read.
    fn publish(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.read.ready().is_none() {
            return false;
        }
        let audience = self.audience(cx);
        self.nobody = is_for_nobody(&audience);
        if self.nobody {
            cx.notify();
            return false;
        }
        let input = FormPublishInput {
            id: self.form.id.clone(),
            audience: Some(audience),
            publishing: None,
        };
        let forms = self.forms.clone();
        let mut form = self.form.clone();
        forms.update(cx, |_, cx| {
            cx.call_in::<FormPublish>(window, input, move |this, answer, window, cx| {
                match answer {
                    Ok(answer) => {
                        form.status = answer.form.status;
                        let public = answer.form.publishing.and_then(|it| it.audience);
                        form.public_token = answer
                            .form
                            .public_token
                            .filter(|_| public.is_some_and(|audience| audience.kind == "public"));
                        this.say_published(&form, window, cx);
                    }
                    Err(error) => toast_problem(&error, window, cx),
                }
                this.read(cx);
            });
        });
        true
    }

    fn accept(&mut self, accepting: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.accepting = accepting;
        let input = FormUpdateInput {
            id: self.form.id.clone(),
            publishing: Some(Publishing2 {
                accepting_responses: Some(accepting),
                ..Default::default()
            }),
            ..Default::default()
        };
        cx.call_in::<FormUpdate>(window, input, move |this, answer, window, cx| {
            if let Err(error) = answer {
                this.accepting = !accepting;
                toast_problem(&error, window, cx);
            }
            cx.notify();
        });
    }

    fn close_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let input = FormUnpublishInput {
            id: self.form.id.clone(),
            status: Some("closed".into()),
            lock_records: Some(true),
        };
        self.forms.clone().update(cx, |_, cx| {
            cx.call_in::<FormUnpublish>(window, input, |this, answer, window, cx| {
                this.took(answer.map(|_| ()), "forms.closed", window, cx);
            });
        });
        window.close_dialog(cx);
    }

    /// Those chosen, each with a way to take it out again, and a menu of the others.
    fn draw_units(&self, units: &Units, which: Which, cx: &mut Context<Self>) -> gpui::Div {
        let paint = cx.paint();
        let body = column().gap(px(8.));
        let offered = match &units.offered {
            Loaded::Waiting => return body.child(waiting(cx)),
            Loaded::Failed(error) => {
                let retry = cx.listener(|this, _, _, cx| {
                    this.read_units(cx);
                    cx.notify();
                });
                return body.child(failed(error, retry, cx));
            }
            Loaded::Ready(offered) => offered,
        };
        let chosen = units.chosen.iter().map(|id| {
            // One that was put away since is still among those the form is for: its id says that it is there.
            let known = offered.iter().find(|one| one.0 == *id);
            let name = known.map_or_else(|| id.clone().into(), |one| one.1.clone());
            let gone = id.clone();
            row()
                .gap(px(6.))
                .h(px(28.))
                .pl(px(10.))
                .pr(px(2.))
                .max_w_full()
                .rounded_full()
                .bg(paint.surface_container_high)
                .child(symbol(which.icon).flex_none().size(px(16.)))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(ows_ui::cut::cut(name.clone())),
                )
                .child(
                    tiny_icon_button(
                        SharedString::from(format!("without {id}")),
                        "close",
                        cx.text("forms.publish.takeOut"),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        (which.of)(this).chosen.retain(|id| *id != gone);
                        cx.notify();
                    })),
                )
                .named(format!("chosen {name}"))
        });
        let chosen: Vec<_> = chosen.collect();
        let others = offered.iter().filter(|one| !units.chosen.contains(&one.0));
        let others: Vec<_> = others.cloned().collect();
        let this = cx.entity();
        let add = small_button(which.name)
            .icon(symbol("add").size(px(16.)))
            .label(cx.text(which.add))
            .disabled(others.is_empty())
            .dropdown_menu(move |menu, _, _| {
                let menu = menu.max_h(px(320.)).scrollable(true);
                others.iter().fold(menu, |menu, (id, name)| {
                    let (this, id) = (this.clone(), id.clone());
                    let item = menu_item(format!("choose {name}"), which.icon, name.clone());
                    menu.item(item.on_click(move |_, _, cx| {
                        this.update(cx, |this, cx| {
                            (which.of)(this).chosen.push(id.clone());
                            this.nobody = false;
                            cx.notify();
                        });
                    }))
                })
            });
        let add = div().relative().child(add).named(which.name);
        let all = row().flex_wrap().gap(px(8.)).children(chosen).child(add);
        body.child(field(cx.text(which.label), all, cx))
    }

    fn draw_link(&self, cx: &mut Context<Self>) -> AnyElement {
        let link = link_of(&self.form, cx);
        let accepts = row()
            .justify_between()
            .child(cx.text("forms.accepting"))
            .child(place(
                "accepting",
                switch("accepting", cx)
                    .checked(self.accepting)
                    .on_click(cx.listener(|this, on: &bool, window, cx| {
                        this.accept(*on, window, cx);
                    })),
            ));
        let copied = link.clone();
        let paint = cx.paint();
        let address = row()
            .h(px(36.))
            .pl(px(12.))
            .pr(px(4.))
            .gap(px(8.))
            .rounded(px(6.))
            .bg(paint.surface_container)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(ows_ui::cut::cut(link)),
            )
            .child(
                small_button("copy")
                    .ghost()
                    .icon(symbol("content_copy").size(px(16.)))
                    .label(cx.text("forms.copyLink"))
                    .on_click(move |_, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                        toast(cx.text("forms.linkCopied"), window, cx);
                    })
                    .named("copy"),
            );
        let close = small_button("close-form")
            .danger()
            .outline()
            .icon(symbol("lock").size(px(16.)))
            .label(cx.text("forms.close"))
            .on_click(cx.listener(|this, _, window, cx| this.close_form(window, cx)))
            .named("close-form");
        column()
            .gap(px(16.))
            .pt(px(16.))
            .border_t_1()
            .border_color(paint.divider_soft)
            .child(field(cx.text("forms.link"), address, cx))
            .child(accepts)
            .child(row().child(close))
            .into_any_element()
    }
}

/// Whether somebody is still to be chosen: it was to be for some, and none of them is named.
fn is_for_nobody(audience: &Audience2) -> bool {
    let none = |ids: &Option<Vec<String>>| ids.as_ref().is_some_and(Vec::is_empty);
    let no_department = audience.departments.as_ref().is_some_and(Vec::is_empty);
    none(&audience.user_ids)
        || none(&audience.group_ids)
        || none(&audience.org_role_ids)
        || no_department
}

impl Forms {
    fn say_published(&self, form: &Form, window: &mut Window, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(link_of(form, cx)));
        toast(cx.text("forms.published"), window, cx);
    }
}

impl Render for Publish {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = column().gap(px(16.)).named("publish");
        match &self.read {
            Loaded::Waiting => return body.child(waiting(cx)),
            Loaded::Failed(error) => {
                let retry = cx.listener(|this, _, _, cx| {
                    this.read = Loaded::Waiting;
                    this.read(cx);
                    cx.notify();
                });
                return body.child(failed(error, retry, cx));
            }
            Loaded::Ready(_) => {}
        }
        let choices = column().gap(px(8.)).children(KINDS.map(|(kind, text)| {
            Radio::new(kind)
                .label(cx.text(text))
                .checked(self.kind == kind)
                .disabled(kind == "public" && !self.public && self.kind != "public")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.kind = kind.into();
                    this.nobody = false;
                    cx.notify();
                }))
                .named(format!("audience {kind}"))
        }));
        let whom = match self.kind.as_str() {
            "users" => Some(place("people", self.people.clone())),
            "groups" => Some(place("groups", self.groups.clone())),
            "org_roles" => Some(self.draw_units(&self.roles, ROLES, cx)),
            "departments" => {
                let this = cx.entity();
                let under = fields::tick(
                    "those-under",
                    cx.text("forms.publish.includeDescendants"),
                    self.those_under,
                    false,
                    move |on, _, cx| {
                        this.update(cx, |this, cx| {
                            this.those_under = on;
                            cx.notify();
                        });
                    },
                );
                Some(
                    self.draw_units(&self.departments, DEPARTMENTS, cx)
                        .child(under),
                )
            }
            _ => None,
        };
        let refused = (!self.public).then(|| {
            fields::hint(cx.text("forms.noPublic"), cx)
                .pl(px(24.))
                .mt(px(-6.))
        });
        body.child(field(
            cx.text("forms.whoFills"),
            choices.pt(px(4.)).children(refused),
            cx,
        ))
        .children(whom)
        .children(
            self.nobody
                .then(|| banner("error", cx.text("forms.chooseSomeone"), cx).named("nobody")),
        )
        .children((self.form.status == "published").then(|| self.draw_link(cx)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_for_some_names_at_least_one_of_them() {
        let of = |kind: &str| Audience2 {
            kind: kind.into(),
            ..Default::default()
        };
        assert!(!is_for_nobody(&of("organization")) && !is_for_nobody(&of("public")));
        let mut departments = of("departments");
        departments.departments = Some(vec![]);
        assert!(is_for_nobody(&departments));
        departments.departments = Some(vec![Department::default()]);
        assert!(!is_for_nobody(&departments));
        let mut roles = of("org_roles");
        roles.org_role_ids = Some(vec![]);
        assert!(is_for_nobody(&roles));
        roles.org_role_ids = Some(vec!["r1".into()]);
        assert!(!is_for_nobody(&roles));
    }
}
