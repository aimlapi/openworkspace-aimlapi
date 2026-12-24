//! To-dos: the person's lists and views on the left, the to-dos of the one that is open, and the open to-do's details
//! beside them. The page's app is `modules/calendar/client/Tasks.tsx`; the to-dos are the module `todos`.

mod detail;
mod filter;
mod rows;
mod rules;

use detail::{Changed, Detail};
use filter::{VIEWS, day_of, is_shown};
use gpui::{
    App, AppContext, Context, Div, Entity, IntoElement, Render, SharedString, Subscription, Window,
    div, prelude::*, px,
};
use gpui_component::{
    input::{InputEvent, InputState},
    menu::DropdownMenu,
    scroll::ScrollableElement,
};
use ows_api::todos::{
    ItemComplete, ItemCompleteInput, ItemCreate, ItemCreateInput, ItemList, ItemListInput,
    ItemReopen, ItemReopenInput, ItemUpdate, ItemUpdateInput, ListCreate, ListCreateInput,
    ListDelete, ListDeleteInput, ListList, ListListInput, ListUpdate, ListUpdateInput,
    item_list::Item, list_list::List,
};
use ows_ui::{
    Calls, Entry, Loaded, Named, Page, Route, When, Words, Workspace, page,
    parts::{
        Ask, button, column, confirm, count, heading, icon_button, main_head, menu_item, row, side,
        side_button, side_head, side_row, side_section, symbol, toast, toast_problem,
    },
};
use rules::Rules;

pub fn entry() -> Entry {
    ows_ui::texts::add(
        include_str!("../texts/en.json"),
        include_str!("../texts/zh-CN.json"),
    );
    Entry {
        id: "tasks",
        name: "todos.name",
        icon: "task_alt",
        module: "todos",
        routes: &["tasks"],
        pinned: false,
        admins: false,
        page: page!(Todos),
    }
}

/// What the middle shows: one of the views, or a list.
#[derive(Clone, Debug, PartialEq)]
enum Place {
    View(&'static str),
    List(String),
}

pub struct Todos {
    lists: Loaded<Vec<List>>,
    items: Loaded<Vec<Item>>,
    place: Place,
    composer: Entity<InputState>,
    open: Option<(String, Entity<Detail>)>,
    /// A to-do a link names, opened once the to-dos are read.
    wanted: Option<String>,
    done_shown: bool,
    rules: Entity<Rules>,
    /// Raised by each change made here. An answer that was asked for before it is out of date, and another follows.
    turn: usize,
    _subscriptions: Vec<Subscription>,
}

impl Todos {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = cx.text("todos.add");
        let composer = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let entered = cx.subscribe_in(&composer, window, |this, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                this.add(window, cx);
            }
        });
        let changed = cx.follow(&["todos."], Self::read);
        let mut this = Self {
            lists: Loaded::Waiting,
            items: Loaded::Waiting,
            place: Place::View("all"),
            composer,
            open: None,
            wanted: None,
            done_shown: false,
            rules: cx.new(Rules::new),
            turn: 0,
            _subscriptions: vec![entered, changed],
        };
        this.read(cx);
        this
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        cx.read::<ListList>("", ListListInput {}, |this, lists, _| {
            this.lists.take(lists)
        });
        let zone = cx.clock().zone.iana_name().map(str::to_owned);
        let input = ItemListInput {
            time_zone: zone,
            ..Default::default()
        };
        let turn = self.turn;
        cx.read::<ItemList>("", input, move |this, answer, cx| {
            if this.turn != turn {
                return;
            }
            this.items.take(answer.map(|answer| answer.items));
            // The open to-do follows what changed, and closes when it is gone.
            if let Some((id, detail)) = &this.open {
                match this.item(id).cloned() {
                    Some(item) => {
                        let steps = this.steps(id);
                        detail.update(cx, |detail, cx| detail.fresh(item, steps, cx));
                    }
                    None => this.open = None,
                }
            }
        });
    }

    fn all(&self) -> &[Item] {
        self.items.ready().map_or(&[], Vec::as_slice)
    }
    fn item(&self, id: &str) -> Option<&Item> {
        self.all().iter().find(|item| item.id == id)
    }
    fn steps(&self, of: &str) -> Vec<Item> {
        let mut steps: Vec<_> = self
            .all()
            .iter()
            .filter(|item| item.parent.as_deref() == Some(of))
            .cloned()
            .collect();
        steps.sort_by(|a, b| a.position.total_cmp(&b.position));
        steps
    }
    fn list(&self, id: &str) -> Option<&List> {
        self.lists.ready()?.iter().find(|list| list.id == id)
    }
    fn list_name(&self, list: &List, cx: &App) -> SharedString {
        if list.primary && list.owner.id == Workspace::of(cx).me.user.id {
            cx.text("todos.mine")
        } else {
            list.title.clone().into()
        }
    }
    fn how_many(&self, view: &str, cx: &App) -> usize {
        let count = |item: &&Item| is_shown(item, view, cx) && item.parent.is_none();
        self.all().iter().filter(count).count()
    }

    /// The to-dos of what is open: those to do, and those that are done.
    fn shown(&self, cx: &App) -> (Vec<&Item>, Vec<&Item>) {
        let fits = |item: &&Item| match &self.place {
            Place::View(view) => is_shown(item, view, cx),
            Place::List(list) => {
                item.list == *list && matches!(item.state.as_str(), "open" | "done")
            }
        };
        let whole: Vec<_> = self.all().iter().filter(fits).collect();
        // A step stands under its to-do, and alone only where its to-do is not shown.
        let alone = |item: &&&Item| match &item.parent {
            None => true,
            Some(parent) => !whole.iter().any(|other| other.id == *parent),
        };
        let (mut open, mut done): (Vec<_>, Vec<_>) = whole
            .iter()
            .filter(alone)
            .copied()
            .partition(|item| item.state != "done");
        if matches!(self.place, Place::List(_)) {
            open.sort_by(|a, b| a.position.total_cmp(&b.position));
        } else {
            let day = |item: &Item| day_of(item).unwrap_or_else(|| "9999".into());
            open.sort_by(|a, b| {
                (day(a), a.position)
                    .partial_cmp(&(day(b), b.position))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        }
        done.sort_by(|a, b| b.completed_at.cmp(&a.completed_at));
        (open, done)
    }

    fn show(&mut self, place: Place, cx: &mut Context<Self>) {
        self.place = place;
        self.open = None;
        cx.notify();
    }

    fn look_at(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(item) = self.item(id).cloned() else {
            self.wanted = Some(id.to_owned());
            return;
        };
        let steps = self.steps(id);
        let lists = self.lists.ready().cloned().unwrap_or_default();
        let detail = cx.new(|cx| Detail::new(item, steps, lists, window, cx));
        self._subscriptions.truncate(2);
        self._subscriptions.push(
            cx.subscribe_in(&detail, window, |this, _, event, window, cx| match event {
                Changed::Saved => this.read(cx),
                Changed::Closed => {
                    this.open = None;
                    cx.notify();
                }
                Changed::Open(id) => this.look_at(&id.clone(), window, cx),
                Changed::Done(id) => this.finish(&id.clone(), None, window, cx),
            }),
        );
        self.open = Some((id.to_owned(), detail));
        cx.notify();
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let title = self.composer.read(cx).value().trim().to_owned();
        if title.is_empty() {
            return;
        }
        self.composer
            .update(cx, |composer, cx| composer.set_value("", window, cx));
        let mut input = ItemCreateInput {
            title,
            ..Default::default()
        };
        match &self.place {
            Place::List(list) => input.list = Some(list.clone()),
            Place::View("today") => input.due = Some(Some(cx.clock().now().date().to_string())),
            Place::View("starred") => input.starred = Some(true),
            Place::View(_) => {}
        }
        cx.call_in::<ItemCreate>(window, input, |this, answer, window, cx| match answer {
            Ok(item) => {
                this.turn += 1;
                if let Some(items) = this.items.ready_mut() {
                    items.push(item);
                }
            }
            Err(error) => toast_problem(&error, window, cx),
        });
    }

    /// Finishes a to-do, or opens it again. One with open steps asks about them first.
    fn finish(
        &mut self,
        id: &str,
        steps: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = self.item(id) else { return };
        let id = id.to_owned();
        if item.state == "done" {
            let input = ItemReopenInput { item: id };
            return cx.call_in::<ItemReopen>(window, input, |this, answer, window, cx| {
                this.took(answer.map(|_| ()), Some("todos.reopened"), window, cx);
            });
        }
        let open = (item.steps.total - item.steps.done).max(0);
        if open > 0 && steps.is_none() {
            return self.ask_steps(id, open, window, cx);
        }
        let input = ItemCompleteInput {
            item: id,
            steps: steps.map(str::to_owned),
            skip: None,
        };
        cx.call_in::<ItemComplete>(window, input, |this, answer, window, cx| {
            this.took(answer.map(|_| ()), Some("todos.completed"), window, cx);
        });
    }

    fn ask_steps(&mut self, id: String, open: i64, window: &mut Window, cx: &mut Context<Self>) {
        let question = cx.text_with("todos.openSteps", &[("count", open.into())]);
        let ask = Ask::new(cx.text("todos.complete"), cx.text("todos.finishSteps")).width(440.);
        let (this, other) = (cx.entity(), cx.entity());
        let (whole, only) = (id.clone(), id);
        ask.open(
            move |_, cx| {
                let (other, only) = (other.clone(), only.clone());
                column()
                    .gap(px(12.))
                    .child(question.clone())
                    .child(
                        row().child(
                            button("only-this")
                                .label(cx.text("todos.leaveSteps"))
                                .on_click(move |_, window, cx| {
                                    gpui_component::WindowExt::close_dialog(window, cx);
                                    other.update(cx, |this, cx| {
                                        this.finish(&only, Some("leave"), window, cx);
                                    });
                                })
                                .named("only-this"),
                        ),
                    )
                    .into_any_element()
            },
            move |window, cx| {
                this.update(cx, |this, cx| {
                    this.finish(&whole, Some("complete"), window, cx);
                });
                true
            },
            window,
            cx,
        );
    }

    fn took(
        &mut self,
        answer: ows_ui::Answer<()>,
        said: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (answer, said) {
            (Ok(()), Some(said)) => toast(cx.text(said), window, cx),
            (Ok(()), None) => {}
            (Err(error), _) => toast_problem(&error, window, cx),
        }
        self.turn += 1;
        self.read(cx);
    }

    fn star(&mut self, item: &Item, window: &Window, cx: &mut Context<Self>) {
        let starred = !item.starred;
        self.turn += 1;
        if let Some(kept) = self
            .items
            .ready_mut()
            .and_then(|items| items.iter_mut().find(|kept| kept.id == item.id))
        {
            kept.starred = starred;
        }
        let input = ItemUpdateInput {
            item: item.id.clone(),
            starred: Some(starred),
            ..Default::default()
        };
        cx.call_in::<ItemUpdate>(window, input, |this, answer, window, cx| {
            this.took(answer.map(|_| ()), None, window, cx);
        });
    }

    /// Asks for a list's name, to make one or to rename the open one.
    fn name_list(&mut self, of: Option<List>, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = cx.text("todos.listName");
        let name = of.as_ref().map(|list| list.title.clone());
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(name.unwrap_or_default())
        });
        let (title, action) = match of {
            Some(_) => ("todos.renameList", "todos.save"),
            None => ("todos.newList", "todos.create"),
        };
        let (shown, this) = (input.clone(), cx.entity());
        Ask::new(cx.text(title), cx.text(action)).width(420.).open(
            move |_, cx| ows_ui::parts::input(&shown, cx).into_any_element(),
            move |window, cx| {
                let title = input.read(cx).value().trim().to_owned();
                if title.is_empty() {
                    return false;
                }
                this.update(cx, |this, cx| {
                    this.save_list(of.as_ref(), title, window, cx)
                });
                true
            },
            window,
            cx,
        );
    }

    fn save_list(
        &mut self,
        of: Option<&List>,
        title: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let Some(list) = of else {
            let input = ListCreateInput { title };
            return cx.call_in::<ListCreate>(window, input, |this, answer, window, cx| {
                if let Ok(list) = &answer {
                    this.place = Place::List(list.id.clone());
                }
                this.took(answer.map(|_| ()), None, window, cx);
            });
        };
        let input = ListUpdateInput {
            list: list.id.clone(),
            title,
            expected_version: Some(list.version),
        };
        cx.call_in::<ListUpdate>(window, input, |this, answer, window, cx| {
            this.took(answer.map(|_| ()), None, window, cx);
        });
    }

    fn delete_list(&mut self, list: &List, window: &mut Window, cx: &mut Context<Self>) {
        let (this, id) = (cx.entity(), list.id.clone());
        confirm(
            cx.text_with("todos.deleteList", &[("name", (&list.title).into())]),
            cx.text("todos.deleteListLead"),
            cx.text("todos.delete"),
            true,
            move |window, cx| {
                this.update(cx, |_, cx| {
                    let input = ListDeleteInput { list: id.clone() };
                    cx.call_in::<ListDelete>(window, input, |this, answer, window, cx| {
                        if answer.is_ok() {
                            this.place = Place::View("all");
                        }
                        this.took(answer.map(|_| ()), Some("todos.listDeleted"), window, cx);
                    });
                });
            },
            window,
            cx,
        );
    }

    fn draw_side(&self, cx: &mut Context<Self>) -> Div {
        let views: Vec<_> = VIEWS
            .iter()
            .map(|(view, icon)| {
                let open = self.place == Place::View(view);
                let waits = match *view {
                    "pending" | "overdue" | "today" => self.how_many(view, cx),
                    _ => 0,
                };
                side_row(*view, open, cx)
                    .child(symbol(icon).size(px(18.)))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .child(ows_ui::cut::cut(cx.text(&format!("todos.view.{view}")))),
                    )
                    .children(
                        (waits > 0 && *view == "pending")
                            .then(|| count(waits, cx))
                            .flatten(),
                    )
                    .children((waits > 0 && *view != "pending").then(|| {
                        div()
                            .text_size(px(12.))
                            .opacity(0.8)
                            .child(waits.to_string())
                    }))
                    .on_click(cx.listener(|this, _, _, cx| this.show(Place::View(view), cx)))
                    .named(format!("view {view}"))
            })
            .collect();
        let lists: Vec<_> = self
            .lists
            .ready()
            .into_iter()
            .flatten()
            .map(|list| {
                let place = Place::List(list.id.clone());
                let open = self.place == place;
                let shared = list.owner.id != Workspace::of(cx).me.user.id;
                side_row(SharedString::from(list.id.clone()), open, cx)
                    .child(symbol(if shared { "group" } else { "list_alt" }).size(px(18.)))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .child(ows_ui::cut::cut(self.list_name(list, cx))),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.show(place.clone(), cx)))
                    .named(format!("list {}", list.title))
            })
            .collect();
        let new_list = side_button("new-list", "add", cx.text("todos.newList"), cx)
            .on_click(cx.listener(|this, _, window, cx| this.name_list(None, window, cx)))
            .named("new-list");
        side(cx)
            .child(side_head(cx.text("todos.name"), div()))
            .child(
                div().flex_1().min_h_0().child(
                    column()
                        .size_full()
                        .overflow_y_scrollbar()
                        .pb(px(12.))
                        .children(views)
                        .child(
                            row()
                                .justify_between()
                                .pt(px(8.))
                                .pr(px(8.))
                                .child(side_section(cx.text("todos.lists")))
                                .child(new_list),
                        )
                        .children(lists)
                        .child(self.rules.clone()),
                ),
            )
    }

    /// Whether what is written in the line that adds would show where the person is.
    fn may_add(&self) -> bool {
        !matches!(
            self.place,
            Place::View("done" | "pending" | "overdue" | "assigned" | "shared")
        ) && match &self.place {
            Place::List(id) => self.list(id).is_some_and(|list| list.access != "read"),
            Place::View(_) => true,
        }
    }

    fn draw_head(&self, cx: &mut Context<Self>) -> Div {
        let list = match &self.place {
            Place::List(id) => self.list(id).cloned(),
            Place::View(_) => None,
        };
        let title = match (&self.place, &list) {
            (Place::View(view), _) => cx.text(&format!("todos.view.{view}")),
            (Place::List(_), Some(list)) => self.list_name(list, cx),
            (Place::List(_), None) => "".into(),
        };
        let menu = list
            .filter(|list| list.access == "manage" && !list.primary)
            .map(|list| {
                let this = cx.entity();
                div().relative().named("list-menu").child(
                    icon_button("list-menu", "more_vert", cx.text("todos.listOptions"))
                        .dropdown_menu(move |menu, _, cx| {
                            let (rename, delete) = (list.clone(), list.clone());
                            let (first, second) = (this.clone(), this.clone());
                            menu.item(
                                menu_item("rename-list", "edit", cx.text("todos.renameList"))
                                    .on_click(move |_, window, cx| {
                                        first.update(cx, |this, cx| {
                                            this.name_list(Some(rename.clone()), window, cx);
                                        });
                                    }),
                            )
                            .item(
                                menu_item("delete-list", "delete", cx.text("todos.deleteThisList"))
                                    .on_click(move |_, window, cx| {
                                        second.update(cx, |this, cx| {
                                            this.delete_list(&delete, window, cx);
                                        });
                                    }),
                            )
                        }),
                )
            });
        main_head(cx)
            .child(div().flex_1().min_w_0().child(heading(title)))
            .children(menu)
    }
}

impl Page for Todos {
    /// `#/tasks`, `#/tasks/item/<id>`, `#/tasks/list/<id>`.
    fn go(&mut self, route: &Route, window: &mut Window, cx: &mut Context<Self>) {
        match (route.part(1), route.part(2)) {
            (Some("item"), Some(id)) => self.look_at(id, window, cx),
            (Some("list"), Some(id)) => self.show(Place::List(id.to_owned()), cx),
            (Some(view), None) => {
                if let Some((view, _)) = VIEWS.iter().find(|(known, _)| *known == view) {
                    self.show(Place::View(view), cx);
                }
            }
            _ => {}
        }
    }
    fn waiting(&self, cx: &App) -> usize {
        self.how_many("pending", cx)
    }
}

impl Render for Todos {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.items.ready().is_some()
            && let Some(id) = self.wanted.take()
            && self.item(&id).is_some()
        {
            self.look_at(&id, window, cx);
        }
        row()
            .items_stretch()
            .size_full()
            .child(self.draw_side(cx))
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(self.draw_head(cx))
                    .children(self.may_add().then(|| self.draw_add(window, cx)))
                    .child(div().flex_1().min_h_0().child(self.draw_list(window, cx))),
            )
            .children(self.open.as_ref().map(|(_, detail)| detail.clone()))
    }
}

#[cfg(test)]
mod tests {
    /// Every text the code names is there, in both languages.
    #[test]
    fn texts_are_complete() {
        ows_ui::texts::check(
            include_str!("../texts/en.json"),
            include_str!("../texts/zh-CN.json"),
            &[
                include_str!("lib.rs"),
                include_str!("detail.rs"),
                include_str!("detail/assistant.rs"),
                include_str!("detail/draw.rs"),
                include_str!("filter.rs"),
                include_str!("rows.rs"),
                include_str!("rules.rs"),
            ],
            &["todos."],
        );
    }
}
