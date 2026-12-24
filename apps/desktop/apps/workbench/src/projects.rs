//! What the person takes part in: projects with what happened for them, requests and flows that are under way, and
//! groups.

use crate::{
    activity::{Kind, State},
    data::{Project, Row, Rows},
    history::{Feed, said_of},
    overview::Overview,
    report::counted,
    rows::{
        arrow, aside, card, copy, foot, head, line, note, of_flows, of_groups, of_projects, tone,
    },
};
use gpui::{Context, Div, Hsla, Role, SharedString, Stateful, div, prelude::*, px};
use gpui_component::button::ButtonVariants;
use ows_ui::{
    Loaded, Named, Paints, When, Words, open_link,
    parts::{chip, column, icon_button, quiet, row, small_button, symbol, waiting_rows},
    pieces::soft_tile,
};
use std::collections::HashSet;

const GROUPS: usize = 5;

/// A button in the head of a card that leads to where something new is made.
fn make(name: &'static str, label: SharedString, to: &'static str) -> impl IntoElement {
    icon_button(name, "add", label)
        .on_click(move |_, window, cx| open_link(to, window, cx))
        .named(name)
}
fn lead(name: &'static str, label: SharedString, to: &'static str) -> impl IntoElement {
    icon_button(name, "chevron_right", label)
        .on_click(move |_, window, cx| open_link(to, window, cx))
        .named(name)
}

impl Overview {
    pub(crate) fn draw_projects(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let title = cx.text("workbench.title.projects");
        let all = self.data.projects.ready().map_or(&[][..], |all| all);
        let open: HashSet<String> = self
            .task_rows(cx)
            .into_iter()
            .filter(|(state, _)| *state != State::Done)
            .map(|(_, row)| row.resource)
            .collect();
        let shown = self.worked.projects.iter().take(self.project_limit);
        let cards: Vec<_> = shown
            .map(|(at, of)| self.draw_project(&all[*at], of, &open, cx))
            .collect();
        let left = all.len() > self.project_limit;
        card("projects", cx)
            .child(
                head(title.clone(), None, cx)
                    .children(self.may_project.then(|| {
                        let label = cx.text("workbench.newProject");
                        make("new-project", label, "#/projects?create=project")
                    }))
                    .children((!all.is_empty()).then(|| lead("to-projects", title, "#/projects"))),
            )
            .map(|card| match &self.data.projects {
                Loaded::Waiting => card.child(waiting_rows(2)),
                Loaded::Failed(_) => card.child(note(cx.text("workbench.unavailable"), cx)),
                Loaded::Ready(all) if all.is_empty() => card.child(self.draw_way(
                    "browse-projects",
                    "folder",
                    of_projects(),
                    [
                        cx.text("workbench.browseProjects"),
                        cx.text("workbench.empty.projects"),
                    ],
                    "#/projects",
                    cx,
                )),
                Loaded::Ready(_) => card.child(column().gap(px(4.)).children(cards)),
            })
            .children(left.then(|| {
                foot().justify_start().ml(px(-10.)).child(
                    small_button("projects-more")
                        .ghost()
                        .label(cx.text("workbench.loadMore"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.project_limit += 12;
                            cx.notify();
                        }))
                        .named("projects-more"),
                )
            }))
    }

    fn draw_project(
        &self,
        project: &Project,
        of: &[usize],
        open: &HashSet<String>,
        cx: &mut Context<Self>,
    ) -> Div {
        let paint = cx.paint();
        let tasks: HashSet<_> = project
            .resources
            .iter()
            .filter(|resource| open.contains(*resource))
            .collect();
        let members = cx.text_with(
            "workbench.memberCount",
            &[("count", project.members.into())],
        );
        let mine = self
            .data
            .tasks
            .ready()
            .map(|_| cx.text_with("workbench.projectTasks", &[("count", tasks.len().into())]));
        let under = said_of([members.to_string(), mine.unwrap_or_default().to_string()]);
        let due = project.due.map(|due| {
            let date = cx.clock().date(due);
            aside(
                cx.text_with("workbench.due", &[("date", date.into())]),
                false,
                cx,
            )
        });
        let latest = of.first().map(|at| &self.worked.records[*at]);
        let link = project.link.clone();
        column()
            .child(
                line(SharedString::from(project.link.clone()), &project.link, cx)
                    .min_h(px(48.))
                    .child(soft_tile("folder", of_projects(), 32., cx))
                    .child(copy(project.title.clone(), Some(under.into()), cx))
                    .children(due)
                    .child(arrow(cx))
                    .named(format!("project {}", project.title)),
            )
            .child(match latest {
                Some(latest) => row()
                    .id(SharedString::from(format!("activity {}", project.link)))
                    .role(Role::Button)
                    .relative()
                    .tab_index(0)
                    .gap(px(8.))
                    .ml(px(36.))
                    .mr(px(-8.))
                    .px(px(7.))
                    .h(px(28.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .cursor_pointer()
                    .hover(|one| one.bg(paint.state_hover))
                    .focus_visible(|one| one.border_color(paint.focus_ring))
                    .text_size(px(12.))
                    .text_color(paint.on_surface_variant)
                    .child(symbol("history").size(px(16.)).flex_none())
                    .child(div().flex_none().child(
                        cx.text_with("workbench.projectActivity", &[("count", of.len().into())]),
                    ))
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .child(ows_ui::cut::cut(latest.title.clone())),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.feed = Feed {
                            project: Some(link.clone()),
                            ..Default::default()
                        };
                        this.to_history();
                        cx.notify();
                    }))
                    .named(format!("activity {}", project.title))
                    .into_any_element(),
                None => {
                    let when = project.updated.map(|at| cx.short(at)).unwrap_or_default();
                    quiet(
                        cx.text_with("workbench.updated", &[("when", when.to_string().into())]),
                        cx,
                    )
                    .ml(px(44.))
                    .py(px(5.))
                    .into_any_element()
                }
            })
    }

    pub(crate) fn draw_processes(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let (approvals, flows) = (self.has("approvals", cx), self.has("automation", cx));
        let parts: Vec<_> = [(approvals, &self.data.sent), (flows, &self.data.flows)]
            .into_iter()
            .filter_map(|(on, part)| on.then_some(part))
            .collect();
        let count: usize = parts
            .iter()
            .filter_map(|part| part.ready())
            .map(|part| part.rows.len())
            .sum();
        let is_out = parts.iter().any(|part| matches!(part, Loaded::Failed(_)));
        let waits = parts.iter().any(|part| matches!(part, Loaded::Waiting));
        let more = is_out
            || waits
            || parts
                .iter()
                .any(|part| part.ready().is_some_and(|part| part.more));
        let title = cx.text("workbench.processes");
        let paint = cx.paint();
        let asks = (paint.warning_container, paint.on_warning_container);
        let runs = (paint.success_container, paint.on_success_container);
        let rows = |part: &Loaded<Rows>,
                    icon: &str,
                    tone: Hsla,
                    state: &str,
                    (ground, ink): (Hsla, Hsla)|
         -> Vec<_> {
            let rows = part.ready().into_iter().flat_map(|part| &part.rows);
            rows.map(|row: &Row| {
                let when = row.at.map(|at| cx.short(at));
                let under = when.unwrap_or_else(|| row.detail.clone().into());
                let title = self.title_of(row, cx);
                line(SharedString::from(row.link.clone()), &row.link, cx)
                    .min_h(px(48.))
                    .child(soft_tile(icon, tone, 32., cx))
                    .child(copy(title.clone(), Some(under), cx))
                    .child(chip(cx.text(state), ground, ink))
                    .named(format!("process {title}"))
            })
            .collect()
        };
        let mut lines = vec![];
        if approvals {
            let tone = tone(Kind::Approvals);
            lines.extend(rows(
                &self.data.sent,
                "assignment",
                tone,
                "workbench.waiting",
                asks,
            ));
        }
        if flows {
            lines.extend(rows(
                &self.data.flows,
                "account_tree",
                of_flows(),
                "workbench.running",
                runs,
            ));
        }
        card("processes", cx)
            .child(
                head(title.clone(), (count > 0).then(|| counted(count, more)), cx)
                    .children(approvals.then(|| self.draw_approved(cx)))
                    .children(flows.then(|| {
                        let label = cx.text("workbench.newFlow");
                        make("new-flow", label, "#/flows?create=flow")
                    }))
                    .child(lead(
                        "to-processes",
                        title,
                        if flows { "#/flows" } else { "#/approvals" },
                    )),
            )
            .children(is_out.then(|| note(cx.text("workbench.unavailable"), cx)))
            .children((count == 0 && waits && !is_out).then(|| waiting_rows(2)))
            .children(
                (count == 0 && !waits && !is_out)
                    .then(|| note(cx.text("workbench.empty.flows"), cx)),
            )
            .child(column().children(lines))
    }

    /// The person's own requests that were let through in the period.
    fn draw_approved(&self, cx: &mut Context<Self>) -> Div {
        let approved = self.data.approved.ready();
        let rows = approved.map(|approved| approved.rows.clone());
        let partial = approved.is_some_and(|approved| approved.more);
        let problem = match &self.data.approved {
            Loaded::Failed(_) => Some("workbench.unavailable"),
            Loaded::Waiting => Some("workbench.loading"),
            Loaded::Ready(_) => partial.then_some("workbench.incomplete"),
        };
        self.draw_counter(
            "approved",
            ["workbench.wonApprovals", "workbench.approvedHint"],
            rows.unwrap_or_default(),
            partial,
            problem,
            ("workbench.feed.approvals", "#/approvals"),
            cx,
        )
    }

    pub(crate) fn draw_groups(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let title = cx.text("workbench.title.groups");
        let groups = self.data.groups.ready().map_or(&[][..], |groups| groups);
        let rows: Vec<_> = groups
            .iter()
            .take(GROUPS)
            .map(|group| {
                let to = format!("#/groups/{}", ows_ui::route::encode(&group.id));
                let count = group.member_count as i64;
                let members = cx.text_with("workbench.memberCount", &[("count", count.into())]);
                line(SharedString::from(group.id.clone()), &to, cx)
                    .min_h(px(40.))
                    .child(soft_tile("group", of_groups(), 28., cx))
                    .child(copy(group.name.clone(), None, cx))
                    .child(aside(members, false, cx))
                    .named(format!("group {}", group.name))
            })
            .collect();
        let to = if groups.is_empty() {
            "#/groups?browse=1"
        } else {
            "#/groups"
        };
        card("groups", cx)
            .child(
                head(title.clone(), None, cx)
                    .children(self.may_group.then(|| {
                        let label = cx.text("workbench.newGroup");
                        make("new-group", label, "#/groups?create=group")
                    }))
                    .child(lead("to-groups", title, to)),
            )
            .map(|card| match &self.data.groups {
                Loaded::Waiting => card.child(waiting_rows(2)),
                Loaded::Failed(_) => card.child(note(cx.text("workbench.unavailable"), cx)),
                Loaded::Ready(groups) if groups.is_empty() => {
                    card.child(note(cx.text("workbench.empty.groups"), cx))
                }
                Loaded::Ready(_) => card.child(column().children(rows)),
            })
    }
}
