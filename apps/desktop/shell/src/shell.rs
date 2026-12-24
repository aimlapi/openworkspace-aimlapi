//! The frame: the bar with search, the state of the connection and notifications; the rail of apps; and the page of
//! the app that is open. A page is made when its app is first opened and kept until the person leaves the workspace.

use crate::{
    account::account_button,
    computer::restart_button,
    notices::Notices,
    search::Search,
    settings::Settings,
    updates::{State, Updates},
};
use gpui::{
    AnyElement, AnyView, App, Bounds, ClickEvent, Context, DragMoveEvent, EmptyView, Entity,
    EventEmitter, FocusHandle, FontWeight, Pixels, Role, SharedString, Stateful, Subscription,
    Window, actions, canvas, div, prelude::*, px,
};
use gpui_component::{
    ActiveTheme, Disableable, TitleBar, popover::Popover, scroll::ScrollableElement,
    tooltip::Tooltip,
};
use ows_api::{
    Capability,
    admin::{RoleAssignmentList, RoleAssignmentListInput},
    localization::PreferencesGet,
    organization::{AdminscopeList, AdminscopeListInput},
    workspace::ModuleList,
};
use ows_client::{Api, CallError, Store};
use ows_ui::{
    Entry, Look, Named, News, Paints, Route, Words, Workspace,
    beside::{self, Asked, Beside},
    offer::{Offer, asking},
    palette::PALETTES,
    parts::{
        Pressed, bar_button, brand, card, column, count, heading, lifted, main_head, row, symbol,
    },
    pieces,
    quiet::Quiet,
    texts::Language,
    when::Clock,
    workspace::{Here, Me, Opened, open_in_browser, overs, speak},
};
use std::{cell::Cell, collections::HashMap, rc::Rc};

actions!(shell, [Find, OpenSettings, Back, Forward, CloseBeside]);
const CONTEXT: &str = "Shell";
const BESIDE: &str = "Beside";

/// The keys of the shell, for the client's start.
pub fn keys(cx: &mut App) {
    cx.bind_keys([
        gpui::KeyBinding::new(ows_ui::main_key!("k"), Find, Some(CONTEXT)),
        gpui::KeyBinding::new(ows_ui::main_key!(","), OpenSettings, Some(CONTEXT)),
        gpui::KeyBinding::new(ows_ui::main_key!("["), Back, Some(CONTEXT)),
        gpui::KeyBinding::new(ows_ui::main_key!("]"), Forward, Some(CONTEXT)),
        gpui::KeyBinding::new("escape", CloseBeside, Some(BESIDE)),
    ]);
}

/// What the workspace says before the shell opens. It is read off the main thread, and kept, so that the client
/// starts without a network too.
pub struct Begin {
    me: Me,
    portraits: bool,
    modules: Vec<ows_api::workspace::module_list::Module>,
    preferences: ows_api::localization::PreferencesGetOutput,
    /// Whether the apps that are only for some are for this person.
    offers: HashMap<&'static str, Offer>,
    /// Whether they were given a part of the administration, a department or a role, without being an administrator.
    delegated: bool,
}

/// Whether the person was given any part of the administration. What it is, Admin asks itself. Without an answer
/// Admin is not offered, as it is in the browser.
fn is_delegated(api: &Api) -> bool {
    let mine = Some(true);
    let scopes = api.call::<AdminscopeList>(&AdminscopeListInput {
        mine,
        ..Default::default()
    });
    let roles = || {
        api.call::<RoleAssignmentList>(&RoleAssignmentListInput {
            mine,
            ..Default::default()
        })
    };
    scopes.is_ok_and(|given| !given.scopes.is_empty())
        || roles().is_ok_and(|given| !given.assignments.is_empty())
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Session {
    principal: Me,
    default_avatar_style: Option<String>,
}

impl Begin {
    /// Asks the workspace, and takes what was kept from the last time where it cannot be reached.
    pub fn read(api: &Api, store: &Store) -> Result<Self, CallError> {
        let address = api.address().to_string();
        let kept = |name: &str, answer: Result<serde_json::Value, CallError>| match answer {
            Ok(value) => {
                store.keep(&address, name, &value);
                Ok(value)
            }
            Err(CallError::Offline) => store.answer(&address, name).ok_or(CallError::Offline),
            Err(error) => Err(error),
        };
        fn read<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> Result<T, CallError> {
            serde_json::from_value(value).map_err(|error| CallError::Unreadable(error.to_string()))
        }
        let call = |id: &str| api.call_value(id, &serde_json::json!({}));
        let here: Session = read(kept("session", api.get("/workspace-api/session"))?)?;
        // A refusal says no more than that the app is not for the person.
        let offers = asking()
            .into_iter()
            .map(|one| {
                let answer = kept(one.capability, call(one.capability));
                (one.app, answer.map(one.read).unwrap_or_default())
            })
            .collect();
        let me = here.principal;
        let role = me.workspace.as_ref().map(|here| here.role.as_str());
        Ok(Self {
            delegated: !me.administers() && role != Some("guest") && is_delegated(api),
            me,
            portraits: here.default_avatar_style.as_deref() != Some("initials"),
            modules: read(kept("modules", call(ModuleList::ID))?)?,
            preferences: read(kept("preferences", call(PreferencesGet::ID))?)?,
            offers,
        })
    }

    /// The language the person chose in the workspace, or none where they chose none.
    pub fn language(&self) -> Option<Language> {
        let chosen = self.preferences.preferences.ui_locale.own.as_ref()?;
        Some(Language::of([chosen.clone()]))
    }

    #[cfg(feature = "testing")]
    pub(crate) fn forget_language(&mut self) {
        self.preferences.preferences.ui_locale.own = None;
    }

    fn clock(&self, language: Language) -> Clock {
        let mut clock = Clock::new(language);
        let context = &self.preferences.context;
        if !self.preferences.preferences.follow_device.value {
            clock.place(&context.time_zone);
        }
        if self.preferences.preferences.format_locale.own.is_some() {
            clock.twelve_hours = matches!(context.hour_cycle.as_str(), "h11" | "h12");
        }
        clock.begin_week(context.first_day_of_week);
        clock
    }
}

/// The person left the workspace, or their session ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    SignedOut,
    /// They asked to.
    SignOut,
}

#[derive(Clone, PartialEq, Eq)]
enum At {
    App(usize),
    All,
    Settings,
}

pub struct Shell {
    entries: Rc<Vec<Entry>>,
    pages: HashMap<usize, Box<dyn Opened>>,
    at: At,
    /// The address each app was last opened with.
    places: HashMap<usize, Route>,
    /// Where the person was, and where in that they are.
    trail: Vec<(At, Option<Route>)>,
    step: usize,
    /// Whether a page is being told its address now.
    telling: Rc<Cell<bool>>,
    search: Entity<Search>,
    /// Where the bar's field stands: the search opens in its place.
    field: Rc<Cell<Bounds<Pixels>>>,
    notices: Entity<Notices>,
    settings: Entity<Settings>,
    updates: Entity<Updates>,
    notices_open: bool,
    /// The panels that stand beside an app, those of them that were opened, and how wide one is.
    besides: Vec<Beside>,
    panels: HashMap<&'static str, Box<dyn Opened>>,
    beside: Option<&'static str>,
    /// What is clicked in the panel has its keys, also where no field is: Escape closes it.
    beside_focus: FocusHandle,
    width: Pixels,
    /// What stands under every app, such as a call that goes on.
    over: Vec<AnyView>,
    /// What has the focus where nothing else has it: without one, no key of the client is heard.
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}
impl EventEmitter<Ended> for Shell {}

impl Shell {
    /// Opens the workspace for whoever `begin` says is signed in.
    pub fn new(
        api: Api,
        store: Store,
        begin: Begin,
        entries: Vec<Entry>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let language = begin.language().unwrap_or_else(|| cx.language());
        speak(language, cx);
        let clock = begin.clock(language);
        let modules = begin
            .modules
            .iter()
            .filter(|module| module.on != Some(false));
        let modules = modules.map(|module| module.id.clone()).collect();
        let (shell, own) = (cx.weak_entity(), window.window_handle());
        let telling = Rc::new(Cell::new(false));
        let told = telling.clone();
        Workspace::begin(
            Here {
                api,
                store,
                me: begin.me,
                clock,
                modules,
                portraits: begin.portraits,
            },
            move |route, window, cx| {
                let shell = shell.clone();
                let leads_on = told.get();
                let go = move |window: &mut Window, cx: &mut App| {
                    let _ = shell.update(cx, |shell, cx| {
                        if leads_on {
                            shell.forget(&route);
                        }
                        shell.go(route, window, cx);
                    });
                };
                // An app may open a place from inside its own update.
                if window.window_handle() == own {
                    return window.defer(cx, go);
                }
                // A window of its own, such as that of a call, leads to a place in this one.
                cx.defer(move |cx| {
                    let _ = own.update(cx, |_, window, cx| {
                        window.activate_window();
                        go(window, cx);
                    });
                });
            },
            cx,
        );
        let workspace = Workspace::of(cx);
        let administers = workspace.me.administers() || begin.delegated;
        let entries: Rc<Vec<Entry>> = Rc::new(
            entries
                .into_iter()
                .filter(|entry| {
                    (entry.module.is_empty() || workspace.has(entry.module))
                        && (administers || !entry.admins)
                        && begin.offers.get(entry.id).is_none_or(|offer| offer.there)
                })
                .collect(),
        );
        let hub = Workspace::hub(cx);
        let search = cx.new(|cx| Search::new(entries.clone(), window, cx));
        let has_cards = entries
            .iter()
            .any(|entry| entry.routes.contains(&"notifications"));
        let notices = cx.new(|cx| Notices::new(has_cards, window, cx));
        let settings = cx.new(|cx| Settings::new(begin.preferences, window, cx));
        let updates = Updates::of(cx);
        let quiet = Quiet::of(cx);
        let _subscriptions = vec![
            cx.observe(&updates, |_, _, cx| cx.notify()),
            cx.subscribe(&hub, |_, _, news: &News, cx| match news {
                News::SignedOut => cx.emit(Ended::SignedOut),
                News::Online(_) => cx.notify(),
                _ => {}
            }),
            cx.subscribe(&settings, |_, _, ended: &Ended, cx| cx.emit(*ended)),
            cx.observe(&notices, |_, _, cx| cx.notify()),
            cx.observe(&quiet, |_, _, cx| cx.notify()),
            cx.observe_in(&Workspace::now(cx), window, |this, now, window, cx| {
                let open = now.read(cx).beside;
                this.put_beside(open, window, cx);
            }),
            cx.subscribe_in(
                &Workspace::now(cx),
                window,
                |this, now, asked: &Asked, window, cx| {
                    let open = now.read(cx).beside;
                    this.put_beside(open, window, cx);
                    if let Some(panel) = open.and_then(|open| this.panels.get(open)) {
                        panel.go(&asked.0, window, cx);
                    }
                },
            ),
            // The field that had it is gone with its page, and the page that came has none.
            cx.on_focus_lost(window, |this, window, cx| this.focus.focus(window, cx)),
        ];
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut this = Self {
            entries,
            pages: HashMap::new(),
            at: At::All,
            places: HashMap::new(),
            trail: vec![],
            step: 0,
            telling,
            search,
            field: Rc::default(),
            notices,
            settings,
            updates,
            notices_open: false,
            besides: beside::all(cx),
            panels: HashMap::new(),
            beside: None,
            beside_focus: cx.focus_handle(),
            width: beside::kept(cx),
            over: vec![],
            focus,
            _subscriptions,
        };
        this.over = overs().into_iter().map(|make| make(window, cx)).collect();
        let starts = |entry: &Entry| begin.offers.get(entry.id).is_some_and(|offer| offer.first);
        let first = this.entries.iter().position(starts);
        match first.or_else(|| this.entries.iter().position(|entry| entry.pinned)) {
            Some(first) => this.open(At::App(first), None, window, cx),
            None => this.open(At::All, None, window, cx),
        }
        this
    }

    /// Goes to a place of the workspace. One the client has no app for opens in the browser, where the person is
    /// signed in too.
    pub fn go(&mut self, route: Route, window: &mut Window, cx: &mut Context<Self>) {
        let first = route.part(0).unwrap_or_default().to_owned();
        if first == "settings" {
            if let Some(part) = route.part(1) {
                self.settings
                    .update(cx, |settings, cx| settings.show(part, window, cx));
            }
            return self.open(At::Settings, None, window, cx);
        }
        let entry = self
            .entries
            .iter()
            .position(|entry| entry.routes.contains(&first.as_str()));
        match entry {
            Some(entry) => self.open(At::App(entry), Some(route), window, cx),
            None => {
                // The list of notices would otherwise stay over the window that the person leaves for the browser.
                self.notices_open = false;
                open_in_browser(&route, cx);
                cx.notify();
            }
        }
    }

    /// A page that was told its address leads on to `route`, since what was there has moved. The address is left out of
    /// where the person was: going back to it would lead on once more, and they would never get past it.
    fn forget(&mut self, route: &Route) {
        let first = route.part(0).unwrap_or_default();
        if (self.entries.iter()).any(|entry| entry.routes.contains(&first)) {
            self.trail.truncate(self.step);
        }
    }

    fn open(&mut self, at: At, route: Option<Route>, window: &mut Window, cx: &mut Context<Self>) {
        self.trail.truncate(self.step + 1);
        if self.trail.last() != Some(&(at.clone(), route.clone())) {
            self.trail.push((at.clone(), route.clone()));
        }
        self.step = self.trail.len() - 1;
        self.show(at, route, window, cx);
    }

    fn show(&mut self, at: At, route: Option<Route>, window: &mut Window, cx: &mut Context<Self>) {
        if let At::App(before) = self.at
            && self.at != at
        {
            if let Some(page) = self.pages.get(&before) {
                page.shown(false, window, cx);
            }
            if let Some(left) = self.places.get(&before) {
                Workspace::leave(left.clone(), cx);
            }
        }
        self.at = at;
        self.notices_open = false;
        if let At::App(entry) = self.at {
            let page = self.entries[entry].page;
            let new = !self.pages.contains_key(&entry);
            let page = self.pages.entry(entry).or_insert_with(|| page(window, cx));
            if new || route.is_some() {
                let route = route.unwrap_or_else(|| Route::of([self.entries[entry].routes[0]]));
                self.telling.set(true);
                page.go(&route, window, cx);
                self.telling.set(false);
                self.places.insert(entry, route);
            }
            page.shown(true, window, cx);
        }
        let place = match self.at {
            At::App(entry) => self.places.get(&entry).cloned(),
            At::All | At::Settings => None,
        };
        // The panel's own app shows the same, and more of it.
        if place.as_ref().and_then(|place| place.part(0)) == self.beside && self.beside.is_some() {
            Workspace::now(cx).update(cx, |now, cx| {
                now.beside = None;
                cx.notify();
            });
        }
        Workspace::arrive(place, cx);
        cx.notify();
    }

    /// Opens a panel beside the app that is open, or closes the one that stands there.
    fn put_beside(
        &mut self,
        open: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.beside == open {
            return;
        }
        let before = std::mem::replace(&mut self.beside, open);
        if let Some(panel) = before.and_then(|id| self.panels.get(id)) {
            panel.shown(false, window, cx);
            // Where the focus was is gone with it.
            self.focus.focus(window, cx);
        }
        let brought = self.besides.iter().find(|one| Some(one.id) == open);
        if let Some(Beside { id, page, .. }) = brought.copied() {
            let new = !self.panels.contains_key(id);
            let panel = self.panels.entry(id).or_insert_with(|| page(window, cx));
            if new {
                panel.go(&Route::of([id]), window, cx);
            }
            self.beside_focus.focus(window, cx);
            panel.shown(true, window, cx);
        }
        cx.notify();
    }

    fn walk(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(step) = self.step.checked_add_signed(by) else {
            return;
        };
        if let Some((at, route)) = self.trail.get(step).cloned() {
            self.step = step;
            self.show(at, route, window, cx);
        }
    }

    fn find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        Search::open(&self.search, self.field.get(), window, cx);
    }

    fn bar(&self, room: Pixels, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let online = Workspace::hub(cx).read(cx).online;
        let unread = self.notices.read(cx).unread;
        let shell = cx.entity();
        let notices = self.notices.clone();
        let on = paint.on_chrome;
        let step = |id: &'static str, icon: &str, label: SharedString, by: isize, ends: bool| {
            let go = cx.listener(move |this, _: &ClickEvent, window, cx| this.walk(by, window, cx));
            let button = bar_button(id, icon, label, cx).disabled(ends).on_click(go);
            div().relative().child(button).named(id)
        };
        let back = step(
            "back",
            "arrow_back",
            cx.text("shell.back"),
            -1,
            self.step == 0,
        );
        let ends = self.step + 1 >= self.trail.len();
        let forward = step(
            "forward",
            "arrow_forward",
            cx.text("shell.forward"),
            1,
            ends,
        );
        let field = self.field.clone();
        TitleBar::new()
            .h(px(BAR))
            .bg(paint.chrome)
            .border_color(paint.chrome)
            .text_color(on)
            .child(
                row()
                    .flex_1()
                    .justify_end()
                    .gap(px(4.))
                    .pr(px(8.))
                    .child(back)
                    .child(forward),
            )
            .child(
                row()
                    .id("find")
                    .role(Role::Search)
                    .aria_label(cx.text("shell.find"))
                    .relative()
                    .flex_none()
                    // What stands on both sides of it needs its place: the window's own buttons, and the bell.
                    .w((room - px(360.)).max(px(220.)).min(px(643.)))
                    .h(px(28.))
                    .px(px(8.))
                    .gap(px(6.))
                    .rounded(px(6.))
                    .border_1()
                    .border_color(on.opacity(0.16))
                    .cursor_pointer()
                    .bg(on.opacity(0.18))
                    .hover(|field| field.bg(on.opacity(0.24)))
                    .text_size(px(13.))
                    .child(
                        canvas(move |bounds, _, _| field.set(bounds), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .child(symbol("search").size(px(16.)))
                    .child(div().flex_1().child(cx.text("shell.find")))
                    .child(div().opacity(0.72).text_size(px(12.)).child(FIND))
                    .named("find")
                    .on_click(cx.listener(|this, _, window, cx| this.find(window, cx))),
            )
            .child(
                row()
                    .flex_1()
                    .justify_end()
                    .gap(px(8.))
                    .pl(px(8.))
                    // Room for the count, which stands out over the bell's right side.
                    .pr(px(16.))
                    // A newer client is there: one click, whenever it suits the person.
                    .children(
                        matches!(self.updates.read(cx).state, State::Ready { .. })
                            .then(|| div().relative().child(restart_button(&self.updates, cx))),
                    )
                    .child(self.connection(online, cx))
                    .children(self.beside_buttons(cx))
                    .child(
                        div()
                            .relative()
                            .child(
                                Popover::new("notices")
                                    .anchor(gpui::Anchor::TopRight)
                                    .open(self.notices_open)
                                    .p_0()
                                    .on_open_change(move |open, _, cx| {
                                        shell.update(cx, |shell, cx| {
                                            shell.notices_open = *open;
                                            if *open {
                                                shell
                                                    .notices
                                                    .update(cx, |notices, cx| notices.read(cx));
                                            }
                                            cx.notify();
                                        });
                                    })
                                    .trigger(
                                        bar_button(
                                            "bell",
                                            "notifications",
                                            cx.text("shell.notices"),
                                            cx,
                                        )
                                        .named("bell"),
                                    )
                                    .content(move |_, _, _| notices.clone()),
                            )
                            // Beside the bell's shoulder, and never over the bell itself.
                            .children(
                                self.badge(unread, cx)
                                    .map(|count| count.absolute().top(px(-4.)).left(px(15.))),
                            ),
                    ),
            )
    }

    /// The buttons of the panels. The one whose app is open needs none.
    fn beside_buttons(&self, cx: &mut Context<Self>) -> Vec<gpui::Div> {
        let on = cx.paint().on_chrome;
        let at = match self.at {
            At::App(entry) => self.entries[entry].id,
            At::All | At::Settings => "",
        };
        let there = self.besides.clone().into_iter();
        there
            .filter(|one| one.id != at)
            .map(|one| {
                let open = self.beside == Some(one.id);
                let name = self.panels.get(one.id).and_then(|panel| panel.title(cx));
                let name = name.unwrap_or_else(|| cx.text(one.name));
                let turn = move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    Workspace::now(cx).update(cx, |now, cx| {
                        now.beside = (!open).then_some(one.id);
                        cx.notify();
                    });
                };
                div()
                    .relative()
                    .rounded(px(6.))
                    .when(open, |button| button.bg(on.opacity(0.2)))
                    .child(bar_button(one.id, one.icon, name, cx).on_click(turn))
                    .named(format!("beside {}", one.id))
            })
            .collect()
    }

    /// Whether the workspace can be reached. It is worth a word only while it cannot.
    fn connection(&self, online: bool, cx: &App) -> impl IntoElement + use<> {
        let paint = cx.paint();
        let say = cx.text(if online {
            "shell.connected"
        } else {
            "shell.offline"
        });
        row()
            .id("state")
            .role(Role::Status)
            .aria_label(say.clone())
            .relative()
            .map(|state| {
                if online {
                    return state.size(px(2.)).named("online");
                }
                state
                    .h(px(24.))
                    .gap(px(6.))
                    .px(px(8.))
                    .rounded(px(6.))
                    .bg(paint.warning_container)
                    .text_color(paint.on_warning_container)
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(symbol("cloud_off").size(px(16.)))
                    .child(say)
                    .named("offline")
            })
    }

    /// How many wait, on the frame: a rim of the frame's color sets it off from the icon under it.
    fn badge(&self, waiting: usize, cx: &App) -> Option<gpui::Div> {
        let rim = cx.paint().chrome;
        let badge = count(waiting, cx)?;
        Some(div().p(px(2.)).rounded_full().bg(rim).child(badge))
    }

    fn mark(
        &self,
        at: At,
        id: &'static str,
        icon: &str,
        label: SharedString,
        waiting: usize,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let paint = cx.paint();
        let open = self.at == at;
        let icon = if open {
            format!("{icon}-fill")
        } else {
            icon.to_owned()
        };
        column()
            .id(id)
            .role(Role::Button)
            .aria_label(label.clone())
            .relative()
            .flex_none()
            .w(px(62.))
            .py(px(1.))
            .gap(px(2.))
            .items_center()
            .rounded(px(8.))
            .pressed(paint.on_chrome)
            .group(id)
            .text_color(paint.on_chrome.opacity(if open { 1. } else { 0.86 }))
            .hover(|mark| mark.text_color(paint.on_chrome))
            .child(
                self.tile(id, open, cx)
                    .child(symbol(&icon).size(px(20.)))
                    .children(
                        self.badge(waiting, cx)
                            .map(|count| count.absolute().top(px(-6.)).left(px(20.))),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .text_center()
                    .truncate()
                    .text_size(px(11.))
                    .line_height(px(16.))
                    .font_weight(if open {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .child(ows_ui::cut::cut(label)),
            )
            .named(format!("app {id}"))
            .on_click(
                cx.listener(move |this, _, window, cx| this.open(at.clone(), None, window, cx)),
            )
    }

    /// The ground of an icon on the rail. `group` is what lights it up when the pointer is over any of it.
    fn tile(&self, group: &'static str, open: bool, cx: &App) -> gpui::Div {
        let paint = cx.paint();
        row()
            .relative()
            .justify_center()
            .size(px(36.))
            .rounded(px(8.))
            .map(|tile| {
                if open {
                    tile.bg(paint.chrome_selected)
                        .text_color(paint.on_chrome_selected)
                } else {
                    tile.group_hover(group, |tile| tile.bg(paint.on_chrome.opacity(0.14)))
                }
            })
    }

    /// The workspace itself, at the head of the rail. It leads to where the client begins.
    fn badge_of_workspace(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = cx.paint().on_chrome;
        let name = Workspace::of(cx).me.workspace.as_ref();
        let name = SharedString::from(name.map(|here| here.name.clone()).unwrap_or_default());
        let first = self.entries.iter().position(|entry| entry.pinned);
        let first = first.map_or(At::All, At::App);
        row()
            .id("home")
            .role(Role::Button)
            .aria_label(name.clone())
            .relative()
            .flex_none()
            .justify_center()
            .size(px(36.))
            .rounded(px(8.))
            .bg(on.opacity(0.08))
            .pressed(on)
            .hover(|badge| badge.bg(on.opacity(0.14)))
            .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
            .child(brand(22.))
            .named("home")
            .on_click(
                cx.listener(move |this, _, window, cx| this.open(first.clone(), None, window, cx)),
            )
    }

    fn rail(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let entries = self.entries.clone();
        let marks: Vec<_> = entries
            .iter()
            .enumerate()
            .filter(|(at, entry)| entry.pinned || self.at == At::App(*at))
            .map(|(at, entry)| {
                let waiting = self.pages.get(&at).map_or(0, |page| page.waiting(cx));
                self.mark(
                    At::App(at),
                    entry.id,
                    entry.icon,
                    cx.text(entry.name),
                    waiting,
                    cx,
                )
            })
            .collect();
        let settles = self.at == At::Settings;
        let settings = cx.text("shell.settings");
        column()
            .w(px(RAIL))
            .flex_none()
            .h_full()
            .items_center()
            .gap(px(8.))
            .pt(px(4.))
            .pb(px(10.))
            .bg(paint.chrome)
            .text_color(paint.on_chrome)
            .child(self.badge_of_workspace(cx))
            .child(
                column()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .items_center()
                    .gap(px(6.))
                    .py(px(4.))
                    .overflow_y_scrollbar()
                    .children(marks)
                    .child(self.mark(At::All, "all", "apps", cx.text("shell.all"), 0, cx)),
            )
            .child(
                column()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .pt(px(10.))
                    .border_t_1()
                    .border_color(paint.on_chrome.opacity(0.14))
                    .child(
                        self.tile("settings", settles, cx)
                            .id("settings")
                            .group("settings")
                            .role(Role::Button)
                            .aria_label(settings.clone())
                            .pressed(paint.on_chrome)
                            .tooltip(move |window, cx| {
                                Tooltip::new(settings.clone()).build(window, cx)
                            })
                            .child(
                                symbol(if settles { "settings-fill" } else { "settings" })
                                    .size(px(20.)),
                            )
                            .named("app settings")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.open(At::Settings, None, window, cx)
                            })),
                    )
                    .child(account_button(&self.settings, cx)),
            )
    }

    /// Every app, by what one does with it.
    fn all(&self, room: Pixels, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        // As many columns as fit, and all of them as wide as the room gives.
        let columns = (f32::from(room - px(32.)) / 216.).floor().clamp(1., 6.) as u16;
        let group = |id: &str| {
            let place = GROUPS.iter().position(|(_, apps)| apps.contains(&id));
            place.unwrap_or(GROUPS.len() - 1)
        };
        let groups = GROUPS.iter().enumerate().map(|(place, (title, _))| {
            let apps = self.entries.iter().enumerate();
            let apps = apps.filter(|(_, entry)| group(entry.id) == place);
            let cards: Vec<_> = apps
                .map(|(at, entry)| {
                    let name = cx.text(entry.name);
                    let ink = pieces::app_color(entry.id);
                    card(cx)
                        .id(entry.id)
                        .flex_row()
                        .items_center()
                        .role(Role::Button)
                        .aria_label(name.clone())
                        .relative()
                        .min_w_0()
                        .h(px(56.))
                        .gap(px(12.))
                        .px(px(12.))
                        .pressed(paint.focus_ring)
                        .hover(|card| card.bg(paint.card_hover).shadow(lifted()))
                        .child(pieces::soft_tile(
                            &format!("{}-fill", entry.icon),
                            ink,
                            36.,
                            cx,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::MEDIUM)
                                .child(ows_ui::cut::cut(name)),
                        )
                        .named(format!("card {}", entry.id))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open(At::App(at), None, window, cx)
                        }))
                })
                .collect();
            (!cards.is_empty()).then(|| {
                column()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(13.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(paint.on_surface_variant)
                            .child(cx.text(title)),
                    )
                    .child(div().grid().grid_cols(columns).gap(px(12.)).children(cards))
            })
        });
        let groups: Vec<_> = groups.flatten().collect();
        column()
            .size_full()
            .bg(paint.content)
            .child(
                main_head(cx)
                    .bg(paint.surface)
                    .child(heading(cx.text("shell.all"))),
            )
            .child(
                div().flex_1().min_h_0().child(
                    div()
                        .size_full()
                        .overflow_y_scrollbar()
                        .child(column().p(px(16.)).gap(px(20.)).children(groups)),
                ),
            )
    }
}

/// How the launcher sorts the apps. One that stands in no group is in the last.
const GROUPS: [(&str, &[&str]); 5] = [
    (
        "shell.all.talk",
        &["chat", "mail", "meet", "calendar", "contacts", "groups"],
    ),
    (
        "shell.all.content",
        &["drive", "sync", "files", "forms", "sites", "company"],
    ),
    (
        "shell.all.work",
        &[
            "workbench",
            "tasks",
            "projects",
            "approvals",
            "flows",
            "notifications",
        ],
    ),
    (
        "shell.all.agents",
        &["copilot", "agent", "agents", "connect", "my-learning"],
    ),
    ("shell.all.manage", &["admin", "security"]),
];

impl Shell {
    /// The room under the bar, which hears how the panel in it is drawn wider.
    fn with_panel(&self, room: Pixels, cx: &mut Context<Self>) -> gpui::Div {
        div()
            .relative()
            .flex()
            .flex_1()
            .min_h_0()
            .on_drag_move(cx.listener(move |this, drag: &DragMoveEvent<Grip>, _, cx| {
                let wide = drag.bounds.right() - drag.event.position.x - px(RIM);
                this.width = beside::fitting(wide, room);
                cx.notify();
            }))
            .on_drop(cx.listener(|this, _: &Grip, _, cx| beside::keep(Some(this.width), cx)))
    }

    /// The panel that is open. It stands beside the page where there is room for both, and over it otherwise.
    fn panel(&self, room: Pixels, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let open = self.beside?;
        let view = self.panels.get(open)?.view();
        let width = beside::fitting(self.width, room);
        let primary = cx.paint().primary;
        let grip = div()
            .id("beside-grip")
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(-RIM - 2.))
            .w(px(8.))
            .cursor_col_resize()
            .hover(|grip| grip.bg(primary.opacity(0.6)))
            .on_drag(Grip, |_, _, _, cx| cx.new(|_| EmptyView))
            .on_click(cx.listener(|this, click: &ClickEvent, _, cx| {
                if click.click_count() == 2 {
                    beside::keep(None, cx);
                    this.width = beside::kept(cx);
                    cx.notify();
                }
            }))
            .named("beside-grip");
        let panel = div()
            .key_context(BESIDE)
            .track_focus(&self.beside_focus)
            .on_action(cx.listener(|_, _: &CloseBeside, window, cx| beside::close(window, cx)))
            .relative()
            .flex()
            .flex_none()
            .w(width)
            .h_full()
            .child(sheet(view.into_any_element(), cx))
            .child(grip);
        let covers = room - width < px(APP);
        Some(panel.when(covers, |panel| {
            panel
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .shadow(lifted())
        }))
    }
}

/// What is dragged to draw the panel wider.
struct Grip;

/// The page of an app: one sheet with round corners, in a rim of the frame's color. The renderer clips to rectangles
/// alone, so the rim lies over the page and its inner corners round it off.
fn sheet(page: AnyElement, cx: &App) -> impl IntoElement {
    let paint = cx.paint();
    div()
        .relative()
        .flex_1()
        .min_w_0()
        .h_full()
        .pr(px(RIM))
        .pb(px(RIM))
        .child(div().size_full().bg(paint.surface).child(page))
        .child(
            div()
                .absolute()
                .top(px(-RIM))
                .left(px(-RIM))
                .right_0()
                .bottom_0()
                .border(px(RIM))
                .border_color(paint.chrome)
                .rounded(px(RIM + 6.)),
        )
}

/// How high the bar is, how wide the rail, and the rim around the page of an app (`docs/ui/slack/shell.md`).
const BAR: f32 = 40.;
const RAIL: f32 = 70.;
const RIM: f32 = 4.;
/// The least an app can be used in beside a panel.
const APP: f32 = 560.;

const FIND: &str = if cfg!(target_os = "macos") {
    "\u{2318}K"
} else {
    "Ctrl K"
};

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let room = window.viewport_size().width - px(RAIL);
        let page: Option<AnyView> = match &self.at {
            At::App(entry) => self.pages.get(entry).map(|page| page.view()),
            At::Settings => Some(self.settings.clone().into()),
            At::All => None,
        };
        column()
            .key_context(CONTEXT)
            .on_action(cx.listener(|this, _: &Find, window, cx| this.find(window, cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| {
                this.open(At::Settings, None, window, cx)
            }))
            .on_action(cx.listener(|this, _: &Back, window, cx| this.walk(-1, window, cx)))
            .on_action(cx.listener(|this, _: &Forward, window, cx| this.walk(1, window, cx)))
            .size_full()
            .bg(paint.chrome)
            .text_color(paint.on_surface)
            .font_family(cx.theme().font_family.clone())
            .text_size(px(14.))
            .line_height(px(20.))
            // A place of its own, without a size: a click beside a field leaves the focus where it is.
            .child(div().absolute().track_focus(&self.focus))
            .child(self.bar(window.viewport_size().width, cx))
            .child(
                self.with_panel(room, cx)
                    .child(self.rail(cx))
                    .child(sheet(
                        match page {
                            Some(page) => page.into_any_element(),
                            None => {
                                let taken = match self.beside {
                                    Some(_) => beside::fitting(self.width, room),
                                    None => px(0.),
                                };
                                self.all(room - taken, cx).into_any_element()
                            }
                        },
                        cx,
                    ))
                    .children(self.panel(room, cx)),
            )
            .children(self.over.clone())
    }
}

/// The palettes, light and dark, with their names, for settings and commands.
pub fn palettes(cx: &App) -> Vec<(&'static str, SharedString)> {
    PALETTES
        .iter()
        .map(|palette| {
            let id = palette.id.replace('.', "-");
            (palette.id, cx.text(&format!("shell.palette.{id}")))
        })
        .collect()
}

/// How the client looks on this computer: a palette, and light, dark or as the system is.
#[derive(Clone, Debug, serde::Deserialize, serde::Serialize, PartialEq, Eq)]
pub struct Appearance {
    pub palette: String,
    /// None follows the system.
    pub dark: Option<bool>,
}
impl Appearance {
    const NAME: &str = "appearance";
    pub fn kept(store: &Store) -> Self {
        store.choice(Self::NAME).unwrap_or(Self {
            palette: PALETTES[0].id.to_owned(),
            dark: None,
        })
    }
    pub fn keep(&self, store: &Store) {
        store.choose(Self::NAME, self);
    }
    pub fn apply(&self, cx: &mut App) {
        let system = Look::of_system(cx.window_appearance()).dark;
        Look::new(&self.palette, self.dark.unwrap_or(system)).apply(cx);
    }
}
