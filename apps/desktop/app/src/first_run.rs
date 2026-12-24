//! The first window: which workspace, who the person is there, and what is connected. What it does is in
//! `apps/desktop/DESIGN.md`, "Finding a workspace" and "Handing the session over".

use futures_channel::oneshot;
use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FontWeight, Hsla, Render, Role,
    SharedString, Stateful, Styled, Subscription, Window, div, prelude::*, px,
};
use gpui_component::{
    button::{Button, ButtonVariants},
    input::{InputEvent, InputState},
    spinner::Spinner,
};
use ows_client::CallError;
use ows_client::{
    Address, AddressError, Client, Failure, Handover, Link, Refusal, Session, Vault,
    handover::{Answer, PATIENCE, Stop},
};
use ows_ui::{
    Named, Paints,
    parts::{self, column, glyph, row, symbol},
    pieces,
    texts::Language,
};
use std::{sync::Arc, thread};

/// What the window needs of the world outside it.
#[derive(Clone)]
pub struct Services {
    pub client: Client,
    pub vault: Arc<dyn Vault>,
    pub language: Language,
    /// The computer's name, for the page's question.
    pub device: String,
}

enum Step {
    Address,
    /// Asking the address, or exchanging a code.
    Waiting {
        text: &'static str,
    },
    /// The person is told that the address would not be encrypted.
    Plain(Address),
    Browser {
        address: Address,
        page: String,
    },
    /// A link asks. Nothing was sent to its address yet.
    Link(Link),
    Connected(Box<Connected>),
}

/// Someone is connected. It is also the event that opens the workspace.
#[derive(Clone)]
pub struct Connected {
    pub address: Address,
    /// None where the workspace has no accounts.
    pub session: Option<Session>,
    /// What the person has to know about it.
    pub notice: Option<&'static str>,
}
impl EventEmitter<Connected> for FirstRun {}

/// An error: a text, and the address it names where it names one.
struct Problem {
    text: &'static str,
    address: String,
    /// The address without encryption, where that may be why nothing answered.
    plain: Option<Address>,
}

pub struct FirstRun {
    services: Services,
    input: Entity<InputState>,
    step: Step,
    /// The workspace that stays open while a link asks to connect to another.
    before: Option<Box<Connected>>,
    problem: Option<Problem>,
    /// A link that came while the session of the last start is still looked at, which would be lost to it.
    early: Option<Link>,
    resuming: bool,
    /// Raised by whatever the person does. An answer to an earlier turn is dropped.
    turn: usize,
    stop: Option<Stop>,
    _subscriptions: Vec<Subscription>,
}

fn problem_of(failure: Failure, address: &Address) -> Problem {
    let plain =
        (address.is_private() && !address.is_this_computer()).then(|| address.unencrypted());
    let (text, address, plain) = match failure {
        Failure::Unreachable => ("error.unreachable", address.name(), plain),
        Failure::Untrusted => ("error.untrusted", address.name(), plain),
        Failure::NotAWorkspace => ("error.notAWorkspace", address.name(), None),
        Failure::Elsewhere(to) => ("error.elsewhere", to, None),
        Failure::WorkspaceTooOld => ("error.workspaceTooOld", address.name(), None),
        Failure::ClientTooOld => ("error.clientTooOld", address.name(), None),
        Failure::AnotherAccount => ("error.anotherAccount", address.name(), None),
        Failure::Refused(refusal) => {
            let text = match refusal {
                Refusal::Code | Refusal::Session => "error.code",
                Refusal::Off => "error.off",
                Refusal::Encryption => "error.encryption",
                Refusal::Address | Refusal::Other => "error.refused",
            };
            (text, address.name(), None)
        }
    };
    Problem {
        text,
        address,
        plain,
    }
}

/// A button the tests find by its id.
fn button(id: &'static str) -> Button {
    parts::button(id).debug_selector(|| id.to_owned()).named(id)
}

impl FirstRun {
    pub fn new(services: Services, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = services.language.text("address.placeholder");
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        input.update(cx, |input, cx| input.focus(window, cx));
        let entered =
            cx.subscribe_in(
                &input,
                window,
                |this, _, event: &InputEvent, _, cx| match event {
                    InputEvent::PressEnter { .. } => this.submit(cx),
                    InputEvent::Change if this.problem.take().is_some() => cx.notify(),
                    _ => {}
                },
            );
        let mut this = Self {
            services,
            input,
            step: Step::Address,
            before: None,
            problem: None,
            early: None,
            resuming: true,
            turn: 0,
            stop: None,
            _subscriptions: vec![entered],
        };
        this.resume(cx);
        this
    }

    /// Moves on to `step`. Whatever was waited for before no longer counts.
    fn go(&mut self, step: Step, cx: &mut Context<Self>) {
        self.turn += 1;
        if let Some(stop) = self.stop.take() {
            stop.stop();
        }
        self.problem = None;
        self.step = step;
        cx.notify();
    }

    fn fail(&mut self, problem: Problem, cx: &mut Context<Self>) {
        self.go(Step::Address, cx);
        self.problem = Some(problem);
    }

    /// Does blocking work off the main thread, and hands its answer on unless the person has moved on since.
    fn aside<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(Services) -> T + Send + 'static,
        then: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let (services, turn) = (self.services.clone(), self.turn);
        let done = cx.background_spawn(async move { work(services) });
        cx.spawn(async move |this, cx| {
            let answer = done.await;
            this.update(cx, |this, cx| {
                if this.turn == turn {
                    then(this, answer, cx);
                }
            })
        })
        .detach_and_log_err(cx);
    }

    /// The session kept from the last start, if there is one that still stands.
    fn resume(&mut self, cx: &mut Context<Self>) {
        self.go(Step::Waiting { text: "working" }, cx);
        self.aside(
            |services| {
                let session = services.vault.kept().ok().flatten()?;
                let stands = services.client.stands(&session);
                if stands == Ok(false) {
                    let _ = services.vault.forget();
                }
                Some((session, stands))
            },
            |this, kept, cx| {
                this.resuming = false;
                match kept {
                    None => this.go(Step::Address, cx),
                    Some((session, Ok(false))) => {
                        let problem = Problem {
                            text: "error.expired",
                            address: session.address().name(),
                            plain: None,
                        };
                        this.fail(problem, cx);
                    }
                    Some((session, stands)) => {
                        let notice = stands.is_err().then_some("connected.offline");
                        this.connected(session.address().clone(), Some(session), notice, cx);
                    }
                }
                if let Some(link) = this.early.take() {
                    this.open_link(link, cx);
                }
            },
            cx,
        );
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.step, Step::Address) {
            return;
        }
        let typed = self.input.read(cx).value();
        match Address::parse(&typed) {
            Ok(address) if address.is_private() => self.find(address, cx),
            Ok(address) => self.go(Step::Plain(address), cx),
            Err(error) => {
                let text = if error == AddressError::Empty {
                    "error.empty"
                } else {
                    "error.invalid"
                };
                self.fail(
                    Problem {
                        text,
                        address: String::new(),
                        plain: None,
                    },
                    cx,
                );
            }
        }
    }

    fn find(&mut self, address: Address, cx: &mut Context<Self>) {
        self.go(Step::Waiting { text: "searching" }, cx);
        let asked = address.clone();
        self.aside(
            move |services| services.client.find(&asked),
            move |this, found, cx| match found {
                Ok((address, found)) if found.sign_in => this.ask(address, cx),
                Ok((address, _)) => this.connected(address, None, None, cx),
                Err(failure) => this.fail(problem_of(failure, &address), cx),
            },
            cx,
        );
    }

    /// Asks the person in their browser, and waits there for the code.
    fn ask(&mut self, address: Address, cx: &mut Context<Self>) {
        let begun = Handover::begin(address.clone())
            .and_then(|handover| Ok((handover.page(&self.services.device)?, handover)));
        let Ok((page, handover)) = begun else {
            return self.fail(
                Problem {
                    text: "error.system",
                    address: String::new(),
                    plain: None,
                },
                cx,
            );
        };
        cx.open_url(&page);
        self.go(
            Step::Browser {
                address: address.clone(),
                page,
            },
            cx,
        );
        self.stop = Some(handover.stop());
        // It may wait for minutes, so it gets a thread of its own and none of the pool's.
        let (answered, answer) = oneshot::channel();
        thread::spawn(move || {
            drop(answered.send(handover.wait(PATIENCE).unwrap_or(Answer::Stopped)))
        });
        let turn = self.turn;
        cx.spawn(async move |this, cx| {
            let answer = answer.await.unwrap_or(Answer::Stopped);
            this.update(cx, |this, cx| {
                if this.turn != turn {
                    return;
                }
                cx.activate(true);
                match answer {
                    Answer::Approved { code, verifier } => {
                        let to = address.clone();
                        let connect =
                            move |client: &Client| client.connect(&to, &code, Some(&verifier));
                        this.exchange(address, connect, cx)
                    }
                    Answer::Declined => this.fail(
                        Problem {
                            text: "error.declined",
                            address: String::new(),
                            plain: None,
                        },
                        cx,
                    ),
                    Answer::Stopped => this.go(Step::Address, cx),
                }
            })
        })
        .detach_and_log_err(cx);
    }

    fn exchange(
        &mut self,
        address: Address,
        connect: impl FnOnce(&Client) -> Result<Session, Failure> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        self.go(Step::Waiting { text: "working" }, cx);
        self.aside(
            move |services| {
                let session = connect(&services.client)?;
                let kept = services.vault.keep(&session).is_ok();
                Ok((session, kept))
            },
            move |this, connected, cx| match connected {
                Ok((session, kept)) => this.connected(
                    address,
                    Some(session),
                    (!kept).then_some("connected.unkept"),
                    cx,
                ),
                Err(failure) => this.fail(problem_of(failure, &address), cx),
            },
            cx,
        );
    }

    fn connected(
        &mut self,
        address: Address,
        session: Option<Session>,
        notice: Option<&'static str>,
        cx: &mut Context<Self>,
    ) {
        let connected = Connected {
            address,
            session,
            notice,
        };
        // Nobody stays signed in at a workspace this computer has left.
        if let Some(left) = self.before.take().and_then(|before| before.session) {
            let client = self.services.client.clone();
            cx.background_spawn(async move { client.sign_out(&left) })
                .detach();
        }
        cx.emit(connected.clone());
        self.go(Step::Connected(Box::new(connected)), cx);
    }

    /// The page the person is asked on, while they are.
    #[cfg(test)]
    pub fn page(&self) -> Option<String> {
        match &self.step {
            Step::Browser { page, .. } => Some(page.clone()),
            _ => None,
        }
    }

    /// Whether the window is the first run's: always, but for someone who is connected.
    pub fn asks(&self) -> bool {
        !matches!(self.step, Step::Connected(_))
    }

    /// The workspace could not be opened, and nothing of it was kept from the last time.
    pub fn not_opened(&mut self, error: &CallError, cx: &mut Context<Self>) {
        match (&mut self.step, error) {
            (Step::Connected(_), CallError::SignedOut) => self.expired(cx),
            (Step::Connected(connected), _) => {
                connected.notice = Some("connected.offline");
                cx.notify();
            }
            _ => {}
        }
    }

    /// The session ended while the workspace was open.
    pub fn expired(&mut self, cx: &mut Context<Self>) {
        let Step::Connected(connected) = &self.step else {
            return;
        };
        let address = connected.address.name();
        self.go(Step::Waiting { text: "working" }, cx);
        self.aside(
            |services| {
                let _ = services.vault.forget();
            },
            |this, (), cx| {
                let problem = Problem {
                    text: "error.expired",
                    address,
                    plain: None,
                };
                this.fail(problem, cx)
            },
            cx,
        );
    }

    /// Back to the workspace that is open, or to the address.
    fn cancel(&mut self, cx: &mut Context<Self>) {
        match self.before.take() {
            Some(before) => self.go(Step::Connected(before), cx),
            None => self.go(Step::Address, cx),
        }
    }

    /// A link of the page. It is shown and asked about, unless the client is at that address already: then its code
    /// is dropped, unused, and the window opens the place.
    pub fn open_link(&mut self, link: Link, cx: &mut Context<Self>) {
        cx.activate(true);
        if self.resuming {
            self.early = Some(link);
            return;
        }
        match &self.step {
            Step::Connected(connected) if connected.address == link.address => {}
            Step::Connected(connected) => {
                self.before = Some(connected.clone());
                self.go(Step::Link(link), cx)
            }
            _ => self.go(Step::Link(link), cx),
        }
    }

    fn again(&mut self, cx: &mut Context<Self>) {
        if let Step::Connected(connected) = &mut self.step {
            connected.notice = None;
            cx.emit(Connected::clone(connected));
            cx.notify();
        }
    }

    fn follow_link(&mut self, cx: &mut Context<Self>) {
        let Step::Link(link) = &self.step else { return };
        let link = link.clone();
        self.exchange(link.address.clone(), move |client| client.follow(&link), cx);
    }

    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        let Step::Connected(connected) = &self.step else {
            return;
        };
        let session = connected.session.clone();
        self.go(Step::Waiting { text: "working" }, cx);
        self.aside(
            move |services| {
                // The computer forgets the session whether or not the workspace could be told.
                let _ = services.vault.forget();
                session.map(|session| services.client.sign_out(&session))
            },
            |this, _, cx| this.go(Step::Address, cx),
            cx,
        );
    }

    fn text(&self, id: &str) -> SharedString {
        self.services.language.text(id)
    }
    fn text_at(&self, id: &str, address: &str) -> SharedString {
        self.services
            .language
            .text_with(id, &[("address", address.into())])
    }

    /// What a step is about: a picture, its title and what it asks, in the middle.
    fn head(
        &self,
        icon: impl IntoElement,
        title: &str,
        lead: Option<SharedString>,
        cx: &App,
    ) -> Div {
        let title = self.text(title);
        let heading = div()
            .id("title")
            .role(Role::Heading)
            .aria_level(1)
            .aria_label(title.clone())
            .text_size(px(24.))
            .line_height(px(32.))
            .font_weight(FontWeight::BOLD)
            .child(title);
        column()
            .items_center()
            .text_center()
            .child(icon)
            .child(heading.mt(px(20.)))
            .children(lead.map(|lead| {
                div()
                    .mt(px(8.))
                    .text_color(cx.paint().on_surface_variant)
                    .child(lead)
            }))
    }
    fn sign(&self, icon: &str, cx: &App) -> Div {
        pieces::soft_tile(icon, cx.paint().primary, 48., cx)
    }

    /// Words on a ground that says how they are meant, with an icon before them.
    fn told(
        id: &'static str,
        icon: &str,
        text: SharedString,
        (ground, ink): (Hsla, Hsla),
    ) -> Stateful<Div> {
        row()
            .id(id)
            .debug_selector(move || id.to_owned())
            .aria_label(text.clone())
            .items_start()
            .gap(px(10.))
            .p(px(12.))
            .rounded(px(8.))
            .bg(ground)
            .text_color(ink)
            .child(symbol(icon).size(px(18.)).flex_none().mt(px(1.)))
            .child(div().flex_1().min_w_0().child(text))
    }

    fn problem(&self, cx: &mut Context<Self>) -> Option<Div> {
        let problem = self.problem.as_ref()?;
        let paint = cx.paint();
        let text = self.text_at(problem.text, &problem.address);
        let colors = (paint.error_container, paint.on_error_container);
        let told = Self::told("problem", "error", text, colors).role(Role::Alert);
        let plain = problem.plain.clone().map(|address| {
            button("plain")
                .w_full()
                .label(self.text("plain.connect"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.go(Step::Plain(address.clone()), cx);
                }))
        });
        Some(column().gap(px(12.)).child(told).children(plain))
    }

    /// The one thing to do, over the whole width, and under it the way back.
    fn actions(&self, act: Option<Button>, cancel: bool, cx: &mut Context<Self>) -> Div {
        column()
            .gap(px(8.))
            // The quiet button's own air counts as the card's.
            .when(cancel, |actions| actions.mb(px(-12.)))
            .children(act.map(|act| act.w_full().h(px(40.))))
            .children(cancel.then(|| {
                button("cancel")
                    .ghost()
                    .w_full()
                    .label(self.text("cancel"))
                    .on_click(cx.listener(|this, _, _, cx| this.cancel(cx)))
            }))
    }

    /// What is known of whom and what is connected, one line each.
    fn facts<const N: usize>(&self, facts: [(&str, Option<SharedString>); N], cx: &App) -> Div {
        let lines = facts.into_iter().filter_map(|(label, value)| {
            let value = div().max_w(px(240.)).truncate().child(value?);
            Some(pieces::choice(self.text(label), None, value, cx).into_any_element())
        });
        pieces::group(None, lines.collect(), cx)
    }

    fn notice(&self, text: SharedString, cx: &App) -> Stateful<Div> {
        let paint = cx.paint();
        let colors = (paint.primary_container, paint.on_primary_container);
        Self::told("notice", "info", text, colors).role(Role::Status)
    }

    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let page = column().gap(px(24.));
        match &self.step {
            Step::Address => {
                let lead = self.text("address.lead");
                let field = parts::input(&self.input, cx)
                    .aria_label(self.text("address.label"))
                    .prefix(
                        symbol("language")
                            .size(px(18.))
                            .text_color(cx.paint().on_surface_variant),
                    );
                let go = button("continue")
                    .primary()
                    .label(self.text("address.continue"))
                    .on_click(cx.listener(|this, _, _, cx| this.submit(cx)));
                page.child(self.head(parts::brand(48.), "address.title", Some(lead), cx))
                    .child(
                        column()
                            .relative()
                            .gap(px(6.))
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(self.text("address.label")),
                            )
                            .child(Styled::h(field, px(40.)))
                            .named("address"),
                    )
                    .children(self.problem(cx))
                    .child(self.actions(Some(go), self.before.is_some(), cx))
            }
            Step::Waiting { text } => page
                .child(
                    column()
                        .id("waiting")
                        .role(Role::Status)
                        .aria_label(self.text(text))
                        .items_center()
                        .gap(px(20.))
                        .py(px(12.))
                        .child(parts::brand(48.))
                        .child(
                            row()
                                .gap(px(10.))
                                .child(Spinner::new().color(cx.paint().primary))
                                .child(self.text(text)),
                        ),
                )
                .child(self.actions(None, true, cx)),
            Step::Plain(address) => {
                let to = address.clone();
                let lead = self.text_at("plain.lead", &address.name());
                let go = button("connect-plain")
                    .primary()
                    .label(self.text("plain.connect"))
                    .on_click(cx.listener(move |this, _, _, cx| this.find(to.clone(), cx)));
                page.child(self.head(self.sign("lock_open", cx), "plain.title", Some(lead), cx))
                    .child(self.actions(Some(go), true, cx))
            }
            Step::Browser { address, page: at } => {
                let at = at.clone();
                let lead = self.text_at("browser.lead", &address.name());
                let again = button("again")
                    .icon(glyph("open_in_new"))
                    .label(self.text("browser.again"))
                    .on_click(move |_, _, cx| cx.open_url(&at));
                page.child(self.head(
                    self.sign("open_in_new", cx),
                    "browser.title",
                    Some(lead),
                    cx,
                ))
                .child(self.actions(Some(again), true, cx))
            }
            Step::Link(link) => {
                // Said here and not on a page of its own: a workspace in the office has an address like this every day.
                let plain = !link.address.is_private();
                let label = if plain {
                    "plain.connect"
                } else {
                    "link.connect"
                };
                let go = button("follow")
                    .primary()
                    .label(self.text(label))
                    .on_click(cx.listener(|this, _, _, cx| this.follow_link(cx)));
                let lead = self.text("link.lead");
                let account = Some(link.account.clone().into());
                let address = Some(link.address.to_string().into());
                page.child(self.head(self.sign("link", cx), "link.title", Some(lead), cx))
                    .child(self.facts(
                        [
                            ("connected.account", account),
                            ("connected.address", address),
                        ],
                        cx,
                    ))
                    .children(
                        plain.then(|| {
                            self.notice(self.text_at("plain.lead", &link.address.name()), cx)
                        }),
                    )
                    .child(self.actions(Some(go), true, cx))
            }
            Step::Connected(connected) => {
                let person = connected.session.as_ref().map(Session::person);
                let lead = person.is_none().then(|| self.text("connected.everyone"));
                let title = if connected.notice.is_some() {
                    "connected.title"
                } else {
                    "connected.opening"
                };
                let account = person.map(|person| person.account().to_owned().into());
                let organization = person
                    .and_then(|person| person.organization())
                    .map(|name| name.to_owned().into());
                let other = if person.is_some() {
                    "connected.signOut"
                } else {
                    "connected.other"
                };
                let notice = connected.notice;
                let go = button("open")
                    .primary()
                    .loading(notice.is_none())
                    .label(self.text("connected.open"))
                    .on_click(cx.listener(|this, _, _, cx| this.again(cx)));
                page.child(self.head(parts::brand(48.), title, lead, cx))
                    .child(self.facts(
                        [
                            ("connected.account", account),
                            ("connected.organization", organization),
                            ("connected.address", Some(connected.address.name().into())),
                        ],
                        cx,
                    ))
                    .children(notice.map(|notice| self.notice(self.text(notice), cx)))
                    .child(
                        self.actions(Some(go), false, cx).mb(px(-12.)).child(
                            button("sign-out")
                                .ghost()
                                .w_full()
                                .label(self.text(other))
                                .on_click(cx.listener(|this, _, _, cx| this.sign_out(cx))),
                        ),
                    )
            }
        }
        .into_any_element()
    }
}

impl Render for FirstRun {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.))
            .bg(paint.content)
            .text_color(paint.on_surface)
            .text_size(px(14.))
            .line_height(px(20.))
            .child(
                parts::card(cx)
                    .w(px(440.))
                    .max_w_full()
                    .p(px(32.))
                    .rounded(px(12.))
                    .shadow(parts::lifted())
                    .child(self.body(cx)),
            )
    }
}

#[cfg(test)]
#[path = "first_run_test.rs"]
mod tests;
