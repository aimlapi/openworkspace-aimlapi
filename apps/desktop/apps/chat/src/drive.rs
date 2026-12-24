//! Choosing something of Drive by its name.

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Window, div, prelude::*, px,
};
use gpui_component::{
    WindowExt,
    input::{InputEvent, InputState},
    scroll::ScrollableElement,
};
use ows_ui::{
    Calls, Loaded, Named, Paints, Words, kind,
    parts::{column, empty, failed, input, row, waiting},
};
use serde::Deserialize;
use serde_json::json;
use std::{mem, rc::Rc};

/// What was chosen.
#[derive(Clone, Debug)]
pub struct File {
    pub id: String,
    pub name: String,
    pub folder: bool,
}

/// Asks for one file, or a folder where `folders` says so.
pub fn ask(
    folders: bool,
    chosen: impl Fn(&File, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let search = cx.new(|cx| Search::new(folders, window, cx));
    let subscription = window.subscribe(&search, cx, move |_, file: &File, window, cx| {
        window.close_dialog(cx);
        chosen(file, window, cx);
    });
    let kept = Rc::new(subscription);
    window.open_dialog(cx, move |dialog, _, cx| {
        let _ = &kept;
        ows_ui::parts::framed(dialog, cx.text("chat.addFromDrive"), 520.).child(search.clone())
    });
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Hit {
    id: String,
    name: String,
    kind: String,
}
impl Hit {
    fn file(&self) -> File {
        File {
            id: self.id.clone(),
            name: self.name.clone(),
            folder: self.kind == "folder",
        }
    }
}
/// Files of Drive by their name, the last changed first.
struct Search {
    /// Folders are found too.
    folders: bool,
    input: Entity<InputState>,
    hits: Loaded<Vec<Hit>>,
    turn: usize,
    /// The turn whose answer is shown.
    answered: usize,
    /// Whether Enter was pressed before the answer was there.
    enters: bool,
    _typed: Subscription,
}
impl EventEmitter<File> for Search {}
impl Search {
    fn new(folders: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = cx.text("chat.searchDrive");
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        input.update(cx, |input, cx| input.focus(window, cx));
        let typed = cx.subscribe(&input, |this, _, event, cx| match event {
            InputEvent::Change => this.read(cx),
            // Whoever types a name and presses Enter at once means the file that is found for it, and not the first of
            // those that still stand there.
            InputEvent::PressEnter { .. } if this.answered != this.turn => this.enters = true,
            InputEvent::PressEnter { .. } => this.take_first(cx),
            _ => {}
        });
        let mut this = Self {
            folders,
            input,
            hits: Loaded::Waiting,
            turn: 0,
            answered: 0,
            enters: false,
            _typed: typed,
        };
        this.read(cx);
        this
    }
    fn take_first(&mut self, cx: &mut Context<Self>) {
        if let Some(hit) = self.hits.ready().and_then(|hits| hits.first()) {
            cx.emit(hit.file());
        }
    }
    fn read(&mut self, cx: &mut Context<Self>) {
        self.turn += 1;
        self.enters = false;
        let (turn, query) = (self.turn, self.input.read(cx).value().trim().to_owned());
        let input = json!({ "query": query, "limit": 40, "sort": "modifiedAt", "order": "desc" });
        cx.work(
            move |api| api.call_value("drive.file.search", &input),
            move |this, answer, cx| {
                if turn == this.turn {
                    this.answered = turn;
                    this.hits = match answer {
                        Ok(found) => {
                            let hits = Vec::<Hit>::deserialize(&found["files"]).unwrap_or_default();
                            Loaded::Ready(
                                hits.into_iter()
                                    .filter(|hit| this.folders || hit.kind != "folder")
                                    .collect(),
                            )
                        }
                        Err(error) => Loaded::Failed(error),
                    };
                    if mem::take(&mut this.enters) {
                        this.take_first(cx);
                    }
                }
            },
        );
    }
}
impl Render for Search {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let body = match &self.hits {
            Loaded::Waiting => waiting(cx).into_any_element(),
            Loaded::Failed(error) => {
                failed(error, cx.listener(|this, _, _, cx| this.read(cx)), cx).into_any_element()
            }
            Loaded::Ready(hits) if hits.is_empty() => {
                empty("search", cx.text("chat.noResults"), None, cx).into_any_element()
            }
            Loaded::Ready(hits) => {
                let rows = hits.iter().map(|hit| {
                    let file = hit.file();
                    row()
                        .id(SharedString::from(hit.id.clone()))
                        .relative()
                        .gap(px(10.))
                        .px(px(8.))
                        .h(px(36.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .hover(|line| line.bg(paint.surface_hover))
                        .child(kind::mark(kind::of(&hit.kind, &hit.name), 20., cx))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .child(ows_ui::cut::cut(hit.name.clone())),
                        )
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(file.clone())))
                        .named(format!("drive {}", hit.name))
                });
                let rows: Vec<_> = rows.collect();
                column().children(rows).into_any_element()
            }
        };
        column()
            .gap(px(8.))
            .child(
                div()
                    .relative()
                    .child(input(&self.input, cx))
                    .named("drive-search"),
            )
            .child(div().h(px(320.)).overflow_y_scrollbar().child(body))
    }
}
