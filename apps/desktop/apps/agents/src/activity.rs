//! What agents did, by task, in sentences a person reads. Opened, a task says who started it, for whom and from
//! where, and each step with how it ended and why. What can be undone is undone here; what cannot says so.

use crate::{draw::nothing, phrase};
use gpui::{
    AnyElement, App, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled,
    Window, div, prelude::*, px,
};
use gpui_component::{Disableable, button::ButtonVariants};
use ows_api::Capability;
use ows_api::identity::{
    ActivityList, ActivityListInput, ActivityUndo, ActivityUndoInput, AgentList, AgentListInput,
    SharedagentActivityList, SharedagentActivityListInput,
    activity_list::{Step, Task},
};
use ows_client::{Api, api::CallError};
use ows_ui::{
    Answer, Named, Paints, Route, When, Words, Workspace,
    board::{Board, Body, Reading, Sheet, press, reading},
    cards::{Tone, facts, state},
    open,
    parts::{Parts, card, column, glyph, quiet, row, symbol, toast_problem},
    pick::small_choice_button,
    pieces::{app_color, soft_tile},
};
use serde_json::Value;
use std::{collections::HashMap, ops::Deref};

/// Whose activity is read: one's own agents', or a service account's one looks after, which one cannot undo.
#[derive(Clone, Default, PartialEq)]
pub enum Whose {
    #[default]
    Mine,
    Agent(String),
    Shared(String),
}

/// A task with what each of its steps touched, by the step. The workspace sends those names, but its description of the
/// answer leaves them out, so the generated types do not hold them.
#[derive(Clone)]
pub struct Told {
    task: Task,
    names: HashMap<String, String>,
}
impl Deref for Told {
    type Target = Task;
    fn deref(&self) -> &Task {
        &self.task
    }
}
impl Told {
    fn new(told: Value) -> Answer<Self> {
        let mut names = HashMap::new();
        for step in told["steps"].as_array().into_iter().flatten() {
            if let (Some(id), Some(name)) = (step["id"].as_str(), step["resource"]["name"].as_str())
            {
                names.insert(id.to_owned(), name.to_owned());
            }
        }
        let task = serde_json::from_value(told);
        let task = task.map_err(|error| CallError::Unreadable(error.to_string()))?;
        Ok(Self { task, names })
    }
}

type Page = (Vec<Told>, Option<String>);

fn read(api: &Api, whose: &Whose, task: Option<String>, before: Option<String>) -> Answer<Page> {
    let answer = match whose {
        Whose::Shared(account) => told::<SharedagentActivityList>(
            api,
            &SharedagentActivityListInput {
                account: account.clone(),
                task,
                before,
                limit: None,
            },
        ),
        whose => told::<ActivityList>(
            api,
            &ActivityListInput {
                agent: match whose {
                    Whose::Agent(agent) => Some(agent.clone()),
                    _ => None,
                },
                task,
                before,
                ..Default::default()
            },
        ),
    }?;
    let tasks = answer["tasks"].as_array().cloned().unwrap_or_default();
    let tasks = tasks.into_iter().map(Told::new);
    let mut tasks = tasks.collect::<Answer<Vec<_>>>()?;
    // Asked for one agent, the workspace lists other runs too, without their steps and with no time.
    tasks.retain(|told| !told.task.steps.is_empty());
    Ok((tasks, answer["next"].as_str().map(str::to_owned)))
}
fn told<C: Capability>(api: &Api, input: &C::Input) -> Answer<Value> {
    let input = serde_json::to_value(input);
    let input = input.map_err(|error| CallError::Unreadable(error.to_string()))?;
    api.call_value(C::ID, &input)
}

#[derive(Default)]
pub struct Activity {
    whose: Whose,
    /// What was read beyond the first page, and where the next one begins.
    earlier: Vec<Told>,
    next: Option<Option<String>>,
    /// Whether only what was done in meetings and spaces is shown.
    places: bool,
}

pub struct Done {
    tasks: Vec<Told>,
    next: Option<String>,
    /// The agents of the person, by whom the list is narrowed.
    agents: Vec<(String, String)>,
}

impl Activity {
    pub fn shared(account: String) -> Self {
        Self {
            whose: Whose::Shared(account),
            ..Self::default()
        }
    }
    /// Shows one agent's, or everyone's, and says whether that is another list.
    pub fn of(&mut self, agent: Option<String>) -> bool {
        let whose = agent.map_or(Whose::Mine, Whose::Agent);
        let changes = self.whose != whose;
        if changes {
            self.whose = whose;
            self.forget();
        }
        changes
    }
    fn forget(&mut self) {
        self.earlier.clear();
        self.next = None;
    }
}

impl Sheet for Activity {
    type Read = Done;
    const FOLLOWS: &'static [&'static str] = &["identity."];

    fn read(&self, _: &Route, _: &App) -> Reading<Done> {
        let whose = self.whose.clone();
        reading(move |api| {
            let (tasks, next) = read(api, &whose, None, None)?;
            let agents = match whose {
                Whose::Shared(_) => vec![],
                _ => {
                    let found = api.call::<AgentList>(&AgentListInput::default());
                    let found = found.map(|found| found.agents).unwrap_or_default();
                    let acting = found.into_iter().filter(|one| one.sign_in != Some(true));
                    acting.map(|agent| (agent.id, agent.name)).collect()
                }
            };
            Ok(Done {
                tasks,
                next,
                agents,
            })
        })
    }
    fn again(&mut self, _: &mut Context<Board<Self>>) {
        self.forget();
    }
    fn title(&self, _: Option<&Done>, cx: &App) -> SharedString {
        cx.text("agents.tab.activity")
    }
    fn lead(&self, cx: &App) -> Option<SharedString> {
        if matches!(self.whose, Whose::Shared(_)) {
            return None;
        }
        let workspace = Workspace::of(cx).me.workspace.as_ref();
        let name = workspace.map(|workspace| workspace.name.clone());
        let given = [("organization", name.unwrap_or_default().into())];
        Some(cx.text_with("agents.own.activityLead", &given))
    }
    fn actions(board: &Board<Self>, read: &Done, cx: &mut Context<Board<Self>>) -> Parts {
        let mut actions: Parts = vec![];
        let tasks = read.tasks.iter().chain(&board.sheet.earlier);
        if tasks.clone().any(|task| task.place.is_some()) {
            let view = cx.entity();
            let choices = vec![
                (false, cx.text("agents.filterAll")),
                (true, cx.text("agents.filterPlaces")),
            ];
            let places = board.sheet.places;
            let button = small_choice_button("places", &places, choices, move |places, _, cx| {
                view.update(cx, |board, cx| {
                    board.sheet.places = places;
                    cx.notify();
                });
            });
            actions.push(button.into_any_element());
        }
        let chosen = match &board.sheet.whose {
            Whose::Agent(agent) => agent.clone(),
            _ => String::new(),
        };
        if read.agents.len() > 1 || !chosen.is_empty() {
            let all = (String::new(), cx.text("agents.activity.all"));
            let agents = read.agents.iter();
            let agents = agents.map(|(id, name)| (id.clone(), name.clone().into()));
            let choices = [all].into_iter().chain(agents).collect();
            let button =
                small_choice_button("whose", &chosen, choices, |agent: String, window, cx| {
                    let to = match agent.as_str() {
                        "" => Route::of(["agents", "activity"]),
                        agent => Route::of(["agents", "activity", agent]),
                    };
                    open(to, window, cx);
                });
            actions.push(button.into_any_element());
        }
        actions
    }

    fn draw(
        board: &Board<Self>,
        read: &Done,
        _: &mut Window,
        cx: &mut Context<Board<Self>>,
    ) -> Body {
        let sheet = &board.sheet;
        let tasks = read.tasks.iter().chain(&sheet.earlier);
        let tasks = tasks.filter(|task| !sheet.places || task.place.is_some());
        let tasks: Vec<_> = tasks.collect();
        if tasks.is_empty() {
            let none = match sheet.whose {
                Whose::Shared(_) => cx.text("agents.sa.none"),
                _ => cx.text("agents.activity.none"),
            };
            return Body::Parts(vec![nothing("history", none, cx).into_any_element()]);
        }
        // The newest day first, each with what was done on it hanging on one line.
        let day = |task: &&Told| cx.clock().day(task.ended_at as i64);
        let mut days: Vec<(String, Vec<&Told>)> = vec![];
        for task in tasks {
            let day = day(&task);
            match days.last_mut().filter(|(last, _)| *last == day) {
                Some((_, tasks)) => tasks.push(task),
                None => days.push((day, vec![task])),
            }
        }
        let mut parts: Parts = vec![];
        for (day, tasks) in days {
            let last = tasks.len() - 1;
            let rows = tasks.into_iter().enumerate();
            let rows: Vec<_> = rows
                .map(|(at, task)| row_of(task, at == 0, at == last, cx))
                .collect();
            let day = quiet(day, cx)
                .px(px(2.))
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM);
            let rows = card(cx).w_full().p(px(4.)).children(rows);
            parts.push(
                column()
                    .w_full()
                    .gap(px(8.))
                    .child(day)
                    .child(rows)
                    .into_any_element(),
            );
        }
        let next = sheet.next.clone().unwrap_or_else(|| read.next.clone());
        if let Some(next) = next {
            let more = press("earlier", "agents.activity.more", cx)
                .loading(board.busy)
                .disabled(board.busy)
                .on_click(cx.listener(move |board, _, window, cx| {
                    earlier(board, next.clone(), window, cx);
                }));
            parts.push(row().child(more).into_any_element());
        }
        Body::Parts(parts)
    }
}

/// Reads the page before the oldest that is shown. The board does not read again then, or it would be forgotten.
fn earlier(
    board: &mut Board<Activity>,
    before: String,
    window: &mut Window,
    cx: &mut Context<Board<Activity>>,
) {
    use ows_ui::Calls;
    board.busy = true;
    let whose = board.sheet.whose.clone();
    cx.work_in(
        window,
        move |api| read(&api, &whose, None, Some(before)),
        |board, answer: Answer<Page>, window, cx| {
            board.busy = false;
            match answer {
                Ok((tasks, next)) => {
                    let shown = board.read.ready().map(|read| &read.tasks);
                    let shown = shown.into_iter().flatten().chain(&board.sheet.earlier);
                    let shown: Vec<_> = shown.map(|task| task.id.clone()).collect();
                    let new = tasks.into_iter().filter(|task| !shown.contains(&task.id));
                    board.sheet.earlier.extend(new);
                    board.sheet.next = Some(next);
                }
                Err(error) => toast_problem(&error, window, cx),
            }
            cx.notify();
        },
    );
}

/// "Today at 10:32", or the day and the time.
fn spoken(at: f64, cx: &App) -> SharedString {
    let clock = cx.clock();
    let at = at as i64;
    if clock.at(at).date() == clock.now().date() {
        return cx.text_with("agents.todayAt", &[("time", clock.time(at).into())]);
    }
    clock.long(at).into()
}

fn said(task: &Told, step: &Step, cx: &App) -> String {
    match task.names.get(&step.id).filter(|_| !step.acts.is_empty()) {
        Some(name) => phrase::acts(step.acts.iter().map(|act| &*act.act), name, cx),
        // What names nothing it may show is told by what was called: the client's name for it, or the first sentence
        // the workspace has about it, which is in English.
        None => {
            let id = step.capability.as_deref().unwrap_or_default();
            let known = cx.language().text_if(&format!("agents.capability.{id}"));
            known.map(|name| name.to_string()).unwrap_or_else(|| {
                let first = step.title.split_inclusive(". ").next();
                first.unwrap_or(&step.title).trim().to_owned()
            })
        }
    }
}

/// What was done, by its first step and how many followed.
fn what(task: &Told, cx: &App) -> String {
    let one = task
        .steps
        .first()
        .map(|step| said(task, step, cx))
        .unwrap_or_default();
    let one = one.trim_end_matches('.').to_owned();
    match task.steps.len() {
        ..=1 => one,
        many => {
            let given = [("what", one.into()), ("count", (many - 1).into())];
            cx.text_with("agents.task.andMore", &given).into()
        }
    }
}

/// The task as a sentence: what was done for whom, and when.
fn lead(task: &Told, cx: &App) -> SharedString {
    let given = [
        ("when", spoken(task.ended_at, cx).to_string().into()),
        ("agent", (&task.agent.name).into()),
        ("what", what(task, cx).into()),
    ];
    let whom = if task.r#for == "organization" {
        "agents.task.organization"
    } else {
        "agents.task.person"
    };
    cx.text_with(whom, &given)
}

/// How its steps stand.
fn counted(task: &Task, cx: &App) -> String {
    let outcomes = ["done", "waiting", "refused", "failed", "decided"];
    let counted = outcomes.iter().filter_map(|outcome| {
        let steps = task.steps.iter().filter(|step| step.outcome == *outcome);
        let count = steps.count();
        let given = [("count", count.into())];
        (count > 0).then(|| cx.text_with(&format!("agents.task.{outcome}"), &given))
    });
    let running = (task.state == "running").then(|| cx.text("agents.task.running"));
    let all: Vec<_> = counted.chain(running).collect();
    all.join(" ")
}

fn chip(outcome: &str, cx: &App) -> impl IntoElement + use<> {
    let tone = match outcome {
        "done" => Tone::Good,
        "waiting" | "running" => Tone::Look,
        "refused" | "failed" => Tone::Bad,
        _ => Tone::Plain,
    };
    state(cx.text(&format!("agents.state.{outcome}")), tone, cx)
}

/// The line things hang on, beside one of them: from the one before it, through its mark, to the one after it.
fn rail(mark: impl IntoElement, above: f32, first: bool, last: bool, cx: &App) -> Div {
    let line = |shown: bool| {
        let ink = cx.paint().divider;
        div().w(px(1.)).when(shown, |line| line.bg(ink))
    };
    column()
        .flex_none()
        .items_center()
        .child(line(!first).h(px(above)))
        .child(mark)
        .child(line(!last).flex_1())
}

fn row_of(task: &Told, first: bool, last: bool, cx: &mut Context<Board<Activity>>) -> AnyElement {
    let (icon, app) = if task.agent.kind == "app" {
        ("apps", "agents")
    } else {
        ("smart_toy", "copilot")
    };
    let paint = cx.paint();
    let mark = soft_tile(icon, app_color(app), 28., cx);
    let time = cx.clock().time(task.ended_at as i64);
    let under = format!("{} \u{00b7} {}", task.agent.name, counted(task, cx));
    let sentence = lead(task, cx);
    let shown = task.clone();
    let said = column()
        .flex_1()
        .min_w_0()
        .py(px(10.))
        .gap(px(2.))
        .child(div().font_weight(FontWeight::MEDIUM).child(what(task, cx)))
        .child(quiet(under, cx));
    let end = row()
        .flex_none()
        .self_center()
        .gap(px(8.))
        .child(chip(&task.state, cx))
        .child(
            symbol("chevron_right")
                .size(px(16.))
                .text_color(paint.on_surface_muted),
        );
    row()
        .id(SharedString::from(&task.id))
        .relative()
        .w_full()
        .items_stretch()
        .gap(px(12.))
        .px(px(12.))
        .rounded(px(6.))
        .cursor_pointer()
        .hover(|row| row.bg(paint.state_hover))
        .child(quiet(time, cx).flex_none().w(px(56.)).pt(px(12.)))
        .child(rail(mark, 8., first, last, cx))
        .child(said)
        .child(end)
        .on_click(cx.listener(move |board, _, window, cx| {
            let task = shown.clone();
            let whose = board.sheet.whose.clone();
            board.beside(task.id.clone(), window, cx, |_, _| One {
                task,
                whose,
                shown: vec![],
            });
        }))
        .named(format!("task {sentence}"))
        .into_any_element()
}

/// One task with its steps.
struct One {
    task: Told,
    whose: Whose,
    /// The steps whose ids are shown: they are for whoever looks something up.
    shown: Vec<usize>,
}

impl Sheet for One {
    type Read = Told;

    fn read(&self, _: &Route, _: &App) -> Reading<Told> {
        let (whose, task) = (self.whose.clone(), self.task.clone());
        reading(move |api| {
            let (found, _) = read(api, &whose, Some(task.id.clone()), None)?;
            Ok(found.into_iter().next().unwrap_or(task))
        })
    }
    fn title(&self, read: Option<&Told>, _: &App) -> SharedString {
        let task = read.unwrap_or(&self.task);
        let title = task.title.as_ref().unwrap_or(&task.agent.name);
        title.clone().into()
    }

    fn draw(
        board: &Board<Self>,
        task: &Told,
        _: &mut Window,
        cx: &mut Context<Board<Self>>,
    ) -> Body {
        let kind = cx.text(&format!("agents.from.{}", task.from.kind));
        let from = match &task.from.name {
            Some(name) => {
                let given = [("from", (&*kind).into()), ("name", name.into())];
                cx.text_with("agents.fromNamed", &given)
            }
            None => kind,
        };
        let mut known = vec![
            (cx.text("agents.startedBy"), (&task.started_by.name).into()),
            (cx.text("agents.doneBy"), (&task.agent.name).into()),
            (
                cx.text("agents.for"),
                cx.text(&format!("agents.for.{}", task.r#for)),
            ),
            (cx.text("agents.from"), from),
        ];
        if let Some(skill) = &task.skill {
            known.push((cx.text("agents.skill"), (&skill.name).into()));
        }
        if let Some(place) = &task.place {
            let name = place.name.as_ref().unwrap_or(&place.id);
            known.push((cx.text("agents.place"), name.into()));
            if let Some(by) = &place.appointed_by {
                known.push((cx.text("agents.appointedBy"), (&by.name).into()));
            }
        }
        known.push((cx.text("agents.taskId"), (&task.id).into()));
        let head = column()
            .gap(px(4.))
            .child(lead(task, cx))
            .child(quiet(counted(task, cx), cx));
        let last = task.steps.len().saturating_sub(1);
        let steps = task.steps.iter().enumerate();
        let steps: Vec<_> = steps
            .map(|(at, step)| done(board, task, step, (at, at == last), cx))
            .collect();
        let steps = column()
            .pt(px(16.))
            .border_t_1()
            .border_color(cx.paint().divider_soft)
            .children(steps);
        Body::Parts(vec![
            head.into_any_element(),
            facts(known, cx).into_any_element(),
            steps.into_any_element(),
        ])
    }
}

/// One step: what it was, how it ended and why, and what can still be done about it.
fn done(
    board: &Board<One>,
    task: &Told,
    step: &Step,
    (at, last): (usize, bool),
    cx: &mut Context<Board<One>>,
) -> AnyElement {
    let undone = step.undo.undone_at;
    let outcome = if undone.is_some() {
        "undone"
    } else {
        &step.outcome
    };
    let words = said(task, step, cx);
    let paint = cx.paint();
    let head = row()
        .items_start()
        .gap(px(8.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .font_weight(FontWeight::MEDIUM)
                .child(words),
        )
        .child(chip(outcome, cx));
    let ink = match outcome {
        "done" => paint.success,
        "waiting" | "running" => paint.warning,
        "refused" | "failed" => paint.error,
        _ => paint.outline_variant,
    };
    let mark = div().size(px(8.)).rounded_full().bg(ink);
    let mut body = column()
        .flex_1()
        .min_w_0()
        .pb(px(if last { 0. } else { 20. }))
        .gap(px(4.))
        .child(head)
        .child(quiet(cx.clock().long(step.at as i64), cx));
    if let Some(way) = &step.resolution {
        body = body.child(cx.text(&format!("agents.step.why.{way}")));
    }
    if let Some(reason) = &step.reason {
        body = body.child(SharedString::from(reason));
    }
    if let (Some(code), None, None) = (&step.code, &step.resolution, &step.reason) {
        body = body.child(cx.text_with("agents.step.code", &[("code", code.into())]));
    }
    body = body.children(more(step, cx).into_iter().map(|words| quiet(words, cx)));
    let mut ids = vec![];
    if let Some(capability) = &step.capability {
        ids.push((cx.text("agents.step.capability"), capability.into()));
    }
    ids.push((cx.text("agents.operationId"), (&step.operation).into()));
    let grant = match &step.grant {
        Some(grant) => (&grant.id).into(),
        None => cx.text("agents.underRules"),
    };
    ids.push((cx.text("agents.grantId"), grant));
    let unfolded = board.sheet.shown.contains(&at);
    let icon = if unfolded {
        "keyboard_arrow_up"
    } else {
        "keyboard_arrow_down"
    };
    let unfold = press("step-details", "agents.own.details", cx)
        .ghost()
        .icon(glyph(icon))
        .on_click(cx.listener(move |board, _, _, cx| {
            let shown = &mut board.sheet.shown;
            match shown.iter().position(|one| *one == at) {
                Some(place) => drop(shown.remove(place)),
                None => shown.push(at),
            }
            cx.notify();
        }));
    let mut alone = true;
    let mut actions = row().pt(px(4.)).gap(px(8.));
    let place = step.resource.as_ref().filter(|_| outcome == "done");
    if let Some(to) = place.and_then(|on| route(&on.r#type, &on.id)) {
        let button = press("open-result", "agents.own.open", cx)
            .on_click(move |_, window, cx| open(to.clone(), window, cx));
        alone = false;
        actions = actions.child(button);
    }
    let mine = !matches!(board.sheet.whose, Whose::Shared(_));
    if mine && step.undo.available && undone.is_none() {
        let input = ActivityUndoInput {
            operation: step.operation.clone(),
        };
        let undo = press("undo", "agents.undo", cx)
            .disabled(board.busy)
            .on_click(cx.listener(move |board, _, window, cx| {
                let input = input.clone();
                board.act("agents.own.undone", window, cx, move |api| {
                    api.call::<ActivityUndo>(&input)
                });
            }));
        alone = false;
        actions = actions.child(undo);
    }
    if let Some(at) = undone {
        let given = [("date", cx.clock().long(at as i64).into())];
        body = body.child(quiet(cx.text_with("agents.undone", &given), cx));
    } else if step.outcome == "done" && !step.undo.available {
        body = body.child(quiet(cx.text("agents.noUndo"), cx));
    }
    let ids = unfolded.then(|| {
        div()
            .p(px(12.))
            .rounded(px(8.))
            .bg(paint.surface_container_low)
            .child(facts(ids, cx))
    });
    // The words of a quiet button stand where it has room around them.
    body = body
        .child(actions.child(unfold.ml(px(if alone { -8. } else { 0. }))))
        .children(ids);
    row()
        .relative()
        .w_full()
        .items_stretch()
        .gap(px(12.))
        .child(rail(mark, 6., at == 0, last, cx))
        .child(body)
        .id(("step", at))
        .named(format!("step {at}"))
        .into_any_element()
}

/// What else is known of a step: the rule it ran under, whom it reached and how often it was tried.
fn more(step: &Step, cx: &App) -> Vec<SharedString> {
    let mut more = vec![];
    if let Some(rule) = &step.rule {
        let language = Workspace::of(cx).clock.language;
        let level = language.text_if(&format!("agents.level.{}", rule.level));
        let level = level.unwrap_or_else(|| rule.level.clone().into());
        let key = rule.key.strip_prefix(concat!("copilot", "."));
        let key = key.and_then(|key| language.text_if(&format!("agents.policy.{key}")));
        let key = key.unwrap_or_else(|| rule.key.clone().into());
        let given = [("rule", (&*key).into()), ("level", (&*level).into())];
        more.push(cx.text_with("agents.step.rule", &given));
    }
    if step.trusted == Some(true) {
        more.push(cx.text("agents.step.trusted"));
    }
    if let Some(request) = &step.request {
        let given = [("request", request.into())];
        more.push(cx.text_with("agents.step.request", &given));
    }
    if step.attempts > 1 {
        let given = [("count", step.attempts.into())];
        more.push(cx.text_with("agents.step.attempts", &given));
    }
    if let Some(queued) = &step.queued {
        let state = queued.state.as_deref().unwrap_or_default();
        let given = [("task", (&queued.task).into()), ("state", state.into())];
        let id = if state.is_empty() {
            "agents.step.queued"
        } else {
            "agents.step.queuedState"
        };
        more.push(cx.text_with(id, &given));
    }
    for reach in step.reaches.iter().flatten() {
        more.push(cx.text(&format!("agents.step.reaches.{reach}")));
    }
    if let Some(names) = step.recipients.as_ref().filter(|names| !names.is_empty()) {
        let given = [("names", names.join(", ").into())];
        more.push(cx.text_with("agents.step.recipients", &given));
    }
    if let Some(connection) = &step.outside {
        let given = [("connection", connection.into())];
        more.push(cx.text_with("agents.step.outside", &given));
    }
    if let Some(sources) = step.sources.as_ref().filter(|all| !all.is_empty()) {
        let given = [("count", sources.len().into())];
        more.push(cx.text_with("agents.step.sources", &given));
    }
    if let Some(revision) = step.revision {
        let given = [("revision", (revision as i64).into())];
        more.push(cx.text_with("agents.step.revision", &given));
    }
    more
}

/// Where what a step was done to is opened. The page knows files and folders alone; the client knows more places.
fn route(kind: &str, id: &str) -> Option<Route> {
    let first = match kind {
        "drive.file" => "file",
        "drive.folder" => "folder",
        _ => return None,
    };
    Some(Route::of([first, id]))
}
