//! What a search found: files by their names, the sources with their places, and the answer drawn from them. Both lists
//! are cards of lines in the same columns: the icon, what it is called, what it is, and the day.

use super::{NAMES, NamedFile, Results, Search, filters};
use crate::kind;
use gpui::{
    AnyElement, App, Context, Div, FontWeight, IntoElement, Role, SharedString, Stateful, div,
    prelude::*, px,
};
use gpui_component::{Disableable, button::ButtonVariants};
use ows_ui::{
    Loaded, Named, Paints, Route, When, Words,
    look::over,
    open,
    parts::{card, column, empty, glyph, quiet, row, small_button, symbol},
    passage::{Passage, marked, source_name},
    pieces::{app_color, soft_tile},
    report::report_button,
};

/// How wide what a thing is and its day are, at the right of every line.
const KIND: f32 = 104.;
const DAY: f32 = 88.;

/// A line of a card of results. What is in it stands in the same columns everywhere.
struct Hit {
    icon: AnyElement,
    title: SharedString,
    /// Where in it the words stand, such as the page.
    position: Option<SharedString>,
    snippet: Option<String>,
    kind: SharedString,
    changed: i64,
    route: Option<Route>,
}

impl Hit {
    fn draw(self, id: String, first: bool, words: &str, cx: &App) -> Stateful<Div> {
        let paint = cx.paint();
        let route = self.route;
        let column_of = |width: f32| quiet_end(width, cx);
        row()
            .id(SharedString::from(id))
            .role(Role::Link)
            .relative()
            .items_start()
            .gap(px(12.))
            .px(px(16.))
            .py(px(11.))
            .when(!first, |line| {
                line.border_t_1().border_color(paint.divider_soft)
            })
            .when_some(route, |line, route| {
                line.cursor_pointer()
                    .tab_index(0)
                    .hover(|line| line.bg(paint.state_hover))
                    .focus_visible(|line| line.bg(paint.state_hover))
                    .on_click(move |_, window, cx| open(route.clone(), window, cx))
            })
            .child(
                row()
                    .flex_none()
                    .size(px(20.))
                    .justify_center()
                    .child(self.icon),
            )
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(
                        row()
                            .gap(px(8.))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(marked(self.title, words, cx)),
                            )
                            .children(self.position.map(|at| quiet(at, cx).flex_none())),
                    )
                    .children(self.snippet.map(|text| {
                        div()
                            .text_size(px(13.))
                            .line_height(px(19.))
                            .text_color(paint.on_surface_variant)
                            .line_clamp(2)
                            .child(marked(text, words, cx))
                    })),
            )
            .child(column_of(KIND).truncate().child(self.kind))
            .child(
                column_of(DAY)
                    .text_right()
                    .children((self.changed > 0).then(|| cx.short(self.changed))),
            )
    }
}
fn quiet_end(width: f32, cx: &App) -> Div {
    div()
        .flex_none()
        .w(px(width))
        .text_size(px(12.))
        .line_height(px(20.))
        .text_color(cx.paint().on_surface_variant)
}

/// The passage as a line. The title is the file's name, else the first words where they are short enough for one, and
/// what the title says is not said again under it.
fn hit(passage: &Passage, file: Option<&NamedFile>, cx: &App) -> Hit {
    let text = passage.text.trim();
    let first = text.lines().next().unwrap_or_default().trim();
    let short = !first.is_empty() && first.chars().count() <= 120;
    let title: SharedString = match file {
        Some(file) => file.name.clone().into(),
        None if short => first.to_owned().into(),
        None => passage.source(cx),
    };
    let rest = if first == title.as_ref() {
        &text[first.len()..]
    } else {
        text
    };
    let snippet = rest.split_whitespace().collect::<Vec<_>>().join(" ");
    Hit {
        icon: match file {
            Some(file) => mark(&file.kind, cx),
            None => filters::mark(passage.module(), 20., cx).into_any_element(),
        },
        title,
        position: passage.position(cx),
        snippet: (!snippet.is_empty()).then_some(snippet),
        kind: match file {
            Some(file) => kind::name(&file.kind, cx),
            None => passage.source(cx),
        },
        changed: passage.updated_at,
        route: passage.route(),
    }
}
fn mark(of: &str, cx: &App) -> AnyElement {
    let (icon, ink) = kind::look(of, cx);
    symbol(icon)
        .size(px(20.))
        .text_color(ink)
        .into_any_element()
}

impl Search {
    fn draw_files(&self, results: &Results, cx: &mut Context<Self>) -> Option<AnyElement> {
        // A file whose text was found stands among the sources, with its place in it.
        let inside = |file: &&NamedFile| {
            !results.page.passages.iter().any(|passage| {
                passage.is_file() && passage.resource.id == file.id && passage.text != file.name
            })
        };
        let files: Vec<_> = results.files.iter().filter(inside).collect();
        if files.is_empty() {
            return None;
        }
        let words = results.request["query"].as_str().unwrap_or_default();
        let lines = files.iter().take(self.names).enumerate().map(|(at, file)| {
            Hit {
                icon: mark(&file.kind, cx),
                title: file.name.clone().into(),
                position: None,
                snippet: None,
                kind: kind::name(&file.kind, cx),
                changed: file.changed,
                route: Some(Route::of(["file", &file.id])),
            }
            .draw(format!("file {}", file.id), at == 0, words, cx)
            .named(format!("file {}", file.name))
        });
        let lines: Vec<_> = lines.collect();
        let more = (files.len() > self.names).then(|| {
            small_button("more-names")
                .ghost()
                .label(cx.text("knowledge.search.moreNames"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.names += NAMES.1;
                    cx.notify();
                }))
                .named("more-names")
        });
        let title = title("knowledge.search.names", files.len(), false, cx);
        Some(
            column()
                .gap(px(8.))
                .child(title)
                .child(card(cx).overflow_hidden().children(lines))
                .children(more.map(|more| row().child(more)))
                .into_any_element(),
        )
    }

    fn draw_report(&self, about: &str, words: &str, cx: &App) -> Option<AnyElement> {
        let words: String = words.chars().take(120).collect();
        let output = format!("{about}:{words}");
        self.reports
            .then(|| report_button(output, "search_result", cx).into_any_element())
    }

    fn draw_answer(&self, results: &Results, cx: &mut Context<Self>) -> Option<AnyElement> {
        let paint = cx.paint();
        let words = results.request["query"].as_str().unwrap_or_default();
        let mut sources = vec![];
        let content = match self.answer.as_ref()? {
            Loaded::Waiting => quiet(cx.text("knowledge.search.answering"), cx)
                .py(px(5.))
                .into_any_element(),
            Loaded::Failed(error) => {
                ows_ui::fields::problem(cx.problem(error), cx).into_any_element()
            }
            Loaded::Ready(answer) if answer.found => {
                let lines = answer.sources.iter().enumerate().map(|(at, passage)| {
                    let mut hit = hit(passage, results.file(passage), cx);
                    // The number is how the answer over it names the source.
                    hit.icon = quiet(format!("[{}]", at + 1), cx).into_any_element();
                    hit.draw(format!("answered {at}"), false, words, cx)
                        .into_any_element()
                });
                sources = lines.collect();
                // The page shows the words as they came. Here their marks are drawn, and their numbers lead to the
                // sources.
                row()
                    .items_start()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(answer.draw("search-answer", cx)),
                    )
                    .children(self.draw_report("search-answer", words, cx))
                    .into_any_element()
            }
            Loaded::Ready(_) => quiet(cx.text("knowledge.search.noAnswer"), cx)
                .py(px(5.))
                .into_any_element(),
        };
        let color = app_color("copilot");
        Some(
            card(cx)
                .relative()
                .overflow_hidden()
                .border_color(over(color, 0.35, paint.card))
                .child(
                    row()
                        .items_start()
                        .gap(px(12.))
                        .p(px(16.))
                        .bg(over(color, 0.05, paint.card))
                        .child(soft_tile("wand_stars", color, 28., cx))
                        .child(div().flex_1().min_w_0().child(content)),
                )
                .children(sources)
                .named("answer")
                .into_any_element(),
        )
    }

    pub(super) fn draw_results(&self, results: &Results, cx: &mut Context<Self>) -> AnyElement {
        let page = &results.page;
        let words = results.request["query"].as_str().unwrap_or_default();
        let files = self.draw_files(results, cx);
        if files.is_none() && page.passages.is_empty() && page.next_cursor.is_none() {
            return empty(
                "search",
                cx.text("knowledge.search.empty"),
                Some(cx.text("knowledge.search.tryAgain")),
                cx,
            )
            .h(px(420.))
            .named("empty")
            .into_any_element();
        }
        let missing: Vec<_> = page
            .unavailable_modules
            .iter()
            .map(|module| source_name(module, cx).to_string())
            .collect();
        let missing = (!missing.is_empty()).then(|| {
            let missing = missing.join(", ");
            let text = cx.text_with("knowledge.search.partial", &[("sources", missing.into())]);
            ows_ui::cards::note("info", text, ows_ui::cards::Tone::Look, cx)
        });
        let asking = matches!(self.answer, Some(Loaded::Waiting));
        let ask = (self.can_answer && !page.passages.is_empty()).then(|| {
            small_button("ask")
                .primary()
                .icon(glyph("wand_stars"))
                .label(cx.text("knowledge.answer"))
                .disabled(asking)
                .on_click(cx.listener(|this, _, _, cx| this.ask(cx)))
                .named("ask")
        });
        let has_more = page.next_cursor.is_some();
        let sources = (!page.passages.is_empty() || has_more).then(|| {
            let count = page.passages.len();
            let report = (count > 0).then(|| self.draw_report("search", words, cx));
            let lines = page.passages.iter().enumerate().map(|(at, passage)| {
                hit(passage, results.file(passage), cx)
                    .draw(format!("source {}", passage.id), at == 0, words, cx)
                    .named(format!("result {}", at + 1))
            });
            let lines: Vec<_> = lines.collect();
            let more = has_more.then(|| {
                small_button("more-sources")
                    .ghost()
                    .label(cx.text("knowledge.search.more"))
                    .disabled(self.reading_more)
                    .on_click(cx.listener(|this, _, _, cx| this.read_more(cx)))
                    .named("more-sources")
            });
            column()
                .gap(px(8.))
                .child(
                    title("knowledge.search.sources", count, has_more, cx)
                        .children(report.flatten())
                        .child(div().flex_1())
                        .children(ask),
                )
                .children(self.draw_answer(results, cx))
                .child(card(cx).overflow_hidden().children(lines))
                .children(more.map(|more| row().child(more)))
        });
        column()
            .gap(px(20.))
            .children(missing)
            .children(files)
            .children(sources)
            .into_any_element()
    }
}

impl Results {
    /// The file a passage stands in, where its name was found too.
    fn file(&self, passage: &Passage) -> Option<&NamedFile> {
        let mut files = self.files.iter();
        files.find(|file| passage.is_file() && file.id == passage.resource.id)
    }
}

fn title(text: &str, count: usize, more: bool, cx: &App) -> Div {
    let count = format!("{count}{}", if more { "+" } else { "" });
    row()
        .h(px(28.))
        .gap(px(8.))
        .child(
            div()
                .text_size(px(15.))
                .line_height(px(22.))
                .font_weight(FontWeight::BOLD)
                .child(cx.text(text)),
        )
        .child(quiet(count, cx))
}
