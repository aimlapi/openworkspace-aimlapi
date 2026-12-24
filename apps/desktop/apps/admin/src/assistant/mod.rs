//! Apps, Copilot for employees: how everyone's assistant behaves, every member's own agent, how often agents wake, and
//! what waits for a person's word. The agents that stand for the organization are beside this one, in `apps::agents`.

pub mod activity;
mod cadence;
pub mod controls;
mod pending;
mod setup;
mod skills;

use crate::common::*;
use crate::{catalog, intelligence::page::may_set_up, module::find_asked};
use controls::{Area, Controls, Ruled};
use ows_api::{
    admin::{SettingList, SettingListInput, setting_list::Setting},
    copilot::{
        AgentList, AgentListInput, WakePreview, WakePreviewInput, WakePreviewOutput as Preview,
        agent_get::Agent, injection_list::Injection,
    },
    office::{WorktreeStorage, WorktreeStorageInput, WorktreeStorageOutput as Drafts},
};
pub use {setup::SetupHelp, skills::Skills};

type Page = Board<Assistants>;

const PERSONAS: [&str; 6] = ["cheerful", "calm", "playful", "precise", "warm", "direct"];

/// The tabs that are about the members' agents and need more than the settings.
pub const EMPLOYEES: [&str; 3] = ["members", "cadence", "pending"];
/// The suite of features the assistant belongs to.
const SUITE: &str = "ai.assistant";

pub struct Assistants {
    settings: Entity<Settings>,
    list: Entity<Records<Agent>>,
    controls: Controls,
    flags: Entity<Records<Injection>>,
}
/// What the tab that is open needs beyond the lists.
pub struct Read {
    /// Whether the person changes how assistants behave, and whether they manage the members' agents.
    sets: bool,
    manages: bool,
    drafts: Option<Drafts>,
    cadence: Vec<Setting>,
    preview: Option<Preview>,
}

impl Made for Assistants {
    fn new(window: &mut Window, cx: &mut Context<Page>) -> Self {
        let list = cx.new(|cx| {
            let personas = choices("admin.copilot.persona.", PERSONAS, cx);
            let personas = all_and("admin.assistant.allPersonas", personas, cx);
            Records::<Agent>::new(
                |agent| agent.id.clone(),
                |api, _| Ok(api.call::<AgentList>(&AgentListInput {})?.into()),
                window,
                cx,
            )
            .column("admin.copilot.adminAgents.agent", |agent, _| {
                agent.label.clone().into()
            })
            .drawn(|agent, cx| {
                let face = ows_ui::people::Face {
                    shape: agent.face.shape.clone(),
                    color: agent.face.color.clone(),
                    eyes: agent.face.eyes.clone(),
                };
                let face = Some(face);
                row()
                    .gap(px(10.))
                    .child(ows_ui::people::agent(
                        &agent.id,
                        &agent.label,
                        face,
                        "idle",
                        30.,
                    ))
                    .child(two(
                        agent.label.clone(),
                        Known::person(&agent.person, cx),
                        cx,
                    ))
                    .into_any_element()
            })
            .found_by(|agent, cx| Known::person(&agent.person, cx))
            .column("admin.copilot.agent.persona", |agent, cx| {
                cx.text(&format!("admin.copilot.persona.{}", agent.persona))
            })
            .wide(150.)
            .column("admin.copilot.adminAgents.state", |agent, cx| {
                cx.text(&format!("admin.copilot.adminAgents.{}", agent.state))
            })
            .drawn(|agent, cx| {
                let tone = if agent.state == "active" {
                    Tone::Good
                } else {
                    Tone::Look
                };
                let words = cx.text(&format!("admin.copilot.adminAgents.{}", agent.state));
                chip_in(words, tone, cx)
            })
            .wide(120.)
            .searched("ui.search", window, cx)
            .filtered("persona", personas)
            .fits(|agent, query, _| query.get("persona").is_none_or(|one| one == agent.persona))
            .says("robot_2", "admin.copilot.adminAgents.empty", None)
        });
        Self {
            list,
            settings: Settings::of_assistant(window, cx),
            controls: Controls::new(&[Area::Pending], Scope::Organization, window, cx),
            flags: pending::flags(window, cx),
        }
    }
}
impl Ruled for Assistants {
    fn controls(&mut self) -> &mut Controls {
        &mut self.controls
    }
}
impl Sheet for Assistants {
    type Read = Read;
    const FOLLOWS: &'static [&'static str] = &[admin!("setting"), "copilot.agent", "models."];

    fn read(&self, at: &Route, cx: &App) -> Reading<Read> {
        let manages = manages_agents(cx);
        let sets = !manages || Known::may(admin!("settings.manage"), cx);
        let (scope, tab) = (
            self.controls.scope.clone(),
            at.part(0).unwrap_or_default().to_owned(),
        );
        reading(move |api| {
            let mut read = Read {
                sets,
                manages,
                drafts: None,
                cadence: vec![],
                preview: None,
            };
            match tab.as_str() {
                "pending" => {
                    let found = api.call::<WorktreeStorage>(&WorktreeStorageInput {});
                    read.drafts = found.ok();
                }
                "cadence" => {
                    let (kind, id) = controls::place(&scope);
                    let settings = api.call::<SettingList>(&SettingListInput {
                        scope: kind.into(),
                        department_id: id.clone().filter(|_| kind == "department"),
                        group_id: id.clone().filter(|_| kind == "group"),
                    })?;
                    let ours = |setting: &Setting| cadence::KEYS.contains(&setting.key.as_str());
                    read.cadence = settings.into_iter().filter(ours).collect();
                    let now = cadence::Cadence::of(&read.cadence);
                    let input = WakePreviewInput {
                        scope: Some(kind.into()),
                        target_id: id,
                        wake_minutes: now.minutes,
                        concurrency: Some(now.at_once),
                    };
                    read.preview = Some(api.call::<WakePreview>(&input)?);
                }
                _ => {}
            }
            Ok(read)
        })
    }
    fn title(&self, _: Option<&Read>, cx: &App) -> SharedString {
        cx.text("admin.assistant.title")
    }
    fn tabs(&self, read: &Read) -> Vec<(&'static str, &'static str)> {
        let mut tabs = vec![];
        if read.sets {
            tabs.push(("settings", "admin.assistant.settings"));
        }
        if read.manages {
            tabs.extend([
                ("members", "admin.assistant.members"),
                ("cadence", "admin.assistant.cadence"),
                ("pending", "admin.assistant.pending"),
            ]);
        }
        tabs
    }
    fn actions(board: &Page, _: &Read, cx: &mut Context<Page>) -> Parts {
        match board.tab() {
            "cadence" | "pending" => vec![controls::draw_scope(&board.sheet.controls.scope, cx)],
            _ => vec![],
        }
    }
    fn draw(board: &Page, read: &Read, _: &mut Window, cx: &mut Context<Page>) -> Body {
        match board.tab() {
            "members" => filling(
                vec![lead("admin.copilot.adminAgents.lead", cx)],
                board.sheet.list.clone(),
            ),
            "cadence" => Body::Parts(cadence::draw(read, cx)),
            "pending" => {
                let mut parts = board.sheet.controls.draw(Area::Pending, &[], cx);
                parts.extend(pending::draw(board, read.drafts.as_ref(), cx));
                Body::Parts(parts)
            }
            _ => Body::Parts(vec![
                draw_status(cx),
                board.sheet.settings.clone().into_any_element(),
            ]),
        }
    }
    fn went(board: &mut Page, window: &mut Window, cx: &mut Context<Page>) {
        // Each tab needs something else, which is read again now: nothing of the last tab stands under this one.
        board.read = Default::default();
        find_asked(&board.at, &board.sheet.settings, window, cx);
    }
    fn again(&mut self, cx: &mut Context<Page>) {
        self.list.update(cx, |list, cx| list.again(cx));
        self.flags.update(cx, |list, cx| list.again(cx));
        Known::refresh(cx);
    }
}
/// Whether the person administers agents, which needs a model and the suite the assistant belongs to.
pub fn manages_agents(cx: &App) -> bool {
    catalog::find("copilot.agents").is_some_and(|page| page.is_open(cx))
}
/// Whether the assistant works for the person, and what it waits for where it does not.
fn draw_status(cx: &mut Context<Page>) -> AnyElement {
    let session = Known::of(cx).session.ready().cloned().unwrap_or_default();
    let has_suite = session.enabled_suites.iter().any(|on| on == SUITE);
    let has_page = |id: &str, cx: &App| catalog::find(id).is_some_and(|page| page.is_open(cx));
    let models = has_page("models.ai", cx);
    let (words, actions): (_, Parts) = if session.services_off.iter().any(|off| off == "copilot") {
        ("admin.assistant.serviceOff", vec![])
    } else if !session.models_configured {
        if Known::is_deployment(cx) && models {
            let connect = first(
                "connect",
                "admin.noModelPage.action",
                cx,
                |_, window, cx| {
                    open(
                        Route::of(["admin", "p", "models.ai", "connections"]),
                        window,
                        cx,
                    );
                },
            );
            ("admin.assistant.connect", vec![connect])
        } else {
            ("admin.assistant.askDeployment", vec![])
        }
    } else if !has_suite {
        let suites = has_page("workspace.featureSuites", cx).then(|| {
            first(
                "suites",
                "admin.disabledSuitePage.action",
                cx,
                |_, window, cx| {
                    go("workspace.featureSuites", window, cx);
                },
            )
        });
        ("admin.assistant.suiteOff", suites.into_iter().collect())
    } else if Workspace::of(cx).has("copilot") {
        let mine = also("mine", "admin.assistant.mine", cx, |_, window, cx| {
            open(Route::of(["agent", "profile"]), window, cx);
        });
        let talk = first("assistant", "admin.assistant.open", cx, |_, window, cx| {
            ows_ui::beside::ask(Route::of(["copilot"]), window, cx);
        });
        ("admin.assistant.ready", vec![mine, talk])
    } else if models && may_set_up(cx) {
        let set_up = first("set-up", "admin.assistant.setup", cx, |_, window, cx| {
            let place = [
                "admin",
                "p",
                "models.ai",
                "features",
                "setup",
                "copilot.assistant",
            ];
            open(Route::of(place), window, cx);
        });
        ("admin.assistant.check", vec![set_up])
    } else {
        ("admin.assistant.askAdmin", vec![])
    };
    let scope = cx.text("admin.assistant.scope");
    block(cx.text(words), Some(scope), actions, cx).into_any_element()
}
