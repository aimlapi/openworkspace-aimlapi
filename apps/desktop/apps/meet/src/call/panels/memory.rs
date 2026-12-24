//! What a series of meetings keeps for its next one: decisions, what is still to do, what was put off. The agent that
//! hosts opens with it. It is apart from what anyone's own assistant remembers.

use super::{Does, Doing, nothing};
use crate::page::parts::{section, trouble};
use gpui::{
    App, AppContext, Context, Div, Entity, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, Window, div, px,
};
use gpui_component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
};
use ows_api::copilot::{
    PlaceMemoryAdd, PlaceMemoryAddInput, PlaceMemoryClear, PlaceMemoryClearInput,
    PlaceMemoryForget, PlaceMemoryForgetInput, PlaceMemoryList, PlaceMemoryListInput,
    PlaceMemoryUpdate, PlaceMemoryUpdateInput, place_memory_add::Memory as Entry,
};
use ows_ui::{
    Calls, Named, Paints, Words, Workspace,
    parts::{chip, column, confirm, icon_button, quiet, row},
    pick::choice_button,
};

const SERIES: &str = "meeting_series";
const KINDS: [&str; 5] = ["decision", "action_item", "parked", "preference", "note"];
/// The longest text the workspace takes (`platform/core/src/place-memory.ts`).
const MOST: usize = 1000;

pub struct Memory {
    series: String,
    /// Nothing where the workspace keeps no such memory.
    entries: Option<Vec<Entry>>,
    manages: bool,
    kind: String,
    field: Entity<InputState>,
    /// The entry that is being changed. The field below has its text meanwhile.
    changes: Option<Entry>,
    doing: Doing,
    _typed: Subscription,
}

impl Memory {
    pub fn new(series: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = cx.text("meet.seriesMemory.placeholder");
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let typed = cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => this.keep(window, cx),
            _ => {}
        });
        let mut this = Self {
            series,
            entries: None,
            manages: false,
            kind: KINDS[0].into(),
            field,
            changes: None,
            doing: Doing::default(),
            _typed: typed,
        };
        if Workspace::of(cx).has("copilot") {
            this.read(cx);
        }
        this
    }

    fn change(&mut self, entry: Option<Entry>, window: &mut Window, cx: &mut Context<Self>) {
        let (text, kind) = match &entry {
            Some(entry) => (entry.text.clone(), entry.category.clone()),
            None => (String::new(), KINDS[0].to_owned()),
        };
        self.field.update(cx, |field, cx| {
            field.set_value(text, window, cx);
            field.focus(window, cx);
        });
        (self.kind, self.changes) = (kind, entry);
        cx.notify();
    }

    /// Adds what is written, or puts it in place of the entry that is being changed.
    fn keep(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.field.read(cx).value().trim().to_owned();
        if text.is_empty() || self.doing.busy {
            return;
        }
        let text: String = text.chars().take(MOST).collect();
        let (place_kind, place_id) = (SERIES.to_owned(), self.series.clone());
        let done = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.change(None, window, cx);
        };
        match self.changes.clone() {
            Some(entry) => {
                let input = PlaceMemoryUpdateInput {
                    place_kind,
                    place_id,
                    id: entry.id,
                    expected_version: Some(entry.version),
                    text: Some(text),
                    category: Some(self.kind.clone()),
                    ..Default::default()
                };
                self.act::<PlaceMemoryUpdate>(input, window, cx, done);
            }
            None => {
                let input = PlaceMemoryAddInput {
                    place_kind,
                    place_id,
                    text,
                    category: Some(self.kind.clone()),
                    ..Default::default()
                };
                self.act::<PlaceMemoryAdd>(input, window, cx, done);
            }
        }
    }

    fn forget(&mut self, id: String, window: &Window, cx: &mut Context<Self>) {
        let input = PlaceMemoryForgetInput {
            place_kind: SERIES.into(),
            place_id: self.series.clone(),
            id,
        };
        self.act::<PlaceMemoryForget>(input, window, cx, |_, _, _| {});
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (title, lead) = ("meet.call.memoryClearTitle", "meet.call.memoryClearLead");
        let (title, lead) = (cx.text(title), cx.text(lead));
        let action = cx.text("meet.seriesMemory.clear");
        let this = cx.entity();
        let then = move |window: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| {
                let input = PlaceMemoryClearInput {
                    place_kind: SERIES.into(),
                    place_id: this.series.clone(),
                    category: None,
                };
                this.act::<PlaceMemoryClear>(input, window, cx, |_, _, _| {});
            });
        };
        confirm(title, lead, action, true, then, window, cx);
    }

    fn line(&self, entry: &Entry, cx: &mut Context<Self>) -> Div {
        let paint = cx.paint();
        let kind = cx.text(&format!("meet.seriesMemory.category.{}", entry.category));
        let text = entry.text.clone();
        let (changed, gone) = (entry.clone(), entry.id.clone());
        let acts = self.manages.then(|| {
            let id = |verb: &str| SharedString::from(format!("{verb} {text}"));
            row()
                .flex_none()
                .child(
                    div().relative().child(
                        icon_button(id("change"), "edit", cx.text("meet.seriesMemory.edit"))
                            .small()
                            .disabled(self.doing.busy)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.change(Some(changed.clone()), window, cx);
                            }))
                            .named(id("change")),
                    ),
                )
                .child(
                    div().relative().child(
                        icon_button(id("forget"), "delete", cx.text("meet.seriesMemory.forget"))
                            .small()
                            .disabled(self.doing.busy)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.forget(gone.clone(), window, cx);
                            }))
                            .named(id("forget")),
                    ),
                )
        });
        row()
            .items_start()
            .gap(px(8.))
            .child(chip(
                kind,
                paint.surface_container_high,
                paint.on_surface_variant,
            ))
            .child(div().flex_1().min_w_0().child(text.clone()))
            .children(acts)
    }
}

impl Does for Memory {
    fn doing(&mut self) -> &mut Doing {
        &mut self.doing
    }
    fn read(&mut self, cx: &mut Context<Self>) {
        let input = PlaceMemoryListInput {
            place_kind: SERIES.into(),
            place_id: self.series.clone(),
            ..Default::default()
        };
        cx.call::<PlaceMemoryList>(input, |this, answer, _| {
            if let Ok(answer) = answer {
                this.manages = answer.can_manage;
                this.entries = Some(answer.entries);
            }
        });
    }
}

impl Render for Memory {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(entries) = self.entries.clone() else {
            return div();
        };
        let lines: Vec<_> = entries.iter().map(|entry| self.line(entry, cx)).collect();
        let none = entries.is_empty();
        let writes = self.manages.then(|| {
            let kinds = KINDS.map(|kind| {
                let text = cx.text(&format!("meet.seriesMemory.category.{kind}"));
                (kind.to_owned(), text)
            });
            let this = cx.entity();
            let kind = choice_button(
                "memory-kind",
                &self.kind,
                kinds.into(),
                move |kind, _, cx| {
                    this.update(cx, |this, cx| {
                        this.kind = kind;
                        cx.notify();
                    });
                },
            );
            let empty = self.field.read(cx).value().trim().is_empty();
            let changes = self.changes.is_some();
            let text = if changes {
                "meet.seriesMemory.save"
            } else {
                "meet.seriesMemory.add"
            };
            let keep = Button::new("keep-memory")
                .label(cx.text(text))
                .disabled(empty || self.doing.busy)
                .on_click(cx.listener(|this, _, window, cx| this.keep(window, cx)))
                .named("keep-memory");
            let cancel = changes.then(|| {
                div().relative().child(
                    Button::new("leave-memory")
                        .ghost()
                        .label(cx.text("meet.seriesMemory.cancel"))
                        .on_click(cx.listener(|this, _, window, cx| this.change(None, window, cx)))
                        .named("leave-memory"),
                )
            });
            let clear = (!none && !changes).then(|| {
                div().relative().child(
                    Button::new("clear-memory")
                        .ghost()
                        .label(cx.text("meet.seriesMemory.clear"))
                        .disabled(self.doing.busy)
                        .on_click(cx.listener(|this, _, window, cx| this.clear(window, cx)))
                        .named("clear-memory"),
                )
            });
            column()
                .gap(px(8.))
                .child(row().child(kind))
                .child(
                    div()
                        .relative()
                        .child(Input::new(&self.field))
                        .named("memory"),
                )
                .child(
                    row()
                        .gap(px(8.))
                        .child(div().relative().child(keep))
                        .children(cancel)
                        .children(clear),
                )
        });
        let problem = self.doing.problem.clone();
        column()
            .relative()
            .pt(px(8.))
            .gap(px(8.))
            .child(section(cx.text("meet.seriesMemory.title")))
            .child(quiet(cx.text("meet.seriesMemory.intro"), cx))
            .children(none.then(|| nothing(cx.text("meet.seriesMemory.empty"), cx)))
            .children(lines)
            .children(writes)
            .children(problem.map(|problem| trouble(problem, cx)))
            .named("series-memory")
    }
}
