//! What suggests the person to colleagues: the messages, minutes and files of theirs that say what they know about. Each
//! can be hidden. And the colleagues who know about something. The page's `KnowledgeContributions.tsx`.

use crate::model::{self, Contribution, Contributions};
use gpui::{
    AnyElement, AppContext, Context, Div, Entity, FontWeight, IntoElement, Render, Role,
    SharedString, Stateful, Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable,
    button::ButtonVariants,
    input::{InputEvent, InputState},
};
use ows_api::{Capability, knowledge::ExpertiseCorrect};
use ows_client::CallError;
use ows_ui::{
    Answer, Calls, Loaded, Named, Page, Paints, Route, Words,
    cards::{block, lines},
    open,
    parts::{
        column, failed, quiet, row, small_button, small_input, symbol, toast_problem, waiting_rows,
    },
    people::person,
};
use serde_json::{Value, json};

/// Someone was heard saying it in a meeting: `speakerRelation` of the page.
const SAID: &str = "minutes.speakerOf";

pub struct People {
    mine: Loaded<Contributions>,
    field: Entity<InputState>,
    found: Option<Loaded<Contributions>>,
    busy: bool,
}

impl People {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe(&field, |this: &mut Self, _, event: &InputEvent, cx| {
            match event {
                InputEvent::Change => this.found = None,
                InputEvent::PressEnter { .. } => this.find(cx),
                _ => {}
            }
            cx.notify();
        })
        .detach();
        Self {
            mine: Loaded::Waiting,
            field,
            found: None,
            busy: false,
        }
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        cx.work(
            |api| model::contributions(&api, None),
            |this, answer, cx| {
                this.mine.take(answer);
                cx.notify();
            },
        );
    }
    fn read_more(&mut self, cursor: String, window: &Window, cx: &mut Context<Self>) {
        self.busy = true;
        cx.work_in(
            window,
            move |api| model::contributions(&api, Some(&cursor)),
            |this, answer, window, cx| {
                this.busy = false;
                match (answer, &mut this.mine) {
                    (Ok(page), Loaded::Ready(mine)) => {
                        mine.next_cursor = page.next_cursor;
                        mine.entries.extend(page.entries);
                    }
                    (Err(error), _) => toast_problem(&error, window, cx),
                    _ => {}
                }
                cx.notify();
            },
        );
        cx.notify();
    }
    fn hide(&mut self, relation: String, hidden: bool, window: &Window, cx: &mut Context<Self>) {
        self.busy = true;
        let input = json!({ "relation": relation, "hidden": hidden });
        cx.work_in(
            window,
            move |api| api.call_value(ExpertiseCorrect::ID, &input),
            move |this, answer: Answer<Value>, window, cx| {
                this.busy = false;
                match (answer, &mut this.mine) {
                    (Ok(answer), Loaded::Ready(mine)) => {
                        let entry = mine.entries.iter_mut().find(|it| it.relation == relation);
                        if let Some(entry) = entry {
                            entry.hidden = answer["hidden"] == true;
                        }
                        this.found = None;
                    }
                    (Err(error), _) => toast_problem(&error, window, cx),
                    _ => {}
                }
                cx.notify();
            },
        );
        cx.notify();
    }
    fn find(&mut self, cx: &mut Context<Self>) {
        let about = self.field.read(cx).value().trim().to_owned();
        if about.is_empty() {
            return;
        }
        self.found = Some(Loaded::Waiting);
        cx.work(
            move |api| model::colleagues(&api, &about),
            |this, answer, cx| {
                let mut found = Loaded::Waiting;
                found.take(answer);
                this.found = Some(found);
                cx.notify();
            },
        );
        cx.notify();
    }

    /// What a contribution is about, and the way to where it was made.
    fn draw_subject(&self, at: &str, entry: &Contribution, cx: &Context<Self>) -> Stateful<Div> {
        let route = entry.passage().route();
        let text = if entry.role == SAID {
            let said = cx.text("knowledge.people.confirmedSpeaker");
            SharedString::from(format!("{said} {}", entry.subject))
        } else {
            entry.subject.clone().into()
        };
        div()
            .id(SharedString::from(format!("{at} {}", entry.relation)))
            .role(Role::Link)
            .flex_1()
            .min_w_0()
            .when_some(route, |line, route| {
                line.cursor_pointer()
                    .hover(|line| line.underline())
                    .on_click(move |_, window, cx| open(route.clone(), window, cx))
            })
            .truncate()
            .child(text)
    }

    fn draw_mine(&self, mine: &Contributions, cx: &mut Context<Self>) -> AnyElement {
        let rows = mine.entries.iter().map(|entry| {
            let (relation, hidden) = (entry.relation.clone(), entry.hidden);
            let act = small_button(SharedString::from(format!("hide {relation}")))
                .label(cx.text(if hidden {
                    "knowledge.people.include"
                } else {
                    "knowledge.people.exclude"
                }))
                .disabled(self.busy)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.hide(relation.clone(), !hidden, window, cx);
                }))
                .named(format!("hide {}", entry.subject));
            row()
                .min_h(px(44.))
                .gap(px(12.))
                .child(
                    symbol(if hidden {
                        "visibility_off"
                    } else {
                        "visibility"
                    })
                    .size(px(18.))
                    .flex_none()
                    .text_color(cx.paint().on_surface_variant),
                )
                .child(
                    self.draw_subject("mine", entry, cx)
                        .when(hidden, |subject| {
                            subject.text_color(cx.paint().on_surface_variant)
                        }),
                )
                .child(act)
                .into_any_element()
        });
        let rows: Vec<_> = rows.collect();
        let none = rows
            .is_empty()
            .then(|| quiet(cx.text("knowledge.people.noContributions"), cx));
        let more = mine.next_cursor.clone().map(|cursor| {
            small_button("more-contributions")
                .ghost()
                .label(cx.text("knowledge.people.more"))
                .disabled(self.busy)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.read_more(cursor.clone(), window, cx);
                }))
                .named("more-contributions")
        });
        column()
            .gap(px(8.))
            .children(none)
            .child(lines(rows, cx))
            .children(more.map(|more| row().child(more)))
            .relative()
            .named("contributions")
            .into_any_element()
    }

    fn draw_found(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        Some(match self.found.as_ref()? {
            Loaded::Waiting => waiting_rows(2).p_0().into_any_element(),
            Loaded::Failed(error) => {
                ows_ui::fields::problem(cx.problem(error), cx).into_any_element()
            }
            Loaded::Ready(found) if found.entries.is_empty() => {
                quiet(cx.text("knowledge.people.noMatches"), cx)
                    .relative()
                    .named("nobody")
                    .into_any_element()
            }
            Loaded::Ready(found) => {
                let rows = found.entries.iter().map(|entry| {
                    let name = &entry.person.name;
                    row()
                        .relative()
                        .min_h(px(44.))
                        .gap(px(12.))
                        .child(person(&entry.person.id, name.clone(), None, 28., cx))
                        .child(
                            div()
                                .flex_none()
                                .font_weight(FontWeight::MEDIUM)
                                .child(name.clone()),
                        )
                        .child(self.draw_subject("found", entry, cx))
                        .named(format!("colleague {name}"))
                        .into_any_element()
                });
                lines(rows.collect(), cx).into_any_element()
            }
        })
    }
}

impl Page for People {
    fn go(&mut self, _: &Route, _: &mut Window, cx: &mut Context<Self>) {
        self.read(cx);
    }
}

/// Two cards among those of the settings, which have the head and the ground of the page they stand in. Nothing where
/// the workspace suggests nobody.
impl Render for People {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mine = match &self.mine {
            Loaded::Waiting => waiting_rows(3).p_0().into_any_element(),
            // It is not for everyone, and nobody has to be told what they do not have.
            Loaded::Failed(CallError::Refused(_)) => return div().into_any_element(),
            Loaded::Failed(error) => {
                failed(error, cx.listener(|this, _, _, cx| this.read(cx)), cx).into_any_element()
            }
            Loaded::Ready(mine) if !mine.enabled => return div().into_any_element(),
            Loaded::Ready(mine) => self.draw_mine(mine, cx),
        };
        let empty = self.field.read(cx).value().trim().is_empty();
        let find = row()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .max_w(px(360.))
                    .relative()
                    .child(small_input(&self.field, cx))
                    .named("about"),
            )
            .child(
                small_button("find-people")
                    .label(cx.text("knowledge.people.search"))
                    .disabled(empty)
                    .on_click(cx.listener(|this, _, _, cx| this.find(cx)))
                    .named("find-people"),
            );
        let about = cx.text("knowledge.people.explanation");
        column()
            .w_full()
            .gap(px(16.))
            .child(
                block(
                    cx.text("knowledge.people.contributions"),
                    Some(about),
                    vec![],
                    cx,
                )
                .child(mine),
            )
            .child(
                block(cx.text("knowledge.people.find"), None, vec![], cx)
                    .child(find)
                    .children(self.draw_found(cx)),
            )
            .into_any_element()
    }
}
