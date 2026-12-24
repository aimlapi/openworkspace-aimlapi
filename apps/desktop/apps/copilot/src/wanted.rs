//! Someone of the organization collects what people think of what the assistant writes, for some time. Under the
//! output that came last stands one line that asks for it. It says who asks, about what and until when, it never
//! opens a dialog, and it goes away for good when it is waved off.

use crate::wrong::{Details, Said, Wrong};
use gpui::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, Role, SharedString, Styled,
    Subscription, Window, div, prelude::*, px,
};
use gpui_component::{Disableable, Sizable, button::ButtonVariants};
use ows_api::copilot::{
    FeedbackRequestDismiss, FeedbackRequestDismissInput, FeedbackRequestNext,
    FeedbackRequestNextInput, FeedbackSubmit, FeedbackSubmitInput, feedback_request_next::Prompt,
};
use ows_ui::{
    Calls, Named, Paints, When, Words,
    board::press,
    parts::{column, icon_button, quiet, row, toast_problem},
};
use std::time::Duration;

/// How long the thanks stand there.
const THANKS: Duration = Duration::from_millis(3500);

/// What was written, for the workspace to know whether somebody asks about it.
#[derive(Clone)]
pub struct About {
    pub output: String,
    /// What kind of thing it is, as the workspace calls it.
    pub kind: &'static str,
    /// The feature it is from.
    pub feature: &'static str,
    pub skill: Option<String>,
}

pub struct Wanted {
    about: About,
    prompt: Option<Prompt>,
    wrong: Option<(Entity<Wrong>, Subscription)>,
    busy: bool,
    thanks: bool,
}

impl Wanted {
    pub fn new(about: About, cx: &mut Context<Self>) -> Self {
        let input = FeedbackRequestNextInput {
            output_id: about.output.clone(),
            output_kind: Some(about.kind.into()),
            feature_id: Some(about.feature.into()),
            skill_id: about.skill.clone(),
            ..Default::default()
        };
        cx.call::<FeedbackRequestNext>(input, |this, answer, cx| {
            // Nothing depends on it: where it cannot be asked, nobody is asked anything.
            this.prompt = answer.ok().and_then(|answer| answer.prompt);
            if this.prompt.is_some() {
                cx.notify();
            }
        });
        Self {
            about,
            prompt: None,
            wrong: None,
            busy: false,
            thanks: false,
        }
    }

    /// The person has said by the thumbs what they think. They are not asked again, unless they are answering here.
    pub fn rated(&mut self, cx: &mut Context<Self>) {
        if self.wrong.is_none() && self.prompt.take().is_some() {
            cx.notify();
        }
    }

    pub fn is_empty(&self) -> bool {
        self.prompt.is_none() && !self.thanks
    }

    fn busy(&mut self, busy: bool, cx: &mut Context<Self>) {
        self.busy = busy;
        if let Some((wrong, _)) = &self.wrong {
            wrong.update(cx, |wrong, cx| {
                wrong.busy = busy;
                cx.notify();
            });
        }
        cx.notify();
    }

    fn submit(
        &mut self,
        verdict: &str,
        details: Details,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(prompt) = self.prompt.as_ref().filter(|_| !self.busy) else {
            return;
        };
        let input = FeedbackSubmitInput {
            output_id: self.about.output.clone(),
            output_kind: Some(self.about.kind.into()),
            level: Some(3),
            channel: Some("page".into()),
            verdict: verdict.into(),
            reasons: details.reasons,
            note: details.note,
            request_id: Some(prompt.request_id.clone()),
        };
        self.busy(true, cx);
        cx.call_in::<FeedbackSubmit>(window, input, |this, answer, window, cx| {
            this.busy(false, cx);
            if let Err(error) = answer {
                return toast_problem(&error, window, cx);
            }
            (this.prompt, this.wrong) = (None, None);
            this.thanks = true;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(THANKS).await;
                _ = this.update(cx, |this, cx| {
                    this.thanks = false;
                    cx.notify();
                });
            })
            .detach();
        });
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        let Some(prompt) = self.prompt.take() else {
            return;
        };
        self.wrong = None;
        let input = FeedbackRequestDismissInput {
            request_id: prompt.request_id,
            output_id: self.about.output.clone(),
        };
        // It is gone either way: a request that has ended meanwhile asks nobody.
        cx.call::<FeedbackRequestDismiss>(input, |_, _, _| {});
        cx.notify();
    }

    fn ask_why(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wrong = cx.new(|cx| Wrong::new(window, cx));
        let said = cx.subscribe_in(&wrong, window, |this, _, said, window, cx| {
            let details = match said {
                Said::Told(details) => details.clone(),
                Said::Skipped => Details::default(),
            };
            this.submit("bad", details, window, cx);
        });
        self.wrong = Some((wrong, said));
        cx.notify();
    }
}

/// The question, unless it is the one the server writes in English where nobody wrote one.
fn question(prompt: &Prompt) -> Option<&str> {
    let (asker, target) = (&prompt.asker_label, &prompt.target_label);
    let own = format!("{asker} is asking for feedback on {target}. How was this output?");
    let asked = prompt.question.trim();
    (!asked.is_empty() && asked != own).then_some(asked)
}

impl Render for Wanted {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let bar = column()
            .id(("wanted", cx.entity_id()))
            .relative()
            .w_full()
            .gap(px(8.))
            .px(px(12.))
            .py(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(paint.outline_variant);
        let Some(prompt) = &self.prompt else {
            let thanks = quiet(cx.text("copilot.rating.thanks"), cx);
            let bar = bar.role(Role::Status).child(thanks).named("wanted-thanks");
            return div().children(self.thanks.then_some(bar));
        };
        let given = [
            ("asker", (&prompt.asker_label).into()),
            ("target", (&prompt.target_label).into()),
            ("until", cx.clock().date(prompt.ends_at as i64).into()),
        ];
        let who = cx.text_with("copilot.rating.requestPrefix", &given);
        let asked = match question(prompt) {
            Some(asked) => SharedString::from(asked),
            None => cx.text("copilot.rating.requestDefaultQuestion"),
        };
        let words = div()
            .flex_1()
            .min_w(px(220.))
            .child(SharedString::from(format!("{who} {asked}")));
        let answers = self.wrong.is_none().then(|| {
            let useful = press("useful", "copilot.rating.useful", cx)
                .small()
                .disabled(self.busy)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.submit("good", Details::default(), window, cx);
                }));
            let not = press("not-useful", "copilot.rating.notUseful", cx)
                .small()
                .disabled(self.busy)
                .on_click(cx.listener(|this, _, window, cx| this.ask_why(window, cx)));
            let away = icon_button("dismiss-wanted", "close", cx.text("copilot.rating.dismiss"))
                .small()
                .ghost()
                .disabled(self.busy)
                .on_click(cx.listener(|this, _, _, cx| this.dismiss(cx)));
            row()
                .flex_none()
                .gap(px(6.))
                .child(useful)
                .child(not)
                .child(away.named("dismiss-wanted"))
        });
        let wrong = self.wrong.as_ref().map(|(wrong, _)| wrong.clone());
        let bar = bar
            .role(Role::Group)
            .aria_label(cx.text("copilot.rating.requestRegion"))
            .child(
                row()
                    .w_full()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(words)
                    .children(answers),
            )
            .children(wrong);
        div().child(bar.named("wanted"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_servers_own_question_is_said_in_the_persons_language() {
        let mut prompt = Prompt {
            asker_label: "Quality".into(),
            target_label: "Copilot".into(),
            question: "Quality is asking for feedback on Copilot. How was this output?".into(),
            ..Default::default()
        };
        assert_eq!(question(&prompt), None);
        prompt.question = " Was the total right? ".into();
        assert_eq!(question(&prompt), Some("Was the total right?"));
    }
}
