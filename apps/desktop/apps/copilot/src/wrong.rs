//! What was wrong with something the assistant wrote, for a person who wants to say it.

use gpui::{
    AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render, Styled, Window,
    div, prelude::*, px,
};
use gpui_component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
};
use ows_ui::{
    Named, Off, Paints, Words,
    parts::{column, quiet, row},
};

const REASONS: [&str; 7] = [
    "inaccurate",
    "out_of_date",
    "missing_sources",
    "not_what_i_asked",
    "unsafe_or_inappropriate",
    "tone_or_style",
    "other",
];
/// `FEEDBACK_NOTE_MAX_LENGTH` of platform/core/src/ai-feedback.ts.
const NOTE_MOST: usize = 2000;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Details {
    pub reasons: Option<Vec<String>>,
    pub note: Option<String>,
}

pub enum Said {
    Told(Details),
    Skipped,
}

pub struct Wrong {
    reasons: Vec<&'static str>,
    note: Entity<InputState>,
    pub busy: bool,
}
impl EventEmitter<Said> for Wrong {}

impl Wrong {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = cx.text("copilot.rating.notePlaceholder");
        let note = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        cx.subscribe(&note, |this, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.tell(cx);
            }
        })
        .detach();
        Self {
            reasons: vec![],
            note,
            busy: false,
        }
    }

    fn tell(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let reasons: Vec<_> = self.reasons.iter().map(|one| (*one).to_owned()).collect();
        let note: String = self.note.read(cx).value().trim().into();
        let note: String = note.chars().take(NOTE_MOST).collect();
        cx.emit(Said::Told(Details {
            reasons: (!reasons.is_empty()).then_some(reasons),
            note: (!note.is_empty()).then_some(note),
        }));
    }
}

impl Render for Wrong {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chips = REASONS.iter().map(|reason| {
            let chip = Button::new(*reason)
                .small()
                .disabled(self.busy)
                .label(cx.text(&format!("copilot.rating.reason.{reason}")));
            let chip = match self.reasons.contains(reason) {
                true => chip.primary(),
                false => chip,
            };
            chip.on_click(cx.listener(move |this, _, _, cx| {
                match this.reasons.contains(reason) {
                    true => this.reasons.retain(|one| one != reason),
                    false => this.reasons.push(reason),
                }
                cx.notify();
            }))
            .named(format!("reason {reason}"))
        });
        let chips: Vec<_> = chips.collect();
        let note = Input::new(&self.note)
            .small()
            .aria_label(cx.text("copilot.rating.noteLabel"))
            .off(self.busy, cx);
        let send = Button::new("rate")
            .primary()
            .small()
            .disabled(self.busy)
            .label(cx.text("copilot.rating.submitDetails"))
            .on_click(cx.listener(|this, _, _, cx| this.tell(cx)));
        let skip = Button::new("rate-skip")
            .ghost()
            .small()
            .disabled(self.busy)
            .label(cx.text("copilot.rating.skip"))
            .on_click(cx.listener(|_, _, _, cx| cx.emit(Said::Skipped)));
        column()
            .id(("wrong", cx.entity_id()))
            .gap(px(8.))
            .p(px(12.))
            .rounded(px(8.))
            .bg(cx.paint().surface_container)
            .child(quiet(cx.text("copilot.rating.reasonsTitle"), cx))
            .child(row().flex_wrap().gap(px(6.)).children(chips))
            .child(div().relative().w_full().child(note).named("rate-note"))
            .child(
                row()
                    .gap(px(8.))
                    .child(send.named("rate"))
                    .child(skip.named("rate-skip")),
            )
    }
}
