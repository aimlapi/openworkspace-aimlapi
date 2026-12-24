//! What a host sets of the agent that hosts the call: they appoint it, hold it and stop it, and say what it may do
//! without asking.

use super::{
    Does, Doing,
    hosting::{Hosting, told},
    memory::Memory,
};
use crate::page::parts::{section, switch_line, trouble};
use gpui::{
    App, AppContext, Context, Div, Entity, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable,
    input::{InputEvent, Textarea, TextareaState},
};
use ows_api::meet::{
    AgentAppoint, AgentAppointInput, AgentGetOutput, AgentHold, AgentHoldInput, AgentResume,
    AgentResumeInput, AgentStop, AgentStopInput, AgentUpdate, AgentUpdateInput, ListeningSet,
    ListeningSetInput, agent_get::Delegation,
};
use ows_ui::{
    Named, Paints, Words,
    parts::{button, column, field, glyph, quiet, row, symbol},
    people,
    pick::choice_button,
};

/// What it may do at the controls of a host, each with the text that names it.
const ACTS: [(&str, &str, &str); 4] = [
    ("rtc.participant.remove", "remove", "agent-may-remove"),
    ("rtc.call.end", "endCall", "agent-may-end"),
    ("recording.recording.start", "record", "agent-may-record"),
    ("rtc.call.update", "lock", "agent-may-lock"),
];

pub struct Agent {
    hosting: Entity<Hosting>,
    memory: Option<Entity<Memory>>,
    /// The way of hosting that is chosen, and what the person adds to it.
    skill: String,
    instructions: Entity<TextareaState>,
    /// What the workspace has of the two, to say whether something is to be saved.
    known: (String, String),
    saved: bool,
    shows_skill: bool,
    doing: Doing,
    _subscriptions: Vec<Subscription>,
}

impl Agent {
    pub fn new(hosting: Entity<Hosting>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = cx.text("meet.hosting.instructionsPlaceholder");
        let instructions = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(2, 6)
                .placeholder(hint)
        });
        let series = hosting.read(cx).room.read(cx);
        let series = series.meeting.ready().map(|meeting| meeting.id.clone());
        let subscriptions = vec![
            cx.observe_in(&hosting, window, |this, _, window, cx| {
                this.follow(window, cx);
            }),
            cx.subscribe(&instructions, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.saved = false;
                    cx.notify();
                }
            }),
        ];
        // What the organization allows changes without the call changing.
        hosting.update(cx, |hosting, cx| hosting.read(cx));
        let mut this = Self {
            memory: series.map(|series| cx.new(|cx| Memory::new(series, window, cx))),
            hosting,
            skill: String::new(),
            instructions,
            known: Default::default(),
            saved: false,
            shows_skill: false,
            doing: Doing::default(),
            _subscriptions: subscriptions,
        };
        this.follow(window, cx);
        this
    }

    /// Takes what the workspace has now. What the person is changing stays.
    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let hosting = self.hosting.read(cx);
        let settings = hosting.agent.as_ref().and_then(|it| it.settings.as_ref());
        let now = (
            settings.and_then(|it| it.skill.clone()).unwrap_or_default(),
            settings
                .and_then(|it| it.instructions.clone())
                .unwrap_or_default(),
        );
        if now != self.known {
            self.skill.clone_from(&now.0);
            let text = now.1.clone();
            self.instructions
                .update(cx, |field, cx| field.set_value(text, window, cx));
            self.known = now;
        }
        cx.notify();
    }

    fn call(&self, cx: &App) -> String {
        let room = self.hosting.read(cx).room.read(cx);
        room.id().unwrap_or_default().to_owned()
    }

    fn appoint(&mut self, window: &Window, cx: &mut Context<Self>) {
        let input = AgentAppointInput {
            call: Some(self.call(cx)),
            skill: Some(self.skill.clone()).filter(|skill| !skill.is_empty()),
            ..Default::default()
        };
        self.act::<AgentAppoint>(input, window, cx, |_, _, _| {});
    }

    fn update(
        &mut self,
        change: impl FnOnce(&mut AgentUpdateInput),
        window: &Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self) + 'static,
    ) {
        let hosting = self.hosting.read(cx);
        let Some(revision) = hosting.delegation().map(|it| it.revision) else {
            return;
        };
        let mut input = AgentUpdateInput {
            call: self.call(cx),
            revision,
            ..Default::default()
        };
        change(&mut input);
        self.saved = false;
        self.act::<AgentUpdate>(input, window, cx, |this, _, _| then(this));
    }

    fn hold(&mut self, holds: bool, window: &Window, cx: &mut Context<Self>) {
        let call = self.call(cx);
        if holds {
            self.act::<AgentHold>(AgentHoldInput { call }, window, cx, |_, _, _| {});
        } else {
            self.act::<AgentResume>(AgentResumeInput { call }, window, cx, |_, _, _| {});
        }
    }

    fn stop(&mut self, window: &Window, cx: &mut Context<Self>) {
        let input = AgentStopInput {
            call: Some(self.call(cx)),
            ..Default::default()
        };
        self.act::<AgentStop>(input, window, cx, |_, _, _| {});
    }

    fn hear(&mut self, on: bool, window: &Window, cx: &mut Context<Self>) {
        let input = ListeningSetInput {
            call: self.call(cx),
            on,
        };
        self.act::<ListeningSet>(input, window, cx, |_, _, _| {});
    }

    fn button(
        &self,
        id: &'static str,
        icon: &str,
        text: &str,
        off: bool,
        cx: &mut Context<Self>,
        then: fn(&mut Self, &Window, &mut Context<Self>),
    ) -> Div {
        div().relative().child(
            button(id)
                .icon(glyph(icon).size(px(18.)))
                .label(cx.text(text))
                .disabled(off || self.doing.busy)
                .on_click(cx.listener(move |this, _, window, cx| then(this, window, cx)))
                .named(id),
        )
    }

    /// The ways of hosting there are to choose from.
    fn skills(&self, agent: &AgentGetOutput, cx: &mut Context<Self>) -> Option<Div> {
        let skills = agent.available_skills.as_ref()?;
        let skills = skills.iter().map(|skill| {
            let mut name = skill.name.clone();
            if skill.is_default {
                name = format!("{name} ({})", cx.text("meet.hosting.skillDefaultTag"));
            }
            (skill.id.clone(), name.into())
        });
        let mut choices: Vec<(String, SharedString)> = skills.collect();
        if choices.is_empty() {
            return None;
        }
        choices.insert(0, (String::new(), cx.text("meet.hosting.skillDefault")));
        let this = cx.entity();
        let choice = choice_button("agent-skill", &self.skill, choices, move |skill, _, cx| {
            this.update(cx, |this, cx| {
                this.skill = skill;
                this.saved = false;
                cx.notify();
            });
        });
        let choice = row().child(choice);
        Some(field(cx.text("meet.hosting.skillChoose"), choice, cx))
    }

    /// What is there before an agent hosts.
    fn offers(&self, agent: Option<&AgentGetOutput>, cx: &mut Context<Self>) -> Div {
        let why = self.hosting.read(cx).refuses(cx);
        let off = why.is_some() || agent.is_none();
        let skills = agent.filter(|_| !off);
        let skills = skills.and_then(|agent| self.skills(agent, cx));
        column()
            .gap(px(12.))
            .child(div().child(cx.text("meet.hosting.explain")))
            .children(skills)
            .child(row().child(self.button(
                "appoint-agent",
                "smart_toy",
                "meet.hosting.appoint",
                off,
                cx,
                Self::appoint,
            )))
            .children(why.map(|why| quiet(why, cx)))
    }

    /// What it is and does now, and what stops it.
    fn stands(&self, agent: &AgentGetOutput, cx: &mut Context<Self>) -> Option<Div> {
        let hosting = self.hosting.read(cx);
        let (held, mine) = (hosting.is_held(), hosting.is_mine(cx));
        let name = hosting.name(cx)?;
        let person = agent.participant.as_ref()?;
        let state = if held {
            "held"
        } else {
            agent.state.as_deref().unwrap_or("idle")
        };
        let state = cx.text(&format!("meet.hosting.state.{state}"));
        let face = person.agent.as_ref().and_then(|it| it.face.as_ref());
        let face = face.map(|face| people::Face {
            shape: face.shape.clone(),
            color: face.color.clone(),
            eyes: face.eyes.clone(),
        });
        let face = people::agent(&person.user.id, name.clone(), face, "idle", 32.);
        let hears = hosting.listens();
        let notes = agent.settings.as_ref().and_then(|it| it.notes) == Some(true);
        let why = (!mine).then(|| cx.text("meet.hosting.onlyHostListen"));
        let hears = switch_line(
            "agent-hears",
            cx.text("meet.hosting.hearLabel"),
            why,
            hears,
            cx.listener(|this, on: &bool, window, cx| this.hear(*on, window, cx)),
            cx,
        );
        let notes = switch_line(
            "agent-notes",
            cx.text("meet.hosting.notesLabel"),
            Some(cx.text("meet.hosting.notesHint")),
            notes,
            cx.listener(|this, on: &bool, window, cx| {
                let on = *on;
                this.update(|input| input.notes = Some(on), window, cx, |_| {});
            }),
            cx,
        );
        let holds = if held {
            self.button(
                "resume-agent",
                "play_arrow",
                "meet.hosting.resume",
                !mine,
                cx,
                |this, window, cx| this.hold(false, window, cx),
            )
        } else {
            self.button(
                "hold-agent",
                "pause",
                "meet.hosting.hold",
                false,
                cx,
                |this, window, cx| this.hold(true, window, cx),
            )
        };
        let stops = self.button(
            "stop-agent",
            "stop_circle",
            "meet.hosting.stop",
            false,
            cx,
            Self::stop,
        );
        let only = (held && !mine).then(|| quiet(cx.text("meet.hosting.onlyAppointer"), cx));
        Some(
            column()
                .gap(px(12.))
                .child(
                    row().gap(px(12.)).child(face).child(
                        column()
                            .min_w_0()
                            .child(
                                row()
                                    .gap(px(6.))
                                    .child(div().truncate().child(ows_ui::cut::cut(name)))
                                    .child(super::mark(cx)),
                            )
                            .child(quiet(state, cx)),
                    ),
                )
                .child(hears)
                .child(notes)
                .child(row().flex_wrap().gap(px(8.)).child(holds).child(stops))
                .children(only),
        )
    }

    /// How it hosts, and what the person adds to that.
    fn way(&self, agent: &AgentGetOutput, cx: &mut Context<Self>) -> Option<Div> {
        let skill = agent.skill.as_ref()?;
        let from = if skill.source == "organization" {
            "meet.hosting.skillOrg"
        } else {
            "meet.hosting.skillShipped"
        };
        let mine = self.hosting.read(cx).is_mine(cx);
        let paint = cx.paint();
        let icon = if self.shows_skill {
            "keyboard_arrow_up"
        } else {
            "keyboard_arrow_down"
        };
        let head = row()
            .id("agent-way")
            .relative()
            .gap(px(8.))
            .p(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(paint.outline_variant)
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(quiet(cx.text("meet.hosting.skillLabel"), cx))
                    .child(div().truncate().child(ows_ui::cut::cut(skill.name.clone())))
                    .child(quiet(cx.text(from), cx)),
            )
            .when(mine, |head| {
                head.cursor_pointer()
                    .hover(|head| head.bg(paint.surface_hover))
                    .child(symbol(icon).size(px(20.)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.shows_skill = !this.shows_skill;
                        cx.notify();
                    }))
            })
            .named("agent-way");
        let body = (mine && self.shows_skill).then(|| {
            let text = self.instructions.read(cx).value();
            let same = self.skill == self.known.0 && text == self.known.1.as_str();
            let saves = self.button(
                "save-way",
                "check",
                "meet.hosting.skillSave",
                same,
                cx,
                |this, window, cx| {
                    let skill = this.skill.clone();
                    let text = this.instructions.read(cx).value().to_string();
                    let change = |input: &mut AgentUpdateInput| {
                        input.skill = Some(skill);
                        input.instructions = Some(text);
                    };
                    this.update(change, window, cx, |this| this.saved = true);
                },
            );
            let saved = self.saved;
            let saved = saved.then(|| quiet(cx.text("meet.hosting.skillSaved"), cx));
            column()
                .gap(px(12.))
                .children(self.skills(agent, cx))
                .child(field(
                    cx.text("meet.hosting.instructionsLabel"),
                    div()
                        .relative()
                        .child(Textarea::new(&self.instructions))
                        .named("agent-instructions"),
                    cx,
                ))
                .child(quiet(cx.text("meet.hosting.skillSecurityHint"), cx))
                .child(row().child(saves))
                .children(saved)
        });
        Some(column().gap(px(12.)).child(head).children(body))
    }

    /// What it may do by itself, what it asks, and what it never does.
    fn may(&self, agent: &AgentGetOutput, given: &Delegation, cx: &mut Context<Self>) -> Div {
        let mine = self.hosting.read(cx).is_mine(cx);
        let only = (!mine).then(|| quiet(cx.text("meet.hosting.onlyAppointer"), cx));
        let policies = agent.act_policies.as_deref().unwrap_or(&[]);
        let acts = ACTS.map(|(act, text, id)| {
            let most = policies.iter().find(|it| it.capability == act);
            let most = most.map_or("free", |it| it.most.as_str());
            let now = if most == "never" {
                "never"
            } else {
                ruling(given, act)
            };
            let label = cx.text(&format!("meet.hosting.perm.{text}"));
            let choices = ["free", "ask", "never"].into_iter();
            let choices = choices.filter(|choice| match most {
                "never" => *choice == "never",
                "ask" => *choice != "free",
                _ => true,
            });
            let choices = choices.map(|choice| {
                let text = cx.text(&format!("meet.hosting.perm.{choice}"));
                (choice.to_owned(), text)
            });
            let choices: Vec<_> = choices.collect();
            let forbidden = most == "never";
            let value = if mine && !forbidden {
                let (this, given) = (cx.entity(), given.clone());
                let chosen = move |to: String, window: &mut Window, cx: &mut App| {
                    this.update(cx, |this, cx| {
                        let lists = moved(&given, act, &to);
                        let change = |input: &mut AgentUpdateInput| input.lists = Some(lists);
                        this.update(change, window, cx, |_| {});
                    });
                };
                choice_button(id, &now.to_owned(), choices, chosen).into_any_element()
            } else {
                let text = cx.text(&format!("meet.hosting.perm.{now}"));
                quiet(text, cx).into_any_element()
            };
            let why = forbidden.then(|| quiet(cx.text("meet.hosting.perm.forbiddenByOrg"), cx));
            column()
                .child(
                    row()
                        .min_h(px(36.))
                        .gap(px(12.))
                        .justify_between()
                        .child(div().min_w_0().child(label))
                        .child(value),
                )
                .children(why)
        });
        let settings = agent.settings.clone().unwrap_or_default();
        let rule = settings.admit_rule.clone().unwrap_or_default();
        let (invited, colleagues) = (rule.invited, rule.organization);
        let (invited, colleagues) = (invited != Some(false), colleagues != Some(false));
        let named = rule.named_guests.clone();
        let admits = move |invited: bool, organization: bool| {
            let named_guests = named.clone();
            move |input: &mut AgentUpdateInput| {
                input.admit_rule = Some(ows_api::meet::agent_update::AdmitRule {
                    invited: Some(invited),
                    organization: Some(organization),
                    named_guests,
                });
            }
        };
        let (first, second) = (admits.clone(), admits);
        let lets_invited = switch_line(
            "agent-admits-invited",
            cx.text("meet.hosting.admitInvited"),
            None,
            invited,
            cx.listener(move |this, on: &bool, window, cx| {
                this.update(first(*on, colleagues), window, cx, |_| {});
            }),
            cx,
        );
        let lets_colleagues = switch_line(
            "agent-admits-colleagues",
            cx.text("meet.hosting.admitOrg"),
            None,
            colleagues,
            cx.listener(move |this, on: &bool, window, cx| {
                this.update(second(invited, *on), window, cx, |_| {});
            }),
            cx,
        );
        let tracks = switch_line(
            "agent-tracks",
            cx.text("meet.hosting.attendanceLabel"),
            None,
            settings.attendance == Some(true),
            cx.listener(|this, on: &bool, window, cx| {
                let on = *on;
                this.update(|input| input.attendance = Some(on), window, cx, |_| {});
            }),
            cx,
        );
        column()
            .gap(px(8.))
            .child(section(cx.text("meet.hosting.perm.title")))
            .children(only)
            .children(acts)
            .child(lets_invited)
            .child(lets_colleagues)
            .child(tracks)
    }
}

/// How an act is ruled now. What is in no list is asked.
fn ruling(given: &Delegation, act: &str) -> &'static str {
    let has = |list: &[String]| list.iter().any(|known| known == act);
    if has(&given.never) {
        "never"
    } else if has(&given.free) && !has(&given.ask) {
        "free"
    } else {
        "ask"
    }
}

/// The three lists with one act moved.
fn moved(given: &Delegation, act: &str, to: &str) -> ows_api::meet::agent_update::Lists {
    let list = |list: &[String], of: &str| {
        let others = list.iter().filter(|known| *known != act).cloned();
        let own = (of == to).then(|| act.to_owned());
        others.chain(own).collect()
    };
    ows_api::meet::agent_update::Lists {
        free: list(&given.free, "free"),
        ask: list(&given.ask, "ask"),
        never: list(&given.never, "never"),
    }
}

impl Does for Agent {
    fn doing(&mut self) -> &mut Doing {
        &mut self.doing
    }
    fn read(&mut self, cx: &mut Context<Self>) {
        self.hosting.update(cx, |hosting, cx| hosting.read(cx));
    }
}

impl Render for Agent {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let agent = self.hosting.read(cx).agent.clone();
        let hosts = agent.as_ref().and_then(|it| {
            let given = it.delegation.as_ref()?;
            it.participant.as_ref().map(|_| (it, given))
        });
        let body = match hosts {
            Some((agent, given)) => {
                let acted = agent.activity.as_deref().unwrap_or(&[]).iter();
                let acted: Vec<_> = acted.map(|act| div().child(told(act, cx))).collect();
                let acted = (!acted.is_empty()).then(|| {
                    column()
                        .gap(px(4.))
                        .child(section(cx.text("meet.hosting.activityTitle")))
                        .children(acted)
                        .relative()
                        .named("agent-activity")
                });
                column()
                    .gap(px(16.))
                    .children(self.stands(agent, cx))
                    .children(self.way(agent, cx))
                    .child(self.may(agent, given, cx))
                    .children(acted)
            }
            None => self.offers(agent.as_ref(), cx),
        };
        let problem = self.doing.problem.clone();
        column()
            .gap(px(12.))
            .child(section(cx.text("meet.hosting.title")))
            .child(body)
            .children(problem.map(|problem| trouble(problem, cx)))
            .children(self.memory.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_act_is_in_one_list() {
        let list = |acts: &[&str]| acts.iter().map(|act| (*act).to_owned()).collect();
        let given = Delegation {
            free: list(&["rtc.call.update", "chat.message.send"]),
            ask: list(&["rtc.call.end"]),
            ..Default::default()
        };
        assert_eq!(ruling(&given, "rtc.call.update"), "free");
        assert_eq!(ruling(&given, "rtc.call.end"), "ask");
        assert_eq!(ruling(&given, "rtc.participant.remove"), "ask");
        let lists = moved(&given, "rtc.call.update", "never");
        assert_eq!(lists.free, ["chat.message.send"]);
        assert_eq!(lists.ask, ["rtc.call.end"]);
        assert_eq!(lists.never, ["rtc.call.update"]);
    }
}
