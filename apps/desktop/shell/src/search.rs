//! One field that finds everything: apps and commands of the client at once, then people, conversations, files and
//! mail of the workspace as the person may read them. Arrow keys choose, Enter opens.

use crate::shell::{Appearance, palettes};
use gpui::{
    App, Bounds, Context, ElementId, Entity, FontWeight, IntoElement, Pixels, Render, Role,
    ScrollHandle, SharedString, Subscription, Task, Window, actions, div, prelude::*, px,
};
use gpui_component::{
    WindowExt,
    button::ButtonVariants,
    input::{Input, InputEvent, InputState},
    spinner::Spinner,
};
use ows_api::{contacts, drive, mail};
use ows_client::Api;
use ows_ui::{
    Calls, Entry, Named, Paints, Route, Words, Workspace,
    cut::{self, Cut},
    open,
    parts::{column, glyph, quiet, row, small_button, symbol},
    people::person as face,
    pieces,
    texts::Language,
};
use std::{rc::Rc, time::Duration};

actions!(search, [Up, Down]);
const CONTEXT: &str = "Search";
/// How long the person pauses before the workspace is asked.
const PAUSE: Duration = Duration::from_millis(160);
const EACH: usize = 4;
/// Where it begins. A dialog keeps 16 from the window's edge by itself.
const TOP: f32 = 5.;

pub fn keys(cx: &mut App) {
    cx.bind_keys([
        gpui::KeyBinding::new("up", Up, Some(CONTEXT)),
        gpui::KeyBinding::new("down", Down, Some(CONTEXT)),
    ]);
}

#[derive(Clone)]
enum Act {
    Go(Route),
    Look(Appearance),
}

#[derive(Clone)]
struct Found {
    group: &'static str,
    title: SharedString,
    lead: SharedString,
    face: Face,
    act: Act,
}
#[derive(Clone)]
enum Face {
    /// An app, by its id.
    App(&'static str),
    /// A thing of an app: the icon, and the app.
    Icon(&'static str, &'static str),
    Person(String, Option<String>),
    /// A file, by its kind and its name.
    File(String, String),
}

/// A message as one line: what it says, without the marks it is written with.
fn one_line(text: &str) -> String {
    let words: Vec<_> = text.split_whitespace().collect();
    words.join(" ").replace(['*', '`', '~'], "")
}

pub struct Search {
    entries: Rc<Vec<Entry>>,
    administers: bool,
    input: Entity<InputState>,
    here: Vec<Found>,
    /// The answer of each part of the workspace, in the order they are shown.
    there: Vec<Option<Vec<Found>>>,
    chosen: usize,
    asking: usize,
    turn: usize,
    pause: Option<Task<()>>,
    scroll: ScrollHandle,
    _subscription: Subscription,
}

impl Search {
    pub fn new(
        entries: Rc<Vec<Entry>>,
        administers: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = cx.text("shell.find.placeholder");
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let _subscription = cx.subscribe_in(
            &input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => this.typed(cx),
                InputEvent::PressEnter { .. } => this.choose(this.chosen, window, cx),
                _ => {}
            },
        );
        Self {
            entries,
            administers,
            input,
            here: vec![],
            there: vec![],
            chosen: 0,
            asking: 0,
            turn: 0,
            pause: None,
            scroll: ScrollHandle::new(),
            _subscription,
        }
    }

    /// Opens it over `field`, the bar's: one goes on where one clicked.
    pub fn open(this: &Entity<Self>, field: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        this.update(cx, |search, cx| {
            search
                .input
                .update(cx, |input, cx| input.set_value("", window, cx));
            search.typed(cx);
        });
        let view = this.clone();
        window.open_dialog(cx, move |dialog, window, _| {
            // The field stands beside the middle, since the window's own buttons do on one side alone.
            let room = window.viewport_size().width;
            let width = (field.size.width + px(16.))
                .max(px(560.))
                .min(room - px(32.));
            let aside = field.center().x - room / 2.;
            dialog
                .w(width)
                .ml(if field.size.width > px(0.) {
                    aside
                } else {
                    px(0.)
                })
                .margin_top(px(0.))
                .mt(px(TOP - 16.))
                .close_button(false)
                .on_ok(|_, _, _| false)
                .p_0()
                .child(view.clone())
        });
        let input = this.read(cx).input.clone();
        input.update(cx, |input, cx| input.focus(window, cx));
    }

    fn typed(&mut self, cx: &mut Context<Self>) {
        let typed = self.input.read(cx).value().trim().to_owned();
        self.turn += 1;
        self.chosen = 0;
        self.here = self.here(&typed, cx);
        self.there.clear();
        self.asking = 0;
        self.pause = None;
        if !typed.is_empty() {
            let turn = self.turn;
            self.asking = 1;
            self.pause = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(PAUSE).await;
                let _ = this.update(cx, |this, cx| {
                    if this.turn == turn {
                        this.asking = 0;
                        this.ask(typed, cx);
                    }
                });
            }));
        }
        cx.notify();
    }

    /// What the client finds by itself.
    fn here(&self, typed: &str, cx: &App) -> Vec<Found> {
        let lower = typed.to_lowercase();
        let fits = |id: &str| {
            Language::ALL
                .iter()
                .any(|language| language.text(id).to_lowercase().contains(&lower))
        };
        let mut found: Vec<Found> = self
            .entries
            .iter()
            .filter(|entry| fits(entry.name))
            .map(|entry| Found {
                group: "shell.find.apps",
                title: cx.text(entry.name),
                lead: SharedString::default(),
                face: Face::App(entry.id),
                act: Act::Go(Route::of([entry.routes[0]])),
            })
            .collect();
        if fits("shell.settings") {
            found.push(Found {
                group: "shell.find.apps",
                title: cx.text("shell.settings"),
                lead: SharedString::default(),
                face: Face::App("settings"),
                act: Act::Go(Route::of(["settings"])),
            });
        }
        if typed.is_empty() {
            return found;
        }
        let kept = Appearance::kept(&Workspace::of(cx).store);
        for (id, icon, dark) in [
            ("shell.look.light", "light_mode", Some(false)),
            ("shell.look.dark", "dark_mode", Some(true)),
        ] {
            if fits(id) {
                let palette = kept.palette.clone();
                found.push(self.command(cx.text(id), icon, Appearance { palette, dark }));
            }
        }
        for (palette, name) in palettes(cx) {
            if name.to_lowercase().contains(&lower) || palette.contains(&lower) {
                let look = Appearance {
                    palette: palette.into(),
                    dark: kept.dark,
                };
                let title = cx.text_with("shell.find.palette", &[("name", name.as_ref().into())]);
                found.push(self.command(title, "palette", look));
            }
        }
        found
    }
    fn command(&self, title: SharedString, icon: &'static str, look: Appearance) -> Found {
        Found {
            group: "shell.find.commands",
            title,
            lead: SharedString::default(),
            face: Face::Icon(icon, "settings"),
            act: Act::Look(look),
        }
    }

    /// What the workspace finds. Every part is asked at once. An answer is shown after those that stand above it, so that
    /// nothing moves away from under the pointer.
    fn ask(&mut self, typed: String, cx: &mut Context<Self>) {
        let workspace = Workspace::of(cx);
        let has = |module: &str| workspace.has(module);
        let clock = workspace.clock.clone();
        type Ask = Box<dyn FnOnce(Api) -> Vec<Found> + Send>;
        let mut asks: Vec<Ask> = vec![];
        if has("contacts") {
            let query = typed.clone();
            asks.push(Box::new(move |api| people(&api, query)));
        }
        if has("chat") {
            let (query, clock) = (typed.clone(), clock.clone());
            asks.push(Box::new(move |api| messages(&api, query, &clock)));
        }
        if has("files") || has("drive") {
            let (query, clock) = (typed.clone(), clock.clone());
            asks.push(Box::new(move |api| files(&api, query, &clock)));
        }
        if has("mail") {
            asks.push(Box::new(move |api| mails(&api, typed, &clock)));
        }
        let turn = self.turn;
        self.asking = asks.len();
        self.there = asks.iter().map(|_| None).collect();
        for (part, ask) in asks.into_iter().enumerate() {
            cx.work(ask, move |this, found, _| {
                if this.turn == turn {
                    this.asking -= 1;
                    this.there[part] = Some(found);
                }
            });
        }
    }

    fn found(&self) -> impl Iterator<Item = &Found> {
        let there = self.there.iter().map_while(Option::as_ref);
        self.here.iter().chain(there.flatten())
    }

    fn walk(&mut self, by: isize, cx: &mut Context<Self>) {
        let count = self.found().count();
        if count > 0 {
            self.chosen = self.chosen.saturating_add_signed(by).min(count - 1);
            self.scroll.scroll_to_item(self.chosen);
            cx.notify();
        }
    }

    /// The keys, and the way to all that the workspace holds with these words.
    fn foot(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let paint = cx.paint();
        let typed = self.input.read(cx).value().trim().to_owned();
        let key = |sign: &'static str, does: &str| {
            row()
                .gap(px(5.))
                .child(
                    row()
                        .justify_center()
                        .min_w(px(20.))
                        .h(px(18.))
                        .px(px(4.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(paint.outline_variant)
                        .bg(paint.surface)
                        .child(sign),
                )
                .child(cx.text(does))
        };
        // The search with answers is the assistant's, for who has it.
        let all = Workspace::of(cx).has("knowledge") && !typed.is_empty();
        let all = all.then(|| {
            small_button("everything")
                .ghost()
                .text_color(paint.primary)
                .icon(glyph("search"))
                .label(cx.text("shell.find.everything"))
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    open(
                        Route::of(["copilot", "search"]).with("q", &typed),
                        window,
                        cx,
                    );
                })
        });
        row()
            .h(px(40.))
            .flex_none()
            .px(px(16.))
            .gap(px(14.))
            .border_t_1()
            .border_color(paint.outline_variant)
            .bg(paint.content)
            .rounded_b(px(9.))
            .text_size(px(12.))
            .text_color(paint.on_surface_variant)
            .child(key("\u{2191}\u{2193}", "shell.find.move"))
            .child(key("\u{21b5}", "shell.find.open"))
            .child(key("esc", "shell.find.close"))
            .child(div().flex_1())
            .children(all.map(|all| div().relative().child(all.named("find everything"))))
    }

    fn choose(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(act) = self.found().nth(at).map(|found| found.act.clone()) else {
            return;
        };
        window.close_dialog(cx);
        match act {
            Act::Go(route) => open(route, window, cx),
            Act::Look(look) => {
                look.keep(&Workspace::of(cx).store);
                look.apply(cx);
            }
        }
    }
}

fn people(api: &Api, query: String) -> Vec<Found> {
    let input = contacts::AddressbookSearchInput {
        query: Some(query),
        limit: Some(EACH as i64),
        ..Default::default()
    };
    let Ok(answer) = api.call::<contacts::AddressbookSearch>(&input) else {
        return vec![];
    };
    let found = answer.results.into_iter().map(|person| Found {
        group: "shell.find.people",
        act: Act::Go(Route::of(["contacts", "person", person.id.as_str()])),
        title: person.name.into(),
        lead: person.title.or(person.email).unwrap_or_default().into(),
        face: Face::Person(person.id, person.picture),
    });
    found.collect()
}

/// What a conversation is called: its name, or the people in it.
fn name_of(conversation: &ows_api::chat::conversation_list::Conversation) -> String {
    match &conversation.name {
        Some(name) if !name.is_empty() => name.clone(),
        _ => {
            let names = conversation.people.iter().flatten();
            let names: Vec<_> = names.map(|person| person.name.as_str()).collect();
            names.join(", ")
        }
    }
}

fn messages(api: &Api, query: String, clock: &ows_ui::when::Clock) -> Vec<Found> {
    use ows_api::chat;
    let conversations: Vec<_> = api
        .call::<chat::ConversationList>(&chat::ConversationListInput::default())
        .unwrap_or_default()
        .into_iter()
        .filter_map(ows_api::OrId::whole)
        .collect();
    let lower = query.to_lowercase();
    let named = conversations
        .iter()
        .filter(|conversation| name_of(conversation).to_lowercase().contains(&lower))
        .take(EACH)
        .map(|conversation| Found {
            group: "shell.find.messages",
            title: name_of(conversation).into(),
            lead: one_line(&conversation.description.clone().unwrap_or_default()).into(),
            face: Face::Icon("tag", "chat"),
            act: Act::Go(Route::of(["chat", "c", conversation.id.as_str()])),
        });
    let mut found: Vec<Found> = named.collect();
    let input = chat::MessageSearchInput {
        query: Some(query),
        limit: Some(EACH as i64),
        ..Default::default()
    };
    if let Ok(answer) = api.call::<chat::MessageSearch>(&input) {
        found.extend(answer.results.into_iter().map(|message| {
            let place = conversations
                .iter()
                .find(|conversation| conversation.id == message.conversation)
                .map(name_of)
                .unwrap_or_default();
            Found {
                group: "shell.find.messages",
                title: one_line(&message.text).into(),
                lead: format!(
                    "{} · {place} · {}",
                    message.sender.name,
                    clock.short(message.sent_at)
                )
                .into(),
                face: Face::Person(message.sender.id, message.sender.picture),
                act: Act::Go(Route::of([
                    "chat",
                    "c",
                    message.conversation.as_str(),
                    "m",
                    message.id.as_str(),
                ])),
            }
        }));
    }
    found
}

fn files(api: &Api, query: String, clock: &ows_ui::when::Clock) -> Vec<Found> {
    let input = drive::FileSearchInput {
        q: Some(query),
        limit: Some(EACH as i64),
        ..Default::default()
    };
    let Ok(answer) = api.call::<drive::FileSearch>(&input) else {
        return vec![];
    };
    let found = answer.files.into_iter().map(|file| Found {
        group: "shell.find.files",
        lead: clock.long(file.modified_at as i64).into(),
        face: Face::File(file.kind.clone(), file.name.clone()),
        act: Act::Go(Route::of(["file", file.id.as_str()])),
        title: file.name.into(),
    });
    found.collect()
}

fn mails(api: &Api, query: String, clock: &ows_ui::when::Clock) -> Vec<Found> {
    let mailboxes = api
        .call::<mail::MailboxList>(&Default::default())
        .map(|answer| answer.mailboxes)
        .unwrap_or_default();
    let mut found = vec![];
    for mailbox in mailboxes {
        let input = mail::MessageSearchInput {
            mailbox: mailbox.address.clone(),
            text: Some(query.clone()),
            limit: Some(EACH as i64),
            ..Default::default()
        };
        let Ok(answer) = api.call::<mail::MessageSearch>(&input) else {
            continue;
        };
        found.extend(answer.messages.into_iter().map(|message| Found {
            group: "shell.find.mail",
            title: message.subject.into(),
            lead: format!("{} · {}", message.from, clock.short(message.received_at)).into(),
            face: Face::Icon("mail", "mail"),
            act: Act::Go(Route::of(["mail", "m", message.id.as_str()])),
        }));
    }
    found.truncate(EACH);
    found
}

/// A title with what was typed set off in it.
fn lit(title: &SharedString, typed: &str, cx: &App) -> Cut {
    let ink = cx.paint().primary;
    // Letters may change their length when they are made small, and then the place is another one.
    let lower = title.to_lowercase();
    let at = (lower.len() == title.len() && !typed.is_empty())
        .then(|| lower.find(typed))
        .flatten()
        .map(|at| at..at + typed.len())
        .filter(|at| title.is_char_boundary(at.start) && title.is_char_boundary(at.end));
    cut::cut_lit(title, at, |found| found.ink(ink).weight(FontWeight::BOLD))
}

impl Render for Search {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let typed = self.input.read(cx).value().trim().to_lowercase();
        let mut group = "";
        let mut rows = vec![];
        for (at, found) in self
            .found()
            .cloned()
            .collect::<Vec<_>>()
            .into_iter()
            .enumerate()
        {
            let head = (found.group != group).then(|| {
                quiet(cx.text(found.group), cx)
                    .font_weight(FontWeight::MEDIUM)
                    .px(px(16.))
                    .pt(px(12.))
                    .pb(px(4.))
            });
            group = found.group;
            let face = match &found.face {
                Face::App(app) => pieces::app_tile(app, 28., cx).into_any_element(),
                Face::Icon(icon, app) => {
                    pieces::soft_tile(icon, pieces::app_color(app), 28., cx).into_any_element()
                }
                Face::Person(id, picture) => {
                    face(id, found.title.clone(), picture.clone(), 28., cx)
                        .square()
                        .into_any_element()
                }
                Face::File(kind, name) => row()
                    .flex_none()
                    .size(px(28.))
                    .justify_center()
                    .child(ows_ui::kind::mark(ows_ui::kind::of(kind, name), 22., cx))
                    .into_any_element(),
            };
            let chosen = self.chosen == at;
            rows.push(
                column().children(head).child(
                    row()
                        .id(ElementId::Integer(at as u64))
                        .role(Role::ListBoxOption)
                        .aria_label(found.title.clone())
                        .aria_selected(chosen)
                        .relative()
                        .mx(px(8.))
                        .px(px(8.))
                        .py(px(5.))
                        .gap(px(10.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .when(chosen, |row| row.bg(paint.state_hover))
                        .child(face)
                        .child(
                            column()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().child(lit(&found.title, &typed, cx)))
                                .when(!found.lead.is_empty(), |text| {
                                    text.child(quiet(found.lead.clone(), cx).truncate())
                                }),
                        )
                        .when(chosen, |row| {
                            let enter = symbol("subdirectory_arrow_right").size(px(16.));
                            row.child(enter.text_color(paint.on_surface_variant))
                        })
                        .named(format!("found {}", found.title))
                        .on_mouse_move(cx.listener(move |this, _, _, cx| {
                            if this.chosen != at {
                                this.chosen = at;
                                cx.notify();
                            }
                        }))
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.choose(at, window, cx)),
                        ),
                ),
            );
        }
        let nothing = rows.is_empty() && self.asking == 0;
        column()
            .key_context(CONTEXT)
            .on_action(cx.listener(|this, _: &Up, _, cx| this.walk(-1, cx)))
            .on_action(cx.listener(|this, _: &Down, _, cx| this.walk(1, cx)))
            .text_color(paint.on_surface)
            .child(
                row()
                    .h(px(44.))
                    .px(px(16.))
                    .gap(px(10.))
                    .border_b_1()
                    .border_color(paint.outline_variant)
                    // Over the pictures and the titles of what is found.
                    .child(
                        row()
                            .flex_none()
                            .size(px(28.))
                            .justify_center()
                            .child(symbol("search").size(px(20.))),
                    )
                    .child(
                        div().flex_1().ml(px(-12.)).child(
                            Input::new(&self.input)
                                .appearance(false)
                                .cleanable(true)
                                .aria_label(cx.text("shell.find")),
                        ),
                    )
                    .when(self.asking > 0, |bar| bar.child(Spinner::new())),
            )
            .child(
                column()
                    .id("results")
                    .role(Role::ListBox)
                    .max_h((window.viewport_size().height - px(160.)).min(px(560.)))
                    .pb(px(8.))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(rows)
                    .when(nothing, |list| {
                        list.child(
                            quiet(cx.text("shell.find.none"), cx)
                                .p(px(24.))
                                .text_center()
                                .named("nothing found"),
                        )
                    }),
            )
            .child(self.foot(cx))
            .named("search-all")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_found_as_one_line() {
        let message = "*Decided:*\n1. freeze at 18:00\n\n2. ship `3.0`";
        assert_eq!(one_line(message), "Decided: 1. freeze at 18:00 2. ship 3.0");
    }
}
