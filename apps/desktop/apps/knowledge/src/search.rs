//! A search through everything of the workspace the person can read, over all apps at once: files by their names, and
//! what stands in files, messages, mails, meetings and to-dos, each with the way to its place. A model can answer from
//! what was found. The page's `UnifiedSearch` in `platform/client-core/src/knowledge.tsx`.

mod filters;
mod found;

use crate::model;
use gpui::{
    App, AppContext, Context, Entity, Focusable, IntoElement, Render, SharedString, Subscription,
    Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable,
    button::ButtonVariants,
    input::{InputEvent, InputState},
    scroll::ScrollableElement,
};
use jiff::{ToSpan, civil::Date, tz::TimeZone};
use ows_api::{
    Capability,
    drive::{FileSearch, FileSearchInput},
    knowledge::{Answer as Ask, SourceList, SourceListInput},
};
use ows_client::CallError;
use ows_ui::{
    Answer, Calls, Loaded, Named, Page, Route, When, Words,
    cited::Answered,
    fields::Days,
    open,
    parts::{button, card, column, empty, failed, input, row, symbol, waiting_rows},
    passage::FILE,
    pick::{Chosen, People},
    pieces::{ground, middle, page_title},
    report::SUBMIT,
};
use serde_json::{Value, json};
use std::time::Duration;

/// While one types, a search waits this long for the next letter, as on the page.
const PAUSE: Duration = Duration::from_millis(250);
/// The sources of one page, and the most an answer is drawn from.
const PAGE: usize = 12;
/// How many files are named at first, and how many more each time.
const NAMES: (usize, usize) = (5, 12);
/// How wide the page is at most: a line of what was found is read from its name to its day.
const WIDE: f32 = 960.;
const DATES: [&str; 5] = ["any", "today", "week", "month", "custom"];
/// The parts of a document that can be searched alone.
const FIELDS: [&str; 6] = [
    "body",
    "formula",
    "chart",
    "namedRange",
    "comment",
    "record",
];

#[derive(Clone, Debug, PartialEq)]
struct Filters {
    /// The type of resource, `chat.message`, or empty for all.
    source: String,
    field: String,
    date: String,
}
impl Default for Filters {
    fn default() -> Self {
        Self {
            source: String::new(),
            field: String::new(),
            date: "any".to_owned(),
        }
    }
}

struct NamedFile {
    id: String,
    name: String,
    kind: String,
    changed: i64,
}
struct Results {
    /// What was asked, which an answer and the next page ask again.
    request: Value,
    files: Vec<NamedFile>,
    page: model::Page,
}

pub struct Search {
    field: Entity<InputState>,
    filters: Filters,
    days: Days,
    person: Entity<People>,
    /// Every type that can be searched, with the module it belongs to.
    sources: Vec<(String, String)>,
    more_filters: bool,
    results: Option<Loaded<Results>>,
    names: usize,
    reading_more: bool,
    answer: Option<Loaded<Answered>>,
    can_answer: bool,
    /// Whether a problem with what is found can be told.
    reports: bool,
    /// Raised by every search: what an older one answers is dropped.
    turn: usize,
    _subscriptions: Vec<Subscription>,
}

/// The first and the last moment of a named span of days, the last one not counted.
fn moments(
    date: &str,
    days: (Option<Date>, Option<Date>),
    today: Date,
    zone: &TimeZone,
) -> (Option<i64>, Option<i64>) {
    let (first, last) = match date {
        "today" => (Some(today), Some(today)),
        "week" => (today.checked_sub(6.days()).ok(), Some(today)),
        "month" => (today.checked_sub(29.days()).ok(), Some(today)),
        "custom" => days,
        _ => (None, None),
    };
    let start = |day: Date| {
        let start = zone.to_timestamp(day.at(0, 0, 0, 0)).ok()?;
        Some(start.as_millisecond())
    };
    (
        first.and_then(start),
        last.and_then(|day| day.tomorrow().ok()).and_then(start),
    )
}

impl Search {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hint = cx.text("knowledge.search.query");
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let person = cx.new(|cx| {
            People::new("", window, cx)
                .finds(&["person"], &["directory"])
                .one()
        });
        let _subscriptions = vec![
            cx.subscribe_in(&field, window, |this, _, event, window, cx| match event {
                InputEvent::Change => this.typed(cx),
                InputEvent::PressEnter { .. } => this.enter(window, cx),
                _ => {}
            }),
            cx.subscribe(&person, |this, _, _: &Chosen, cx| this.search(cx)),
        ];
        cx.read::<SourceList>("", SourceListInput {}, |this: &mut Self, answer, _| {
            if let Ok(all) = answer {
                let pair = |one: ows_api::knowledge::source_list::Source| (one.r#type, one.module);
                this.sources = all.sources.into_iter().map(pair).collect();
            }
        });
        cx.usable(Ask::ID, |this, usable, cx| {
            this.can_answer = usable;
            cx.notify();
        });
        cx.usable(SUBMIT, |this, usable, cx| {
            this.reports = usable;
            cx.notify();
        });
        Self {
            field,
            filters: Filters::default(),
            days: Days::new(None, None, window, cx),
            person,
            sources: vec![],
            more_filters: false,
            results: None,
            names: NAMES.0,
            reading_more: false,
            answer: None,
            can_answer: false,
            reports: false,
            turn: 0,
            _subscriptions,
        }
    }

    /// What is typed in the field.
    fn line(&self, cx: &App) -> String {
        self.field.read(cx).value().trim().to_owned()
    }

    /// Looks for the words of an address, and leaves what was found before where it has none.
    fn show(&mut self, line: String, window: &mut Window, cx: &mut Context<Self>) {
        self.field.focus_handle(cx).focus(window, cx);
        if !line.is_empty() && line != self.line(cx) {
            self.field
                .update(cx, |field, cx| field.set_value(line, window, cx));
            self.search(cx);
        }
    }

    /// Puts what is searched into the address, so that the arrows of the bar lead back to it.
    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let line = self.line(cx);
        self.search(cx);
        if !line.is_empty() {
            open(Route::of(["copilot", "search"]).with("q", line), window, cx);
        }
    }

    fn typed(&mut self, cx: &mut Context<Self>) {
        self.turn += 1;
        let turn = self.turn;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let _ = this.update(cx, |this, cx| {
                if this.turn == turn {
                    this.search(cx);
                }
            });
        })
        .detach();
    }

    fn request(&self, cx: &App) -> Value {
        let clock = cx.clock();
        let (from, to) = moments(
            &self.filters.date,
            self.days.read(cx),
            clock.now().date(),
            &clock.zone,
        );
        let some = |text: &str| (!text.is_empty()).then(|| text.to_owned());
        let person = self.person.read(cx).ids().into_iter().next();
        let mut request = json!({
            "query": self.line(cx), "ranking": "keyword", "limit": PAGE,
            "type": some(&self.filters.source), "field": some(&self.filters.field),
            "person": person, "from": from, "to": to,
        });
        // The workspace takes a filter that is not there, and none that is null.
        if let Some(request) = request.as_object_mut() {
            request.retain(|_, value| !value.is_null());
        }
        request
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        self.turn += 1;
        (self.answer, self.reading_more, self.names) = (None, false, NAMES.0);
        let request = self.request(cx);
        if request["query"] == "" || !self.days.are_in_order(cx) {
            self.results = None;
            return cx.notify();
        }
        // Files are found by their names where nothing asks for more than a name can say.
        let is_plain = self.filters.source.is_empty() || self.filters.source == FILE;
        let is_plain = is_plain
            && ["field", "person", "from", "to"]
                .iter()
                .all(|name| request.get(name).is_none());
        if !matches!(self.results, Some(Loaded::Ready(_))) {
            self.results = Some(Loaded::Waiting);
        }
        let turn = self.turn;
        cx.work(
            move |api| {
                let page = model::search(&api, &request)?;
                let mut files = vec![];
                if is_plain {
                    let input = FileSearchInput {
                        query: request["query"].as_str().map(str::to_owned),
                        ..Default::default()
                    };
                    let found = api.call::<FileSearch>(&input)?.files;
                    files = found
                        .into_iter()
                        .map(|file| NamedFile {
                            kind: ows_ui::kind::of(&file.kind, &file.name).to_owned(),
                            id: file.id,
                            name: file.name,
                            changed: file.modified_at as i64,
                        })
                        .collect();
                }
                Ok(Results {
                    request,
                    files,
                    page,
                })
            },
            move |this, answer: Answer<Results>, cx| {
                if this.turn == turn {
                    let results = this.results.get_or_insert(Loaded::Waiting);
                    if answer.is_err() {
                        *results = Loaded::Waiting;
                    }
                    results.take(answer);
                    cx.notify();
                }
            },
        );
        cx.notify();
    }

    fn read_more(&mut self, cx: &mut Context<Self>) {
        let Some(Loaded::Ready(results)) = &self.results else {
            return;
        };
        let (mut request, turn) = (results.request.clone(), self.turn);
        request["cursor"] = json!(results.page.next_cursor);
        self.reading_more = true;
        cx.work(
            move |api| model::search(&api, &request),
            move |this, answer, cx| {
                if this.turn != turn {
                    return;
                }
                this.reading_more = false;
                if let (Some(Loaded::Ready(results)), Ok(page)) = (&mut this.results, answer) {
                    results.page.next_cursor = page.next_cursor;
                    results.page.passages.extend(page.passages);
                }
                cx.notify();
            },
        );
        cx.notify();
    }

    /// Lets a model answer the words that were searched, from the first sources alone.
    fn ask(&mut self, cx: &mut Context<Self>) {
        let Some(Loaded::Ready(results)) = &self.results else {
            return;
        };
        let evidence: Vec<_> = results
            .page
            .passages
            .iter()
            .take(PAGE)
            .map(|passage| json!({ "id": passage.id, "revision": passage.revision }))
            .collect();
        let mut request = results.request.clone();
        if let Some(request) = request.as_object_mut() {
            let question = request.remove("query").unwrap_or_default();
            request.insert("question".to_owned(), question);
            request.insert("evidence".to_owned(), Value::Array(evidence));
        }
        let turn = self.turn;
        self.answer = Some(Loaded::Waiting);
        cx.work(
            move |api| model::answer(&api, &request),
            move |this, answer, cx| {
                if this.turn != turn {
                    return;
                }
                let outdated = matches!(&answer, Err(CallError::Refused(error))
                    if ["precondition_failed", "not_found", "forbidden"].contains(&error.code.as_str()));
                if outdated {
                    // A source changed since it was found, or is no longer the person's to read.
                    this.search(cx);
                }
                let mut loaded = Loaded::Waiting;
                loaded.take(answer);
                this.answer = Some(loaded);
                cx.notify();
            },
        );
        cx.notify();
    }

    fn alter(&mut self, change: impl FnOnce(&mut Filters), cx: &mut Context<Self>) {
        change(&mut self.filters);
        self.search(cx);
    }
    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filters = Filters::default();
        self.days = Days::new(None, None, window, cx);
        self.person
            .update(cx, |person, cx| person.clear(window, cx));
        self.search(cx);
    }
    fn is_filtered(&self, cx: &App) -> bool {
        self.filters != Filters::default() || !self.person.read(cx).chosen().is_empty()
    }
}

impl Page for Search {
    fn go(&mut self, route: &Route, window: &mut Window, cx: &mut Context<Self>) {
        let line = route.get("q").unwrap_or_default().to_owned();
        self.show(line, window, cx);
    }
    fn title(&self, cx: &App) -> Option<SharedString> {
        Some(cx.text("knowledge.search.title"))
    }
}

impl Render for Search {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let results = match &self.results {
            None => empty(
                "search",
                cx.text("knowledge.searchAll"),
                Some(cx.text("knowledge.hint")),
                cx,
            )
            .h(px(420.))
            .into_any_element(),
            Some(Loaded::Waiting) => card(cx).child(waiting_rows(5)).into_any_element(),
            Some(Loaded::Failed(error)) => {
                failed(error, cx.listener(|this, _, _, cx| this.search(cx)), cx)
                    .h(px(420.))
                    .into_any_element()
            }
            Some(Loaded::Ready(results)) => self.draw_results(results, cx),
        };
        let find = row()
            .gap(px(8.))
            .child(
                div()
                    .flex_1()
                    .relative()
                    .child(
                        input(&self.field, cx)
                            .prefix(symbol("search").size(px(18.)))
                            .cleanable(true),
                    )
                    .named("find"),
            )
            .child(
                button("run")
                    .primary()
                    .label(cx.text("knowledge.search.run"))
                    .disabled(self.line(cx).is_empty())
                    .on_click(cx.listener(|this, _, window, cx| this.enter(window, cx)))
                    .named("run"),
            );
        ground(cx).size_full().child(
            div().flex_1().min_h_0().child(
                column().size_full().overflow_y_scrollbar().child(
                    middle(WIDE)
                        .child(page_title(cx.text("knowledge.search.title"), None, cx))
                        .child(
                            column()
                                .gap(px(12.))
                                .child(find)
                                .child(self.draw_sources(cx))
                                .child(self.draw_filters(cx)),
                        )
                        .child(results),
                ),
            ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_days_end_with_today() {
        let zone = TimeZone::UTC;
        let today = Date::constant(2026, 3, 10);
        let day = |year, month, day| {
            let date = Date::constant(year, month, day);
            let start = TimeZone::UTC.to_timestamp(date.at(0, 0, 0, 0)).unwrap();
            Some(start.as_millisecond())
        };
        let none = (None, None);
        assert_eq!(moments("any", none, today, &zone), (None, None));
        assert_eq!(
            moments("week", none, today, &zone),
            (day(2026, 3, 4), day(2026, 3, 11))
        );
        let own = (Some(Date::constant(2026, 1, 1)), None);
        assert_eq!(
            moments("custom", own, today, &zone),
            (day(2026, 1, 1), None)
        );
    }
}
