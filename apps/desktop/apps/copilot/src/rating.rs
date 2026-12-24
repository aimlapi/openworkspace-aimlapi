//! What the person thinks of something the assistant wrote: good or bad, and what was wrong if they want to say.

use crate::{
    wanted::{About, Wanted},
    wrong::{Details, Said, Wrong},
};
use gpui::{
    AnyElement, App, AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, Window, px,
};
use gpui_component::{Sizable, button::ButtonVariants};
use ows_api::copilot::{FeedbackDelete, FeedbackDeleteInput, FeedbackSubmit, FeedbackSubmitInput};
use ows_ui::{
    Answer, Calls, Named, Words,
    parts::{column, icon_button, row, toast, toast_problem},
};

pub struct Rating {
    output: String,
    /// What kind of thing it is, as the workspace calls it.
    kind: &'static str,
    verdict: &'static str,
    /// The kept record, which the next one replaces.
    record: Option<String>,
    /// While it asks what was wrong.
    wrong: Option<(Entity<Wrong>, Vec<Subscription>)>,
    /// Whether somebody collects what people think of this.
    wanted: Option<(Entity<Wanted>, Subscription)>,
}

impl Rating {
    pub fn new(output: String, kind: &'static str) -> Self {
        Self {
            output,
            kind,
            verdict: "",
            record: None,
            wrong: None,
            wanted: None,
        }
    }

    /// Looks once whether somebody asks what people think of it, and gives the question.
    pub fn wanted(
        &mut self,
        feature: &'static str,
        skill: Option<String>,
        cx: &mut Context<Self>,
    ) -> Option<Entity<Wanted>> {
        let (output, kind) = (self.output.clone(), self.kind);
        let (wanted, _) = self.wanted.get_or_insert_with(|| {
            let about = About {
                output,
                kind,
                feature,
                skill,
            };
            let wanted = cx.new(|cx| Wanted::new(about, cx));
            let changed = cx.observe(&wanted, |_, _, cx| cx.notify());
            (wanted, changed)
        });
        Some(wanted.clone()).filter(|wanted| !wanted.read(cx).is_empty())
    }

    fn rate(&mut self, verdict: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if self.verdict == verdict {
            match self.wrong.take() {
                None if verdict == "bad" => self.ask_why(window, cx),
                _ => {}
            }
            return cx.notify();
        }
        self.verdict = verdict;
        self.wrong = None;
        if verdict == "bad" {
            self.ask_why(window, cx);
        }
        self.keep(Details::default(), window, cx);
    }

    fn ask_why(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wrong = cx.new(|cx| Wrong::new(window, cx));
        let said = cx.subscribe_in(&wrong, window, |this, _, said, window, cx| {
            this.wrong = None;
            if let Said::Told(details) = said
                && *details != Details::default()
            {
                this.keep(details.clone(), window, cx);
            }
            cx.notify();
        });
        let grown = cx.observe(&wrong, |_, _, cx| cx.notify());
        self.wrong = Some((wrong, vec![said, grown]));
    }

    /// Keeps what the person thinks. The new record takes the place of the one before.
    fn keep(&mut self, details: Details, window: &mut Window, cx: &mut Context<Self>) {
        let input = FeedbackSubmitInput {
            output_id: self.output.clone(),
            output_kind: Some(self.kind.into()),
            level: Some(2),
            channel: Some("page".into()),
            verdict: self.verdict.into(),
            reasons: details.reasons,
            note: details.note,
            ..Default::default()
        };
        let before = self.record.clone();
        cx.notify();
        cx.work_in(
            window,
            move |api| {
                let record = api.call::<FeedbackSubmit>(&input)?.id;
                if let Some(id) = before.filter(|before| *before != record) {
                    // The older one is only superfluous: it may stay.
                    drop(api.call::<FeedbackDelete>(&FeedbackDeleteInput { id }));
                }
                Ok(record)
            },
            |this, answer: Answer<String>, window, cx| match answer {
                Ok(record) => {
                    this.record = Some(record);
                    if let Some((wanted, _)) = &this.wanted {
                        wanted.update(cx, |wanted, cx| wanted.rated(cx));
                    }
                    toast(cx.text("copilot.rating.thanks"), window, cx);
                }
                Err(error) => {
                    this.verdict = "";
                    this.wrong = None;
                    toast_problem(&error, window, cx);
                }
            },
        );
    }

    /// The two buttons, for where other actions stand beside them.
    pub fn thumbs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let marks = [
            ("good", "thumb_up", "copilot.rating.good"),
            ("bad", "thumb_down", "copilot.rating.bad"),
        ];
        let of = cx.entity_id();
        let marks = marks.map(|(verdict, icon, words)| {
            let button = icon_button((verdict, of), icon, cx.text(words)).small();
            let button = match self.verdict == verdict {
                true => button.secondary(),
                false => button,
            };
            let rate = cx.listener(move |this, _, window, cx| this.rate(verdict, window, cx));
            button.on_click(rate).named(verdict).into_any_element()
        });
        marks.into()
    }

    /// What was wrong, while it is asked.
    pub fn wrong(&self) -> Option<Entity<Wrong>> {
        self.wrong.as_ref().map(|(wrong, _)| wrong.clone())
    }
}

/// The rating under something a page shows, and the question of somebody who collects them, where the page's app asks
/// it for that `feature`. It lasts as long as that is shown.
pub fn under(
    output: &str,
    kind: &'static str,
    feature: Option<&'static str>,
    skill: Option<&str>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let key = SharedString::from(format!("rating-{output}"));
    let id = output.to_owned();
    let rating = window.use_keyed_state(key, cx, |_, _| Rating::new(id, kind));
    let skill = skill.map(str::to_owned);
    let wanted = feature
        .and_then(|feature| rating.update(cx, |rating, cx| rating.wanted(feature, skill, cx)));
    column()
        .gap(px(8.))
        .child(rating)
        .children(wanted)
        .into_any_element()
}

/// On its own, under something that has no other actions.
impl Render for Rating {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        column()
            .gap(px(8.))
            .child(row().gap(px(2.)).children(self.thumbs(cx)))
            .children(self.wrong())
    }
}
