//! What was asked in a call and what the answers rest on, with the questions that stayed open.

use crate::page::{
    cited::Cited,
    parts::{link, section},
};
use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, Window, px,
};
use ows_api::meet::{
    OpenquestionAdd, OpenquestionAddInput, SourcesList, SourcesListInput, SourcesListOutput,
    sources_list::Answer,
};
use ows_ui::{
    Calls, Loaded, Named, Paints, Words,
    parts::{card, chip, column, quiet, row, symbol, toast_problem},
};

pub struct Sources {
    call: String,
    found: Loaded<SourcesListOutput>,
    _followed: Subscription,
}

impl Sources {
    pub fn new(call: String, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            call,
            found: Loaded::Waiting,
            _followed: cx.follow(&["meet.answer.", "meet.openquestion."], Self::read),
        };
        this.read(cx);
        this
    }

    pub fn read(&mut self, cx: &mut Context<Self>) {
        let input = SourcesListInput {
            call: self.call.clone(),
            include_private: Some(true),
        };
        cx.read::<SourcesList>(&self.call.clone(), input, |this, answer, cx| {
            this.found.take(answer);
            cx.notify();
        });
    }

    /// Keeps a question nobody could answer for the minutes.
    fn keep(&mut self, answer: &Answer, window: &mut Window, cx: &mut Context<Self>) {
        let input = OpenquestionAddInput {
            call: self.call.clone(),
            question: answer.question.clone(),
            answer_id: Some(answer.id.clone()),
        };
        cx.call_in::<OpenquestionAdd>(window, input, |this, answer, window, cx| {
            if let Err(error) = answer {
                toast_problem(&error, window, cx);
            }
            this.read(cx);
        });
    }

    fn draw_answer(&self, answer: &Answer, cx: &mut Context<Self>) -> AnyElement {
        let paint = cx.paint();
        let citations = answer.citations.iter();
        let citations: Vec<_> = citations.map(|it| Cited::from(it).draw(cx)).collect();
        let offers = answer.visibility == "public"
            && answer.status == "unknown"
            && answer.offered_open_question == Some(true)
            && answer.open_question_id.is_none();
        let known = answer.clone();
        let keeps = offers.then(|| {
            row().child(
                link(
                    "note-for-minutes",
                    cx.text("meet.sources.noteForMinutes"),
                    cx.listener(move |this, _, window, cx| this.keep(&known, window, cx)),
                    cx,
                )
                .named("note-for-minutes"),
            )
        });
        let kept = answer.open_question_id.is_some();
        let kept = kept.then(|| quiet(cx.text("meet.sources.notedBadge"), cx));
        card(cx)
            .id(SharedString::from(answer.id.clone()))
            .p(px(12.))
            .gap(px(8.))
            .child(
                row()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(chip(
                        cx.text(&format!("meet.sources.status.{}", answer.status)),
                        paint.secondary_container,
                        paint.on_secondary_container,
                    ))
                    .child(quiet(
                        cx.text(&format!("meet.sources.channel.{}", answer.channel)),
                        cx,
                    ))
                    .child(quiet(answer.asked_by.name.clone(), cx)),
            )
            .child(
                gpui::div()
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(answer.question.clone()),
            )
            .child(answer.answer.clone())
            .children(citations)
            .children(keeps)
            .children(kept)
            .relative()
            .named(format!("answer {}", answer.question))
            .into_any_element()
    }

    /// Whether there is nothing to show of it: nobody asked anything, or the person was not in the call.
    pub fn is_empty(&self) -> bool {
        self.found.ready().is_none_or(|found| {
            let private = found.private_answers.as_ref();
            found.answers.is_empty()
                && found.open_questions.is_empty()
                && private.is_none_or(|answers| answers.is_empty())
        })
    }
}

impl Render for Sources {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Whoever was not in the call is told nothing about what was asked in it.
        let Some(found) = self.found.ready().cloned() else {
            return column();
        };
        let mut parts = column().gap(px(8.));
        let private = found.private_answers.unwrap_or_default();
        for (title, answers) in [
            ("meet.sources.publicHeading", found.answers),
            ("meet.sources.privateHeading", private),
        ] {
            if !answers.is_empty() {
                let answers: Vec<_> = answers.iter().map(|it| self.draw_answer(it, cx)).collect();
                parts = parts.child(section(cx.text(title))).children(answers);
            }
        }
        if !found.open_questions.is_empty() {
            let questions = found.open_questions.iter().map(|one| {
                row()
                    .items_start()
                    .gap(px(8.))
                    .child(symbol("help").size(px(18.)).flex_none())
                    .child(
                        column()
                            .min_w_0()
                            .child(one.question.clone())
                            .child(quiet(one.asked_by.name.clone(), cx)),
                    )
            });
            let questions: Vec<_> = questions.collect();
            parts = parts
                .child(section(cx.text("meet.sources.openQuestionsHeading")))
                .children(questions);
        }
        parts
    }
}
