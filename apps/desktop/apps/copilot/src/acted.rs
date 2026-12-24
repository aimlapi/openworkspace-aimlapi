//! What the assistant did on the way to an answer. That it went well is one quiet line, which opens to the calls; a
//! call that runs, waits or did not do what it was made for stays in sight.

use crate::{drawn::capability_title, talk::Talk, turn::Part};
use gpui::{
    AnyElement, App, Context, Div, IntoElement, ParentElement, Role, SharedString, Stateful,
    Styled, div, prelude::*, px,
};
use gpui_component::{Sizable, spinner::Spinner};
use ows_api::copilot::run_read::Step;
use ows_ui::{
    Named, Paints, Words,
    parts::{column, quiet, row, symbol},
};

/// What a step does, in the words of the page.
fn title_of(step: &Step, variant: &str, scoped: bool, cx: &App) -> SharedString {
    let own = match step.capability.as_str() {
        "office.document.create" => "copilot.step.createOffice",
        "office.document.export" => "copilot.step.exportOffice",
        "office.doc.read" => "copilot.step.readDoc",
        "office.doc.write" => "copilot.step.writeDoc",
        "office.sheet.read" => "copilot.step.readSheet",
        "office.sheet.write" => "copilot.step.writeSheet",
        "office.slide.read" => "copilot.step.readSlides",
        "office.slide.change" => "copilot.step.changeSlides",
        "office.slide.add" => "copilot.step.addSlides",
        "workspace.task.get" => "copilot.step.checkTask",
        "sites.part.read" => "copilot.sitePart.read",
        "sites.part.replace" => "copilot.sitePart.replace",
        "automation.connection.read" if scoped => "copilot.source.read",
        "knowledge.passage.search" if scoped => "copilot.source.search",
        _ => "",
    };
    if own.is_empty() {
        capability_title(&step.capability, variant, &step.title, cx)
    } else {
        cx.text(own)
    }
}

/// A line that opens to more: as quiet as the words around an answer, since the answer is what was asked for.
fn quiet_line(id: impl Into<gpui::ElementId>, open: bool, cx: &App) -> Stateful<Div> {
    let paint = cx.paint();
    row()
        .id(id)
        .role(Role::Button)
        .aria_expanded(open)
        .relative()
        .max_w_full()
        .min_h(px(28.))
        .ml(px(-6.))
        .px(px(6.))
        .gap(px(6.))
        .rounded(px(6.))
        .text_size(px(13.))
        .text_color(paint.on_surface_variant)
        .cursor_pointer()
        .hover(|line| line.bg(paint.state_hover))
}
fn arrow(open: bool) -> impl IntoElement {
    let icon = if open {
        "keyboard_arrow_down"
    } else {
        "chevron_right"
    };
    symbol(icon).size(px(16.)).flex_none()
}

impl Talk {
    /// Calls that were made one after the other. `places` says where they stand among the parts of the turn.
    pub fn steps(
        &self,
        at: usize,
        places: &[usize],
        scoped: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let parts = &self.rows[at].turn.parts;
        let steps = places.iter().filter_map(|place| match &parts[*place] {
            Part::Step { step, variant } => Some((*place, &**step, *variant)),
            _ => None,
        });
        let steps: Vec<_> = steps.collect();
        type Drawn<'a> = (usize, &'a Step, &'static str);
        let (done, others): (Vec<&Drawn>, Vec<&Drawn>) = steps
            .iter()
            .partition(|(_, step, _)| step.outcome == "done");
        let draw = |steps: Vec<&Drawn>, cx: &mut Context<Self>| {
            let steps = steps.into_iter();
            let steps = steps
                .map(|(place, step, variant)| self.step(at, *place, step, variant, scoped, cx));
            steps.collect::<Vec<_>>()
        };
        // One line stands for itself.
        if done.len() < 2 {
            return draw(steps.iter().collect(), cx);
        }
        let first = done[0].0;
        let key = format!("steps {} {first}", self.rows[at].turn.run.id);
        let open = self.open.contains(&key);
        let words = format!("{} \u{b7} {}", cx.text("copilot.steps"), done.len());
        let paint = cx.paint();
        let head = quiet_line(("steps", first), open, cx)
            .child(
                symbol("check_circle")
                    .size(px(16.))
                    .flex_none()
                    .text_color(paint.success),
            )
            .child(div().min_w_0().truncate().child(ows_ui::cut::cut(words)))
            .child(arrow(open))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.open.remove(&key) {
                    this.open.insert(key.clone());
                }
                this.grew(at, cx);
            }))
            .named("steps");
        let mut drawn = vec![row().child(head).into_any_element()];
        if open {
            let steps = draw(done, cx);
            let steps = column()
                .ml(px(7.))
                .pl(px(14.))
                .border_l_1()
                .border_color(paint.outline_variant)
                .children(steps);
            drawn.push(steps.into_any_element());
        }
        drawn.extend(draw(others, cx));
        drawn
    }

    fn step(
        &self,
        at: usize,
        place: usize,
        step: &Step,
        variant: &str,
        scoped: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let paint = cx.paint();
        let (icon, ink) = match step.outcome.as_str() {
            "done" | "proposed" => ("check_circle", paint.success),
            "waiting" => ("schedule", paint.warning),
            "conflict" => ("warning", paint.warning),
            _ => ("error", paint.error),
        };
        let mark = if step.outcome == "running" {
            Spinner::new().small().into_any_element()
        } else {
            let mark = symbol(icon).size(px(16.)).flex_none().text_color(ink);
            mark.into_any_element()
        };
        // What a tool that failed says is for whoever looks into it. A refusal says what to do.
        let (reason, detail) = match (step.outcome.as_str(), &step.reason) {
            // That one declined it is said already; the reason is for the model.
            ("done" | "declined", _) | (_, None) => (None, None),
            ("failed", Some(why)) => match step.capability.as_str() {
                "automation.flow.run" => (Some(cx.text("copilot.step.flowFailed")), None),
                "automation.flow.get" => (Some(cx.text("copilot.step.flowUnavailable")), None),
                _ => (None, Some(why.clone())),
            },
            (_, Some(why)) => (Some(SharedString::from(why.clone())), None),
        };
        let open = self.open.contains(&step.call);
        let call = step.call.clone();
        // The mark says that it went well. What it is otherwise takes a word.
        let word = cx.text(&format!("copilot.step.{}", step.outcome));
        let went_well = step.outcome == "done";
        let line = quiet_line(("step", place), open, cx)
            .when(went_well, |line| line.aria_label(word.clone()))
            .child(mark)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when(!went_well, |title| title.text_color(paint.on_surface))
                    .child(ows_ui::cut::cut(title_of(step, variant, scoped, cx))),
            )
            .when(!went_well, |line| line.child(quiet(word, cx).flex_none()))
            .child(arrow(open))
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.open.remove(&call) {
                    this.open.insert(call.clone());
                }
                this.grew(at, cx);
            }))
            .named(format!("step {}", step.capability));
        let more = open.then(|| std::iter::once(step.capability.clone()).chain(detail));
        let more = more.into_iter().flatten().map(|line| quiet(line, cx));
        column()
            .child(row().child(line))
            .child(
                column()
                    .pl(px(22.))
                    .gap(px(2.))
                    .children(reason.map(|reason| {
                        let line = div().pb(px(4.)).text_size(px(13.));
                        line.text_color(paint.on_surface_variant).child(reason)
                    }))
                    .children(more),
            )
            .into_any_element()
    }
}
