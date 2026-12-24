//! How a turn looks: the person's words on the right, and under them what the assistant did and answered.

use crate::{
    answer::{self, Piece},
    attach::icon_of,
    order::Place,
    rating::Rating,
    said,
    talk::Talk,
    turn::Part,
    welcome::begin,
};
use gpui::{
    AnyElement, ClipboardItem, Context, Entity, IntoElement, ParentElement, SharedString, Styled,
    Window, div, prelude::*, px, relative,
};
use gpui_component::{Disableable, Sizable, spinner::Spinner};
use ows_ui::{
    Named, Paints, Route, Words,
    markdown::markdown,
    open,
    parts::{
        banner, column, glyph, icon_button, quiet, row, small_button, symbol, tiny_icon_button,
        toast,
    },
    workspace::open_in_browser,
};

/// How wide the conversation is at most: longer lines are hard to read.
pub const WIDTH: f32 = 720.;

/// The name of a capability: the page's, else the one it came with, else its id as words.
pub fn capability_title(id: &str, variant: &str, title: &str, cx: &gpui::App) -> SharedString {
    let language = cx.language();
    let named = |variant: &str| language.text_if(&format!("copilot.capability.{id}{variant}"));
    named(variant)
        .or_else(|| named(""))
        .or_else(|| (!title.is_empty()).then(|| title.to_owned().into()))
        .unwrap_or_else(|| id.replace('.', " ").into())
}

impl Talk {
    /// One entry of the list.
    pub fn draw(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let body = match (self.place(at), &self.pending, &self.notices) {
            (Some(Place::Told(at)), _, Some(notices)) => notices
                .clone()
                .update(cx, |notices, cx| notices.one(at, cx)),
            (Some(Place::Turn(at)), ..) if at < self.rows.len() => self.turn(at, window, cx),
            (Some(Place::Pending), Some(pending), _) => {
                let files = pending.files.iter();
                let files = files.map(|file| (file.name.clone(), file.kind.clone(), None));
                let asked = asked(&pending.prompt, files.collect(), None, cx);
                let wait = row().child(Spinner::new().small());
                column()
                    .gap(px(12.))
                    .child(asked)
                    .child(wait)
                    .into_any_element()
            }
            _ => div().into_any_element(),
        };
        let body = div().w_full().max_w(px(WIDTH)).child(body);
        div()
            .w_full()
            .flex()
            .justify_center()
            .px(px(self.margin()))
            .py(px(12.))
            // The first question does not stick to the head.
            .when(at == 0, |line| line.pt(px(28.)))
            .child(body)
            .into_any_element()
    }

    fn turn(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let turn = self.rows[at].turn.clone();
        let run = &turn.run;
        let files = run.attachments.iter().flatten();
        let files = files.map(|file| (file.name.clone(), file.kind.clone(), Some(file.id.clone())));
        let said = self.recording(at, cx);
        let said = said.map(|said| row().justify_end().child(said));
        let over = self.over_question(at, cx);
        let mut body = column()
            .gap(px(12.))
            .child(asked(&run.prompt, files.collect(), Some(over), cx))
            .children(said)
            .children(said::times(run, cx));
        let scoped = turn.scoped();
        let mut made: Vec<usize> = vec![];
        for (place, part) in turn.parts.iter().enumerate() {
            if let Part::Step { .. } = part {
                made.push(place);
                continue;
            }
            let steps = self.steps(at, &std::mem::take(&mut made), scoped, cx);
            body = body.children(together(steps));
            body = match part {
                Part::Text { message, text } => {
                    let key = format!("{}-{message}", run.id);
                    body.children(self.answer(at, &key, text, turn.ended(), window, cx))
                }
                Part::Said(text) => body.child(asked(text, vec![], None, cx)),
                Part::Step { .. } => body,
            };
        }
        let steps = self.steps(at, &made, scoped, cx);
        body = body.children(together(steps));
        if !turn.ended() && !turn.busy() && turn.ask.is_none() && run.answer.is_empty() {
            body = body.child(
                row()
                    .relative()
                    .gap(px(8.))
                    .child(Spinner::new().small())
                    .child(quiet(cx.text("copilot.thinking"), cx))
                    .named("thinking"),
            );
        }
        for output in turn.outputs() {
            body = body.child(self.output(at, &output, cx));
        }
        if !turn.outputs().is_empty() && run.state == "failed" {
            body = body.child(quiet(cx.text("copilot.output.partial"), cx));
        }
        if let Some(flow) = run.flow_draft.clone() {
            let link = Route::of(["flows", "f", &flow]);
            body = body.child(
                row().child(
                    small_button("flow-draft")
                        .icon(glyph("account_tree"))
                        .label(cx.text("copilot.flowDraft.open"))
                        .on_click(move |_, window, cx| open(link.clone(), window, cx))
                        .named("flow-draft"),
                ),
            );
        }
        if let Some(ask) = &turn.ask {
            body = body.child(self.ask(ask, cx));
        }
        body = match run.state.as_str() {
            "failed" => {
                let why = run.error.clone().map(SharedString::from);
                let why = why.unwrap_or_else(|| cx.text("copilot.failed"));
                let paint = cx.paint();
                body.child(
                    row()
                        .relative()
                        .items_start()
                        .gap(px(8.))
                        .px(px(12.))
                        .py(px(8.))
                        .rounded(px(8.))
                        .bg(paint.error_container)
                        .text_color(paint.on_error_container)
                        .child(symbol("error").size(px(18.)).flex_none())
                        .child(div().flex_1().min_w_0().child(why))
                        .named("run-failed"),
                )
            }
            "cancelled" => {
                let word = quiet(cx.text("copilot.cancelled"), cx);
                body.child(word.relative().named("run-stopped"))
            }
            _ => body,
        };
        if let Some(skills) = run.skills.as_ref().filter(|skills| !skills.is_empty()) {
            let names: Vec<_> = skills.iter().map(|skill| skill.name.as_str()).collect();
            let given = [
                ("count", names.len().into()),
                ("names", names.join(", ").into()),
            ];
            body = body.child(quiet(cx.text_with("copilot.skills.used", &given), cx));
        }
        let citations = run.source_citations.as_deref().unwrap_or_default();
        body = body.children(said::sources_of(citations, &run.answer, cx));
        if turn.ended() {
            if scoped && run.state == "done" && run.answer.is_empty() {
                body = body.child(banner("lock", cx.text("copilot.project.cannotVerify"), cx));
            }
            let rating = self.rating(&run.id, cx);
            let wrong = rating.read(cx).wrong();
            let skill = run.skills.iter().flatten().next();
            let skill = skill.map(|skill| skill.id.clone());
            let wanted = self
                .is_latest(at, cx)
                .then(|| rating.update(cx, |rating, cx| rating.wanted("copilot", skill, cx)));
            body = body
                .child(self.after(at, &rating, cx))
                .children(self.read_of(at, cx))
                .children(wrong)
                .children(wanted.flatten());
        }
        body.into_any_element()
    }

    /// What can be done with a question that was asked: it is taken along, changed, or asked again.
    fn over_question(&self, at: usize, cx: &mut Context<Self>) -> AnyElement {
        let prompt = self.rows[at].turn.run.prompt.clone();
        let copied = prompt.clone();
        let copy = tiny_icon_button(
            ("copy-question", at),
            "content_copy",
            cx.text("copilot.copyQuestion"),
        )
        .on_click(move |_, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
        });
        let edit = tiny_icon_button(
            ("edit-question", at),
            "edit",
            cx.text("copilot.editQuestion"),
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            this.composer
                .update(cx, |one, cx| one.write(&prompt, window, cx));
        }));
        row()
            .child(copy.named("copy-question"))
            .child(edit.named("edit-question"))
            .into_any_element()
    }

    fn answer(
        &mut self,
        at: usize,
        key: &str,
        text: &str,
        whole: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let pieces = answer::pieces(text, whole);
        let mut drawn = vec![];
        for (place, piece) in pieces.into_iter().enumerate() {
            let id = format!("{key}-{place}");
            drawn.push(match piece {
                Piece::Text(text) => div()
                    .w_full()
                    .min_w_0()
                    .child(markdown(SharedString::from(id), text, cx))
                    .into_any_element(),
                Piece::View(visual) => self.shown(at, id, &visual, window, cx).into_any_element(),
                Piece::Draft(text) => self.draft(at, id, &text, window, cx).into_any_element(),
                Piece::Choices(choices) => self.choices(choices, cx),
                Piece::Page(source) => self.page(id, source, cx),
                Piece::Source(source) => {
                    let code = format!("```\n{source}\n```");
                    markdown(SharedString::from(id), code, cx).into_any_element()
                }
            });
        }
        drawn
    }

    /// Replies to choose from. Choosing puts one into the field: sending stays with the person.
    fn choices(&self, choices: Vec<String>, cx: &mut Context<Self>) -> AnyElement {
        let buttons = choices.into_iter().map(|choice| {
            let (label, name) = (choice.clone(), format!("reply {choice}"));
            // A reply can be a sentence, and is read whole.
            begin(SharedString::from(name.clone()), cx)
                .py(px(5.))
                .child(div().min_w_0().child(label))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.composer
                        .update(cx, |one, cx| one.write(&choice, window, cx));
                }))
                .named(name)
        });
        let buttons: Vec<_> = buttons.collect();
        column()
            .gap(px(6.))
            .child(quiet(cx.text("copilot.answer.choices"), cx))
            .child(row().flex_wrap().gap(px(8.)).children(buttons))
            .into_any_element()
    }

    /// A page the assistant wrote: its text here, and the page itself where pages are shown.
    fn page(&self, id: String, source: String, cx: &mut Context<Self>) -> AnyElement {
        let place = self.in_browser();
        let look = small_button("page-in-browser")
            .icon(glyph("open_in_new"))
            .label(cx.text("copilot.pageInBrowser"))
            .on_click(move |_, _, cx| open_in_browser(&place, cx));
        column()
            .gap(px(8.))
            .child(
                row()
                    .justify_between()
                    .child(quiet(cx.text("copilot.visual.page"), cx))
                    .child(look.named("page-in-browser")),
            )
            .child(
                div()
                    .id(SharedString::from(format!("{id}-code")))
                    .max_h(px(320.))
                    .overflow_y_scroll()
                    .child(markdown(
                        SharedString::from(id),
                        format!("```html\n{source}\n```"),
                        cx,
                    )),
            )
            .into_any_element()
    }

    /// What can be done with an answer.
    fn after(
        &self,
        at: usize,
        rating: &Entity<Rating>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let run = &self.rows[at].turn.run;
        let prompt = run.prompt.clone();
        let text = answer::plain(&run.answer);
        let answered = !run.answer.is_empty();
        let idle = self.running().is_none();
        // The first sign begins where the text of the answer does.
        let actions = row().gap(px(2.)).ml(px(-6.));
        let actions = if answered {
            let copy = icon_button(("copy", at), "content_copy", cx.text("copilot.answer.copy"));
            actions
                .child(
                    copy.on_click(move |_, window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                        toast(cx.text("copilot.answer.copied"), window, cx);
                    })
                    .named("copy-answer"),
                )
                .children(rating.update(cx, |rating, cx| rating.thumbs(cx)))
                .child(self.reads(at, cx))
        } else {
            actions
        };
        let again = icon_button(("again", at), "refresh", cx.text("copilot.askAgain"));
        actions.child(
            again
                .disabled(!idle)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.say(prompt.clone(), window, cx);
                }))
                .named("ask-again"),
        )
    }

    /// What kept the last question from being asked. The question itself is in the field again.
    pub fn trouble(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let error = self.problem.as_ref()?;
        let paint = cx.paint();
        let away = icon_button("trouble-away", "close", cx.text("copilot.visual.close"))
            .on_click(cx.listener(|this, _, _, cx| this.forget_problem(cx)));
        Some(
            row()
                .relative()
                .w_full()
                .max_w(px(WIDTH))
                .gap(px(8.))
                .pl(px(12.))
                .rounded(px(8.))
                .bg(paint.error_container)
                .text_color(paint.on_error_container)
                .child(symbol("error").size(px(18.)))
                .child(div().flex_1().min_w_0().py(px(8.)).child(cx.problem(error)))
                .child(away)
                .named("trouble")
                .into_any_element(),
        )
    }
}

/// The steps between two parts of an answer, closer to each other than to the answer.
fn together(steps: Vec<AnyElement>) -> Option<gpui::Div> {
    (!steps.is_empty()).then(|| column().children(steps))
}

/// The person's own words, with the files they came with. `over` is what can be done with them, which stands beside
/// them under the pointer.
fn asked(
    prompt: &str,
    files: Vec<(String, String, Option<String>)>,
    over: Option<AnyElement>,
    cx: &gpui::App,
) -> impl IntoElement + use<> {
    let paint = cx.paint();
    let files = files.into_iter().map(|(name, kind, id)| {
        let named = format!("asked-with {name}");
        let card = row()
            .id(SharedString::from(named.clone()))
            .relative()
            .h(px(32.))
            .max_w_full()
            .gap(px(8.))
            .px(px(10.))
            .bg(paint.card)
            .border_1()
            .border_color(paint.card_outline)
            .rounded(px(8.))
            .child(
                symbol(icon_of(&name, &kind))
                    .size(px(18.))
                    .flex_none()
                    .text_color(paint.primary),
            )
            .child(
                div()
                    .min_w_0()
                    .max_w(px(260.))
                    .truncate()
                    .child(ows_ui::cut::cut(name)),
            );
        let card = match id {
            Some(id) => card
                .cursor_pointer()
                .hover(|card| card.bg(paint.card_hover))
                .on_click(move |_, window, cx| open(Route::of(["file", &id]), window, cx)),
            None => card,
        };
        card.named(named)
    });
    let files = files.collect::<Vec<_>>();
    let files = (!files.is_empty()).then(|| {
        let files = row().justify_end().flex_wrap().gap(px(6.)).children(files);
        files.w_full()
    });
    let words = div()
        .relative()
        .min_w_0()
        .px(px(14.))
        .py(px(8.))
        .rounded(px(12.))
        .rounded_tr(px(4.))
        .bg(paint.primary_container)
        .text_color(paint.on_primary_container)
        .child(prompt.to_owned())
        .named("asked");
    // The left of the line stays free, so that the person's side is seen at a glance.
    let line = row()
        .group("asked")
        .w_full()
        .justify_end()
        .items_end()
        .gap(px(4.))
        .pl(relative(0.1))
        .children(over.map(|over| {
            div()
                .flex_none()
                .opacity(0.)
                .group_hover("asked", |over| over.opacity(1.))
                .child(over)
        }))
        .child(words);
    column().gap(px(6.)).children(files).child(line)
}
