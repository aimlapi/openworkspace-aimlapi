//! A conversation: its turns, the one being answered, and what the person asks next. A run goes on without anyone
//! looking; while one looks, its events come in as they happen, and after a broken connection from where it broke.

use crate::{
    composer::{Action, Composer, Message, Wish},
    mode::{self, Mode},
    notices::Notices,
    on_screen::OnScreen,
    order::Place,
    output::Output,
    rating::Rating,
    shown::{Draft, Insert, Shown},
    sources::kept,
    spoken::Aloud,
    turn::{Told, Turn},
    who::Who,
};
use futures_channel::mpsc;
use futures_util::StreamExt;
use gpui::{
    AnyView, App, AppContext, Context, Entity, EventEmitter, FollowMode, IntoElement,
    ListAlignment, ListState, ParentElement, Render, SharedString, Styled, Subscription, Window,
    div, list, prelude::*, px, relative,
};
use gpui_component::{input::InputEvent, scroll::ScrollableElement};
use ows_api::{
    copilot::{
        PersonalStart, PersonalStartInput, RunCancel, RunCancelInput, RunRead, RunReadInput,
        RunStart, RunStartInput, RunSteer, RunSteerInput, SessionRead, SessionReadInput,
        session_read,
    },
    workspace::{RequestDecide, RequestDecideInput},
};
use ows_client::CallError;
use ows_ui::{
    Answer, Calls, Loaded, Route, Words, Workspace,
    parts::{column, failed, quiet, toast_problem, waiting_rows},
    work,
};
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

/// What the page around the conversation is told.
pub enum Talked {
    /// The first question gave the conversation its place in the history.
    Began,
    /// A turn began or ended: the history has changed.
    Changed,
}

/// A turn of the conversation, with what it shows.
pub struct Row {
    pub turn: Turn,
    /// The parts that are views of their own, by their place in the turn.
    pub views: HashMap<String, AnyView>,
    _heard: Vec<Subscription>,
}
impl Row {
    fn new(turn: Turn) -> Self {
        Self {
            turn,
            views: HashMap::new(),
            _heard: vec![],
        }
    }
}

pub struct Talk {
    pub composer: Entity<Composer>,
    pub session: Option<String>,
    pub mode: Mode,
    pub rows: Vec<Row>,
    read: Loaded<()>,
    list: ListState,
    /// The question that is on its way.
    pub pending: Option<Message>,
    pub problem: Option<CallError>,
    following: HashSet<String>,
    /// The calls whose details are open.
    pub open: HashSet<String>,
    /// What the person thinks of the answers, by the run.
    rated: HashMap<String, (Entity<Rating>, Subscription)>,
    /// The decisions on their way to the workspace.
    pub deciding: HashSet<String>,
    /// The decision the person wants to change first: what they say next goes with it.
    pub changing: Option<String>,
    hint: SharedString,
    /// The agent the field asks by its name.
    who: Entity<Who>,
    /// What an empty conversation shows.
    pub welcome: Option<AnyView>,
    /// What the person's own agent told them between the turns.
    pub notices: Option<Entity<Notices>>,
    /// What the list shows, from the top.
    pub order: Vec<Place>,
    /// Which history of the person and their agent this is. It counts on when they remove one.
    pub generation: Option<i64>,
    pub aloud: Aloud,
    /// The address whose words and projects were taken last.
    pub brought: Option<Route>,
    /// Whether it stands in the panel beside another app, where there is little room.
    pub beside: bool,
    pub subscriptions: Vec<Subscription>,
}
impl EventEmitter<Talked> for Talk {}

impl Talk {
    pub fn new(mode: Mode, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let composer = cx.new(|cx| Composer::new(&mode, window, cx));
        let wished = cx.subscribe_in(&composer, window, |this, _, wish, window, cx| match wish {
            Wish::Send(message) => this.send((**message).clone(), window, cx),
            Wish::Say(clip) => this.say_aloud(clip, cx),
            Wish::Stop => this.stop(window, cx),
        });
        // Whoever writes has heard enough.
        let field = composer.read(cx).field.clone();
        let written = cx.subscribe(&field, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.stop_reading(cx);
            }
        });
        let list = ListState::new(0, ListAlignment::Top, px(800.));
        list.set_follow_mode(FollowMode::Tail);
        let kinds = &["copilot.run.", "copilot.session.", "authorization.access."];
        let changed = cx.follow(kinds, Self::again);
        let readers = cx.follow(&["models.speech.", "copilot.speech."], Self::ask_who_reads);
        let who = Who::here(cx);
        let named = cx.observe(&who, |_, _, cx| cx.notify());
        let mut this = Self {
            composer,
            session: None,
            mode,
            rows: vec![],
            read: Loaded::Ready(()),
            list,
            pending: None,
            problem: None,
            following: HashSet::new(),
            open: HashSet::new(),
            rated: HashMap::new(),
            deciding: HashSet::new(),
            changing: None,
            hint: SharedString::default(),
            who,
            welcome: None,
            notices: None,
            order: vec![],
            generation: None,
            aloud: Aloud::default(),
            brought: None,
            beside: false,
            subscriptions: vec![wished, written, changed, readers, named],
        };
        this.ask_who_reads(cx);
        this
    }

    /// Takes the measures of the panel, and looks at what is open beside it.
    pub fn stand_beside(&mut self, cx: &mut Context<Self>) {
        self.beside = true;
        if self.mode == Mode::Open {
            self.composer.update(cx, Composer::stand_beside);
        }
    }
    /// How far the conversation stands from the edges.
    pub fn margin(&self) -> f32 {
        if self.beside { 16. } else { 20. }
    }

    /// Opens a conversation of the history, or a new one.
    pub fn show(&mut self, session: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.session == session && (session.is_some() || self.rows.is_empty()) {
            return self.composer.update(cx, |one, cx| one.focus(window, cx));
        }
        self.stop_reading(cx);
        self.session = session.clone();
        self.rows.clear();
        self.following.clear();
        self.pending = None;
        self.problem = None;
        self.changing = None;
        self.list.reset(0);
        self.composer
            .update(cx, |one, cx| one.turn_to(session.clone(), window, cx));
        self.read = match session {
            Some(_) => Loaded::Waiting,
            None => Loaded::Ready(()),
        };
        // The run of the conversation before may still go on. The field is not its field any more.
        self.measure(cx);
        self.again(cx);
    }

    /// Reads the conversation, and takes what changed since.
    pub fn again(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.session.clone() else {
            return;
        };
        let input = SessionReadInput {
            id: id.clone(),
            defer_source_answers: None,
        };
        cx.call::<SessionRead>(input, move |this, answer, cx| {
            if this.session.as_ref() != Some(&id) {
                return;
            }
            match answer {
                Ok(kept) => {
                    this.read = Loaded::Ready(());
                    this.restore(kept.turns, cx);
                }
                Err(error) => this.read.take(Err(error)),
            }
        });
    }

    fn restore(&mut self, turns: Vec<session_read::Turn>, cx: &mut Context<Self>) {
        let mut before: HashMap<_, _> = (self.rows.drain(..))
            .map(|row| (row.turn.run.id.clone(), row))
            .collect();
        for run in turns {
            let known = before.remove(&run.id);
            let ended = crate::turn::ended(&run);
            let row = match known {
                // What was heard of a run that goes on is ahead of what was read.
                Some(row) if !ended || self.following.contains(&run.id) => row,
                // A kept answer changes when its sources do.
                Some(row) if row.turn.run.answer == run.answer && row.turn.ended() => row,
                _ if ended => Row::new(Turn::kept(run)),
                _ => Row::new(Turn::begun(run)),
            };
            self.rows.push(row);
        }
        // A question that was sent while the conversation was read is not in it yet.
        self.rows
            .extend(before.into_values().filter(|row| !row.turn.ended()));
        let going: Vec<_> = (self.rows.iter())
            .filter(|row| !row.turn.ended())
            .map(|row| row.turn.run.id.clone())
            .collect();
        for run in going {
            self.follow_run(run, cx);
        }
        self.check_reading(cx);
        self.measure(cx);
    }

    /// The list has other rows now.
    pub fn measure(&mut self, cx: &mut Context<Self>) {
        self.order = self.placed(cx);
        let count = self.order.len();
        let known = self.list.item_count();
        if count > known {
            self.list.splice(known..known, count - known);
        } else if count < known {
            self.list.splice(count..known, 0);
        }
        self.list.remeasure_items(0..count);
        let (busy, sending) = (self.running().is_some(), self.pending.is_some());
        let kept = self.rows.last().and_then(|row| kept(&row.turn.run));
        // A conversation of the history that sets something up takes words alone, as it did when it began.
        let plain = self.mode.is_plain() || self.sets_up().is_some();
        self.composer.update(cx, |one, cx| {
            one.busy = busy;
            one.sending = sending;
            one.plain = plain;
            one.kept = kept;
            cx.notify();
        });
        cx.notify();
    }
    pub fn running(&self) -> Option<&Row> {
        self.rows.iter().find(|row| !row.turn.ended())
    }
    fn row(&mut self, run: &str) -> Option<&mut Row> {
        self.rows.iter_mut().find(|row| row.turn.run.id == run)
    }
    /// What the conversation sets up, as the workspace calls it.
    fn sets_up(&self) -> Option<&'static str> {
        let first = self
            .rows
            .first()
            .and_then(|row| row.turn.run.context.as_ref());
        self.mode
            .sets_up(first.and_then(|context| context.provider_id.as_deref()))
    }

    /// The words in the empty field say what the next ones are for.
    fn hint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let agent = self.who.read(cx).agent.as_ref();
        let hint = match agent {
            _ if self.changing.is_some() => cx.text("copilot.changeHint"),
            _ if self.running().is_some() => cx.text("copilot.steerPlaceholder"),
            Some(agent) => cx.text_with("copilot.askNamed", &[("name", (&agent.name).into())]),
            None => cx.text("copilot.askPlaceholder"),
        };
        if self.hint != hint {
            self.hint = hint.clone();
            self.composer
                .update(cx, |one, cx| one.hint(hint, window, cx));
        }
    }

    /// Asks something without the field, such as a suggestion.
    pub fn say(&mut self, prompt: String, window: &mut Window, cx: &mut Context<Self>) {
        let about = self.composer.read(cx).about.clone();
        self.suggest(prompt, about, None, window, cx);
    }
    /// The same, about something the person had open. The conversation stays with it.
    pub fn suggest(
        &mut self,
        prompt: String,
        about: Option<OnScreen>,
        action: Option<Action>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if about.is_some() {
            self.composer.update(cx, |one, cx| {
                one.about.clone_from(&about);
                cx.notify();
            });
        }
        let message = Message {
            prompt,
            session: self.session.clone(),
            about,
            action,
            ..Default::default()
        };
        self.send(message, window, cx);
    }

    pub fn send(&mut self, message: Message, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending.is_some() {
            return;
        }
        self.stop_reading(cx);
        self.problem = None;
        if let Some(notices) = &self.notices {
            notices.update(cx, |notices, cx| notices.show_all(cx));
        }
        if let Some(run) = self.running().map(|row| row.turn.run.id.clone()) {
            return self.steer(run, message, window, cx);
        }
        let sources: Vec<_> = (message.sources.iter())
            .map(|source| source.selection(&message.prompt))
            .collect();
        let files: Vec<_> = message.files.iter().map(|file| file.id.clone()).collect();
        let workspace = Workspace::of(cx).me.workspace.as_ref();
        let workspace = workspace.map_or("", |workspace| &workspace.id);
        let about = message.about.as_ref().map(|about| about.context.clone());
        let context = match self.sets_up() {
            Some(what) => Some(mode::context(what, workspace)),
            None => about,
        };
        let mut input = RunStartInput {
            prompt: message.prompt.clone(),
            session: self.session.clone().or(message.session.clone()),
            source_selection: (!sources.is_empty()).then_some(sources),
            attachments: (!files.is_empty()).then_some(files),
            context,
            input: message.input.clone(),
            ..Default::default()
        };
        match message.action {
            Some(Action::Chat(action)) => input.chat_action = Some(action.into()),
            Some(Action::Mail(action)) => input.mail_action = Some(action.into()),
            None => {}
        }
        let own = match &self.mode {
            Mode::Own(ticket) => Some(ticket.clone()),
            _ => None,
        };
        let asked_in = self.session.clone();
        self.pending = Some(message);
        self.list.set_follow_mode(FollowMode::Tail);
        self.list.scroll_to_end();
        self.measure(cx);
        let begun = move |this: &mut Self,
                          answer: Answer<_>,
                          window: &mut Window,
                          cx: &mut Context<Self>| {
            this.begun(asked_in.as_deref(), answer, window, cx);
        };
        match own {
            Some(member_ticket) => {
                let input = PersonalStartInput {
                    prompt: input.prompt,
                    session: input.session,
                    member_ticket,
                };
                cx.call_in::<PersonalStart>(window, input, begun);
            }
            None => cx.call_in::<RunStart>(window, input, begun),
        }
    }

    /// The question is taken, or it is given back to the field.
    fn begun(
        &mut self,
        asked_in: Option<&str>,
        answer: Answer<session_read::Turn>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Another conversation was opened meanwhile: the run goes on, and is in the history.
        if self.session.as_deref() != asked_in {
            return cx.emit(Talked::Changed);
        }
        let message = self.pending.take();
        match answer {
            Ok(run) => {
                let began = self.session.is_none();
                let session = run.session.clone();
                self.session = Some(session.clone());
                self.composer.update(cx, |one, _| {
                    one.session = Some(session.clone());
                    one.place = Default::default();
                });
                self.takes(run, cx);
                cx.emit(if began {
                    Talked::Began
                } else {
                    Talked::Changed
                });
            }
            Err(error) => {
                self.problem = Some(error);
                // Nothing the person wrote is lost.
                if let Some(message) = message {
                    self.composer.update(cx, |one, cx| {
                        one.give_back(message.sources, &message.prompt);
                        one.about = message.about;
                        one.add(&message.prompt, window, cx);
                        one.take_files(message.files, window, cx);
                    });
                }
            }
        }
        self.measure(cx);
    }

    /// A question was taken. What its run tells is followed.
    pub fn takes(&mut self, run: session_read::Turn, cx: &mut Context<Self>) {
        let id = run.id.clone();
        if self.row(&id).is_none() {
            self.rows.push(Row::new(Turn::begun(run)));
        }
        self.follow_run(id, cx);
        self.measure(cx);
    }

    /// Adds a word to the run that works. Where the person wanted to change what it asked for, that is declined too.
    fn steer(
        &mut self,
        run: String,
        message: Message,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let decline = self.changing.take();
        let text = message.prompt.clone();
        let input = RunSteerInput {
            id: run,
            text: text.clone(),
            input: message.input,
        };
        cx.work_in(
            window,
            move |api| {
                api.call::<RunSteer>(&input)?;
                match decline {
                    Some(id) => decide(&api, id, false),
                    None => Ok(()),
                }
            },
            move |this, answer, window, cx| {
                if let Err(error) = answer {
                    toast_problem(&error, window, cx);
                    this.composer
                        .update(cx, |one, cx| one.add(&text, window, cx));
                }
            },
        );
    }

    pub fn stop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.running().map(|row| row.turn.run.id.clone()) else {
            return;
        };
        cx.call_in::<RunCancel>(window, RunCancelInput { id }, |this, answer, window, cx| {
            match answer {
                Ok(run) => {
                    if let Some(row) = this.row(&run.id) {
                        row.turn.stands(run);
                    }
                    this.measure(cx);
                    cx.emit(Talked::Changed);
                }
                Err(error) => toast_problem(&error, window, cx),
            }
        });
    }

    /// Answers what the run asks to be allowed.
    pub fn decide(
        &mut self,
        ask: String,
        allow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.changing = None;
        if !self.deciding.insert(ask.clone()) {
            return;
        }
        let id = ask.clone();
        cx.work_in(
            window,
            move |api| decide(&api, id, allow),
            move |this, answer, window, cx| {
                if let Err(error) = answer {
                    this.deciding.remove(&ask);
                    toast_problem(&error, window, cx);
                }
            },
        );
        cx.notify();
    }

    /// Follows a run from the last thing that was heard of it, until it ends.
    fn follow_run(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(row) = self.rows.iter().find(|row| row.turn.run.id == id) else {
            return;
        };
        if row.turn.ended() || self.following.contains(&id) {
            return;
        }
        self.following.insert(id.clone());
        let mut told = told_by(&id, row.turn.seq, cx);
        cx.spawn(async move |this, cx| {
            while let Some(first) = told.next().await {
                // Everything that has arrived meanwhile is drawn at once.
                let mut all = vec![first];
                while let Ok(more) = told.try_recv() {
                    all.push(more);
                }
                match this.update(cx, |this, cx| this.hear(&id, all, cx)) {
                    Ok(true) => {}
                    _ => return,
                }
            }
            _ = this.update(cx, |this, cx| this.ends(id, cx));
        })
        .detach();
    }

    /// Takes what a run told. Answers whether anyone still looks at it.
    fn hear(&mut self, id: &str, told: Vec<Told>, cx: &mut Context<Self>) -> bool {
        let Some(row) = self.row(id) else {
            return false;
        };
        let asked = row.turn.ask.is_some();
        for one in told {
            row.turn.hear(one);
        }
        let asks = row.turn.ask.is_some();
        if let Some(at) = self.place_of(id) {
            self.list.remeasure_items(at..at + 1);
        }
        if asks != asked {
            cx.emit(Talked::Changed);
        }
        cx.notify();
        true
    }

    /// The stream of a run is over: because the run is, or because the connection broke.
    fn ends(&mut self, id: String, cx: &mut Context<Self>) {
        self.following.remove(&id);
        if self.row(&id).is_none() {
            return;
        }
        let input = RunReadInput {
            id: id.clone(),
            after: None,
        };
        cx.call::<RunRead>(input, move |this, answer, cx| {
            let Some(row) = this.row(&id) else {
                return;
            };
            let goes = match answer {
                Ok(answer) => {
                    let ended = answer.ended;
                    row.turn.stands(answer.run);
                    !ended
                }
                Err(CallError::Offline) => true,
                Err(_) => false,
            };
            if goes {
                return this.follow_soon(id, cx);
            }
            let done = row.turn.run.state == "done";
            this.measure(cx);
            if done {
                this.answer_came(id, cx);
            }
            cx.emit(Talked::Changed);
        });
    }

    fn follow_soon(&mut self, id: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let wait = Duration::from_secs(1);
            cx.background_executor().timer(wait).await;
            _ = this.update(cx, |this, cx| this.follow_run(id, cx));
        })
        .detach();
    }

    /// A file the run made, as a view that follows the file.
    pub fn output(
        &mut self,
        at: usize,
        file: &(String, Option<String>),
        cx: &mut Context<Self>,
    ) -> AnyView {
        let key = format!("file {} {}", file.0, file.1.as_deref().unwrap_or_default());
        let (id, worktree) = file.clone();
        let make = |cx: &mut Context<Self>| cx.new(|cx| Output::new(id, worktree, cx)).into();
        if !self.rows[at].views.contains_key(&key) {
            let view = make(cx);
            self.rows[at].views.insert(key.clone(), view);
        }
        self.rows[at].views[&key].clone()
    }

    /// A part of an answer that is used: a chart, a form.
    pub fn shown(
        &mut self,
        at: usize,
        key: String,
        visual: &crate::visual::Visual,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyView {
        if let Some(view) = self.rows[at].views.get(&key) {
            return view.clone();
        }
        let files = self.rows[at].turn.run.attachments.iter().flatten();
        let pictures = files.map(|file| {
            let path = format!("/workspace-api/files/{}/bytes", file.id);
            (file.id.clone(), path)
        });
        let pictures = pictures.collect();
        let view = cx.new(|cx| Shown::new(visual.clone(), pictures, window, cx));
        let heard = cx.subscribe_in(&view, window, |this, _, insert: &Insert, window, cx| {
            this.composer
                .update(cx, |one, cx| one.add(&insert.0, window, cx));
        });
        let row = &mut self.rows[at];
        row._heard.push(heard);
        row.views.insert(key, view.clone().into());
        view.into()
    }

    /// A draft in an answer, for the person to change.
    pub fn draft(
        &mut self,
        at: usize,
        key: String,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyView {
        if let Some(view) = self.rows[at].views.get(&key) {
            return view.clone();
        }
        let view: AnyView = cx.new(|cx| Draft::new(text.to_owned(), window, cx)).into();
        self.rows[at].views.insert(key, view.clone());
        view
    }

    pub fn forget_problem(&mut self, cx: &mut Context<Self>) {
        self.problem = None;
        cx.notify();
    }

    /// What the person thinks of a run's answer.
    pub fn rating(&mut self, run: &str, cx: &mut Context<Self>) -> Entity<Rating> {
        if let Some((rating, _)) = self.rated.get(run) {
            return rating.clone();
        }
        let id = run.to_owned();
        let rating = cx.new(|_| Rating::new(id.clone(), "copilot_answer"));
        let of = id.clone();
        let grown = cx.observe(&rating, move |this, _, cx| {
            this.remeasure(&of);
            cx.notify();
        });
        self.rated.insert(id, (rating.clone(), grown));
        rating
    }

    /// A turn is as high as what it shows now.
    pub fn remeasure(&self, run: &str) {
        if let Some(place) = self.place_of(run) {
            self.list.remeasure_items(place..place + 1);
        }
    }

    /// Something of a row was opened or closed.
    pub fn grew(&mut self, at: usize, cx: &mut Context<Self>) {
        let run = self.rows[at].turn.run.id.clone();
        self.remeasure(&run);
        cx.notify();
    }
}

/// What a run tells from one of its events on, as it happens. It ends with the run, or where the connection breaks.
pub fn told_by(run: &str, after: i64, cx: &App) -> mpsc::UnboundedReceiver<Told> {
    let path = format!("/workspace-api/copilot/runs/{run}/events?after={after}");
    let api = Workspace::of(cx).api.clone();
    let (send, told) = mpsc::unbounded();
    drop(work::apart(move || {
        api.follow(&path, |message| match serde_json::from_str(message) {
            Ok(told) => send.unbounded_send(told).is_ok(),
            Err(_) => !send.is_closed(),
        })
    }));
    told
}

/// Answers a request for the person's agreement. One that was answered elsewhere meanwhile is answered.
pub fn decide(api: &ows_client::Api, id: String, allow: bool) -> Answer<()> {
    let input = RequestDecideInput {
        id,
        decision: if allow { "approve" } else { "decline" }.into(),
        reason: None,
    };
    match api.call::<RequestDecide>(&input) {
        Ok(_) => Ok(()),
        Err(CallError::Refused(refused)) if refused.code == "conflict" => Ok(()),
        Err(error) => Err(error),
    }
}

impl Talk {
    /// The field, with what kept the last question over it and what to keep in mind under it.
    fn foot(&self, cx: &mut Context<Self>) -> gpui::Div {
        let notice = quiet(cx.text("copilot.notice"), cx).text_center();
        column()
            .flex_none()
            .w_full()
            .items_center()
            .px(px(self.margin()))
            .pb(px(10.))
            .pt(px(6.))
            .gap(px(8.))
            .children(self.trouble(cx))
            .child(
                div()
                    .w_full()
                    .max_w(px(crate::drawn::WIDTH))
                    .child(self.composer.clone()),
            )
            .child(notice)
    }
}

impl Render for Talk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.hint(window, cx);
        if self.order != self.placed(cx) {
            self.measure(cx);
        }
        let reminder = self.notices.as_ref();
        let reminder = reminder.filter(|notices| notices.read(cx).asked.is_some());
        let alone: Option<AnyView> = match reminder {
            Some(reminder) => Some(reminder.clone().into()),
            None if self.order.is_empty() => self.welcome.clone(),
            None => None,
        };
        let foot = self.foot(cx);
        // The field is the main thing of a page where nothing was said yet: it stands in the middle, under the greeting.
        // In the panel it stays where the person will look for it.
        let begins = matches!(self.read, Loaded::Ready(())) && reminder.is_none();
        if begins && !self.beside && alone.is_some() {
            let middle = column()
                .w_full()
                .min_h(relative(1.))
                .items_center()
                .justify_center()
                .gap(px(24.))
                .pt(px(24.))
                .pb(px(72.))
                .children(alone)
                .child(foot);
            return column().size_full().child(
                div()
                    .id("welcome")
                    .size_full()
                    .overflow_y_scroll()
                    .child(middle),
            );
        }
        let body = match &self.read {
            Loaded::Waiting => waiting_rows(4).into_any_element(),
            Loaded::Failed(error) => {
                let again = cx.listener(|this, _, _, cx| this.again(cx));
                failed(error, again, cx).into_any_element()
            }
            Loaded::Ready(()) if alone.is_some() || self.order.is_empty() => div()
                .id("welcome")
                .size_full()
                .overflow_y_scroll()
                .children(alone)
                .into_any_element(),
            Loaded::Ready(()) => div()
                .size_full()
                .child(list(self.list.clone(), cx.processor(Self::draw)).size_full())
                .vertical_scrollbar(&self.list)
                .into_any_element(),
        };
        column()
            .size_full()
            .child(div().flex_1().min_h_0().child(body))
            .child(foot)
    }
}
