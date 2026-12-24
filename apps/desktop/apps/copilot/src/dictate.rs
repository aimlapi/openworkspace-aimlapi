//! Speaking a question instead of writing it. The words go where the cursor stands, or are asked at once where the
//! person wants that. Where the organization has them tidied first, the tidied words wait in the field with the words
//! as said beside them, until the person sends the one or goes back to the other: `modules/copilot/client/tidy.ts`.

use crate::{composer::Composer, voice::USE};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, Focusable, IntoElement, ParentElement, Role,
    SharedString, Styled, Subscription, Window, prelude::*, px,
};
use gpui_component::{Sizable, button::Button, input::TextareaState};
use ows_api::models::{VoiceTidy, VoiceTidyInput};
use ows_client::dictation::fitted;
use ows_ui::{
    Calls, Named, Route, Words,
    parts::{icon_button, quiet, row, toast},
    voice::{Dictated, Dictation},
    workspace::open_in_browser,
};
use std::ops::Range;

/// Tidied words that wait in the field.
struct Proposal {
    said: SharedString,
    /// What the field held with the words as they were said.
    spoken: String,
}

pub struct Dictates {
    dictation: Entity<Dictation>,
    /// Whether what the field holds was said, all of it or in part.
    pub spoken: bool,
    tidies: bool,
    proposal: Option<Proposal>,
    /// Raised by whatever settles what was said: words that come back tidied after it are out of date.
    turn: usize,
    /// What this put into the field itself, which is no edit of the person's.
    put: String,
    _heard: Subscription,
}

impl Dictates {
    pub fn new(
        field: &Entity<TextareaState>,
        window: &mut Window,
        cx: &mut Context<Composer>,
    ) -> Self {
        let field = field.focus_handle(cx);
        let dictation = cx.new(|cx| {
            let dictation = Dictation::new(USE, window, cx);
            dictation.may_send().into_field(field)
        });
        let heard = cx.subscribe_in(&dictation, window, |this, _, event, window, cx| {
            if let Dictated::Said {
                text,
                language,
                sends,
                tidy,
            } = event
            {
                this.take_in(text, language, (*sends, *tidy), window, cx);
            }
            cx.notify();
        });
        Self {
            dictation,
            spoken: false,
            tidies: false,
            proposal: None,
            turn: 0,
            put: String::new(),
            _heard: heard,
        }
    }
    pub fn is_busy(&self, cx: &App) -> bool {
        self.dictation.read(cx).is_busy()
    }
    /// The question goes, or another conversation comes: nothing that was said waits any more.
    pub fn settle(&mut self) {
        self.turn += 1;
        (self.spoken, self.tidies, self.proposal) = (false, false, None);
    }
    /// What the person writes stands: tidied words that are still on their way are not put over it.
    pub fn edited(&mut self, text: &str) {
        if text == self.put {
            return;
        }
        if self.tidies {
            self.turn += 1;
            self.tidies = false;
        }
        if text.trim().is_empty() {
            self.settle();
        }
    }
}

impl Composer {
    /// What was said, for the place of the cursor.
    fn take_in(
        &mut self,
        said: &str,
        language: &str,
        (sends, tidy): (bool, bool),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let field = self.field.read(cx);
        let (whole, at) = (field.value().to_string(), field.selected_range());
        let words = fitted(&whole[..at.start], &whole[at.end..], said, language);
        let text = format!("{}{words}{}", &whole[..at.start], &whole[at.end..]);
        let said = said.trim().to_owned();
        // Where the words stand, without the spaces that were set around them.
        let begins = at.start + words.find(&said).unwrap_or_default();
        let at_words = begins..begins + said.len();
        let cursor = at.start + words.len();
        let Some(dictates) = &mut self.dictates else {
            return;
        };
        dictates.settle();
        dictates.spoken = true;
        dictates.tidies = tidy;
        let turn = dictates.turn;
        self.put(text.clone(), cursor, window, cx);
        if !tidy {
            if sends {
                self.submit(window, cx);
            }
            return;
        }
        // The words as said can be read and changed while the model works.
        let input = VoiceTidyInput {
            r#use: USE.into(),
            text: said.clone(),
            language: (!language.is_empty()).then(|| language.to_owned()),
        };
        cx.call_in::<VoiceTidy>(window, input, move |this, answer, window, cx| {
            let Some(dictates) = this.dictates.as_mut().filter(|it| it.turn == turn) else {
                return;
            };
            dictates.tidies = false;
            let tidied = answer.ok().filter(|answer| answer.changed);
            match tidied.map(|answer| tidied_text(&text, at_words, &answer.text)) {
                Some(tidied) => {
                    dictates.proposal = Some(Proposal {
                        said: said.into(),
                        spoken: text,
                    });
                    let end = tidied.len();
                    this.put(tidied, end, window, cx);
                }
                // As it would have gone without a model that tidies.
                None if sends => this.submit(window, cx),
                None => {}
            }
            cx.notify();
        });
    }

    fn put(&mut self, text: String, cursor: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dictates) = &mut self.dictates {
            dictates.put.clone_from(&text);
        }
        self.write(&text, window, cx);
        self.field.update(cx, |field, cx| {
            field.set_selected_range(cursor..cursor, cx);
        });
    }

    /// The microphone, and what stands in the place of all tools while the person speaks. Without a speech model of
    /// the workspace there is the one of their browser, in the browser.
    pub fn microphone(&self, dictates: &Dictates, cx: &mut Context<Self>) -> AnyElement {
        let dictation = &dictates.dictation;
        if dictation.read(cx).is_there() {
            // What is likely to be said is the name of what is open.
            let seen = self.seen().and_then(|seen| seen.name.clone().ok());
            dictation.update(cx, |dictation, _| dictation.hints(seen));
            return dictation.clone().into_any_element();
        }
        icon_button("voice", "mic", cx.text("copilot.voiceInBrowser"))
            .on_click(cx.listener(|_, _, window, cx| {
                toast(cx.text("copilot.voiceOpened"), window, cx);
                open_in_browser(&Route::of(["copilot"]), cx);
            }))
            .named("voice")
            .into_any_element()
    }

    /// That words are being tidied, or the words as said beside the tidied ones.
    pub fn tidied(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dictates = self.dictates.as_ref()?;
        if dictates.tidies {
            let says = cx.text("copilot.tidy.working");
            let line = row()
                .id("tidies")
                .role(Role::Status)
                .aria_label(says.clone());
            let line = line.relative().px(px(8.)).child(quiet(says, cx));
            return Some(line.named("tidies").into_any_element());
        }
        let said = dictates.proposal.as_ref()?.said.clone();
        let says = SharedString::from(format!("{} {said}", cx.text("copilot.tidy.proposal")));
        let back = Button::new("as-said")
            .small()
            .label(cx.text("copilot.tidy.undo"))
            .on_click(cx.listener(|this, _, window, cx| {
                let proposal = this.dictates.as_mut().and_then(|it| it.proposal.take());
                if let Some(proposal) = proposal {
                    let end = proposal.spoken.len();
                    this.put(proposal.spoken, end, window, cx);
                }
            }));
        let line = row()
            .id("tidied")
            .role(Role::Group)
            .aria_label(cx.text("copilot.tidy.title"))
            .relative()
            .px(px(8.))
            .gap(px(8.))
            .child(quiet(says, cx).flex_1().min_w_0())
            .child(back.named("as-said"));
        Some(line.named("tidied").into_any_element())
    }
}

/// The field's text with the tidied words in the place of those that were said.
fn tidied_text(text: &str, at: Range<usize>, tidied: &str) -> String {
    format!("{}{}{}", &text[..at.start], tidied.trim(), &text[at.end..])
}

#[cfg(test)]
mod tests {
    use super::tidied_text;

    #[test]
    fn tidied_words_leave_what_was_written_around_them() {
        let text = "To Bob: um, we meet at nine. Bye";
        let at = text.find("um,").unwrap()..text.find(" Bye").unwrap();
        assert_eq!(
            tidied_text(text, at, " We meet at nine. "),
            "To Bob: We meet at nine. Bye"
        );
    }
}
