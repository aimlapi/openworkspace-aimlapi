//! Where the person writes: the question, the files and sources it goes with, and the skills, sources and projects
//! that `@` offers. Enter sends, Shift and Enter begin a new line.

use crate::{
    attach::{Attached, File},
    dictate::Dictates,
    mode::Mode,
    on_screen::OnScreen,
    sources::{self, Kept, Source},
};
use gpui::{
    AnyElement, AppContext, BoxShadow, ClipboardEntry, ClipboardItem, Context, Entity,
    EventEmitter, ExternalPaths, FocusHandle, Focusable, Hsla, IntoElement, MouseButton,
    ParentElement, Render, SharedString, Styled, Subscription, Window, deferred, div, prelude::*,
    px, relative,
};
use gpui_component::{
    Disableable,
    button::{Button, ButtonVariants},
    input::{Enter, Escape, IndentInline, InputEvent, MoveDown, MoveUp, Textarea, TextareaState},
    menu::DropdownMenu,
};
use ows_api::{
    copilot::{SkillList, SkillListInput, UploadPrepareOutput, skill_get::Skill as Skill2},
    models::{VoiceGet, VoiceGetInput, VoiceGetOutput},
};
use ows_client::CallError;
use ows_ui::{
    Answer, Calls, Named, Paints, Route, Words, Workspace,
    parts::{column, glyph, icon_button, lifted, menu_item, quiet, resting, row, symbol},
    voice::{Clip, Recorded, Recorder},
};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

/// What the composer asks of the conversation around it.
pub enum Wish {
    Send(Box<Message>),
    /// What the person said to their agent, as a recording.
    Say(Clip),
    Stop,
}
/// A shortcut whose answer keeps to one thing: the workspace checks what it reads and how it answers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Chat(&'static str),
    Mail(&'static str),
}

/// A question on its way.
#[derive(Clone, Debug, Default)]
pub struct Message {
    pub prompt: String,
    pub files: Vec<File>,
    pub sources: Vec<Source>,
    /// What it is about, of what the person had open.
    pub about: Option<OnScreen>,
    pub action: Option<Action>,
    /// How it was put, where it was not written.
    pub input: Option<String>,
    /// The conversation it goes to, once there is one.
    pub session: Option<String>,
}

enum Offer {
    Skill(Box<Skill2>),
    Source(Source),
}
impl Offer {
    fn name(&self) -> &str {
        match self {
            Self::Skill(skill) => &skill.name,
            Self::Source(source) => &source.name,
        }
    }
}
struct Offers {
    /// Where the `@` stands.
    start: usize,
    list: Vec<Offer>,
    chosen: usize,
}

pub struct Composer {
    pub field: Entity<TextareaState>,
    pub files: Vec<Attached>,
    pub sources: Vec<Source>,
    /// The conversation that is open. A new one has none before its first question.
    pub session: Option<String>,
    /// Where the files of the conversation go, once it was asked for.
    pub place: Arc<Mutex<Option<UploadPrepareOutput>>>,
    /// Whether an answer is being written: then a word goes to it, and there is something to stop.
    pub busy: bool,
    /// Whether a question is on its way, which the workspace has not taken yet.
    pub sending: bool,
    /// Why nothing can be asked, where that is so.
    pub closed: Option<SharedString>,
    /// What the empty field says.
    asks: SharedString,
    /// Takes what the person says, in their own thread with their agent.
    recorder: Option<Entity<Recorder>>,
    /// Who turns it into words, and in which language.
    voice: Option<VoiceGetOutput>,
    /// Puts what the person says into the field, everywhere else.
    pub dictates: Option<Dictates>,
    /// Whether questions are words alone.
    pub plain: bool,
    /// What the questions are about, of what the person had open. It stays for the conversation.
    pub about: Option<OnScreen>,
    /// The projects the last question was about, and the question after which the person left them.
    pub kept: Option<Kept>,
    pub left: Option<String>,
    /// What the person had open before they came here, and its address. Beside another app it is what they look at now.
    pub before: Option<(Route, Option<OnScreen>)>,
    pub beside: bool,
    skills: Vec<Skill2>,
    known: Vec<Source>,
    projects: Vec<Source>,
    offers: Option<Offers>,
    /// Raised by each letter after `@`: an answer to an older one is out of date.
    turn: usize,
    _subscriptions: Vec<Subscription>,
}
impl EventEmitter<Wish> for Composer {}
impl Focusable for Composer {
    fn focus_handle(&self, cx: &gpui::App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}

/// The word after the last `@`, where one is being written: where the sign stands, and the letters after it.
fn asked(before: &str) -> Option<(usize, &str)> {
    let start = before.rfind('@')?;
    let query = &before[start + 1..];
    let begins = before[..start]
        .chars()
        .next_back()
        .is_none_or(|letter| !letter.is_ascii_alphanumeric());
    let fits = query.chars().count() <= 40 && !query.contains(char::is_whitespace);
    (begins && fits).then_some((start, query))
}

impl Composer {
    pub fn new(mode: &Mode, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 10)
                .submit_on_enter(true)
        });
        let typed = cx.subscribe(&field, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                let text = this.text(cx);
                if let Some(dictates) = &mut this.dictates {
                    dictates.edited(&text);
                }
                this.offer(cx);
            }
        });
        let mut this = Self {
            field,
            files: vec![],
            sources: vec![],
            session: None,
            place: Arc::default(),
            busy: false,
            sending: false,
            closed: None,
            asks: SharedString::default(),
            recorder: None,
            voice: None,
            dictates: None,
            plain: mode.is_plain(),
            about: None,
            kept: None,
            left: None,
            before: None,
            beside: false,
            skills: vec![],
            known: vec![],
            projects: vec![],
            offers: None,
            turn: 0,
            _subscriptions: vec![typed],
        };
        if *mode == Mode::Private {
            this.take_voice(cx);
        } else if !this.plain {
            this.dictates = Some(Dictates::new(&this.field, window, cx));
        }
        let kinds = &[
            "copilot.skill.",
            "knowledge.",
            "automation.connect",
            "models.voice.",
        ];
        let changed = cx.follow(kinds, Self::read);
        this._subscriptions.push(changed);
        if *mode == Mode::Open {
            this._subscriptions
                .push(cx.observe_global::<Workspace>(Self::look_back));
            this.look_back(cx);
        }
        this.read(cx);
        this
    }

    /// Lets the person say something in place of writing it.
    fn take_voice(&mut self, cx: &mut Context<Self>) {
        let recorder = cx.new(Recorder::new);
        let wait = cx.text("copilot.loading");
        recorder.update(cx, |it, cx| it.forbid(Some(wait), cx));
        let heard = cx.subscribe(&recorder, |_, _, event, cx| match event {
            Recorded::Changed => cx.notify(),
            Recorded::Send(clip) => cx.emit(Wish::Say(clip.clone())),
        });
        self._subscriptions.push(heard);
        self.recorder = Some(recorder);
    }

    /// Whether what is said can be turned into words here, and how long it may be.
    fn hears(&mut self, answer: Answer<VoiceGetOutput>, cx: &mut Context<Self>) {
        let Some(recorder) = self.recorder.clone() else {
            return;
        };
        let why = match &answer {
            Ok(voice) if voice.state == "ready" && voice.engine.as_deref() == Some("server") => {
                None
            }
            Ok(voice) => Some(match &voice.reason {
                Some(reason) => SharedString::from(reason),
                None => cx.text("copilot.hear.unavailable"),
            }),
            Err(error) => Some(cx.problem(error)),
        };
        recorder.update(cx, |it, cx| {
            if let Ok(voice) = &answer {
                it.longest(voice.max_seconds.clamp(1, 3600) as u32);
            }
            it.forbid(why, cx);
        });
        self.voice = answer.ok();
    }

    /// The language the person speaks, where they have set one.
    pub fn language(&self) -> Option<&str> {
        self.voice.as_ref()?.language.as_deref()
    }

    /// What became of what the person said. What did not arrive stays, to be sent again.
    pub fn said(&mut self, trouble: Option<CallError>, cx: &mut Context<Self>) {
        if trouble.is_none() {
            self.sources.clear();
        }
        if let Some(recorder) = &self.recorder {
            recorder.update(cx, |it, cx| it.sent(trouble, cx));
        }
        cx.notify();
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        if self.recorder.is_some() {
            let input = VoiceGetInput {
                r#use: crate::voice::USE.into(),
                ..Default::default()
            };
            cx.call::<VoiceGet>(input, Self::hears);
        }
        cx.read::<SkillList>("", SkillListInput {}, |this, answer, _| {
            if let Ok(skills) = answer {
                this.skills = skills.into_iter().filter(|skill| skill.active).collect();
            }
        });
        let language = cx.language();
        cx.work(
            move |api| sources::read(&api, language),
            |this, answer, _| {
                if let Ok(known) = answer {
                    this.known = known;
                }
            },
        );
    }

    pub fn skills(&self) -> &[Skill2] {
        &self.skills
    }
    pub fn text(&self, cx: &gpui::App) -> String {
        self.field.read(cx).value().to_string()
    }
    /// What the empty field says, which is also what it is called.
    pub fn hint(&mut self, hint: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        self.asks = hint.clone();
        self.field
            .update(cx, |field, cx| field.set_placeholder(hint, window, cx));
    }
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.field.update(cx, |field, cx| field.focus(window, cx));
    }
    /// Puts words into the field, in place of what is there.
    pub fn write(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = text.to_owned();
        self.field.update(cx, |field, cx| {
            let end = text.len();
            field.set_value(text, window, cx);
            field.set_selected_range(end..end, cx);
            field.focus(window, cx);
        });
        self.offers = None;
        cx.notify();
    }
    /// Adds words after what the person has written already.
    pub fn add(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let before = self.text(cx);
        let gap = if before.trim().is_empty() { "" } else { "\n" };
        self.write(&format!("{}{gap}{text}", before.trim_end()), window, cx);
    }
    /// Begins with another conversation, or a new one.
    pub fn turn_to(
        &mut self,
        session: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.session = session;
        self.place = Arc::default();
        self.files.clear();
        self.sources.clear();
        self.about = None;
        self.kept = None;
        self.left = None;
        self.settle();
        self.write("", window, cx);
    }

    /// The projects the next question is about without naming one.
    pub fn stays_with(&self) -> &[Source] {
        match &self.kept {
            Some(kept) if self.left.as_ref() != Some(&kept.run) => &kept.projects,
            _ => &[],
        }
    }
    pub fn about_projects(&self) -> bool {
        !self.stays_with().is_empty() || self.sources.iter().any(Source::is_project)
    }

    /// What the question is about, or could be about.
    pub fn seen(&self) -> Option<&OnScreen> {
        let before = self.before.as_ref().and_then(|(_, seen)| seen.as_ref());
        self.about.as_ref().or(before)
    }

    /// Why no file can be added now.
    pub fn closed_to_files(&self, cx: &gpui::App) -> Option<SharedString> {
        let id = if self.about_projects() {
            "copilot.project.conflict"
        } else if !self.sources.is_empty() {
            "copilot.source.removeSources"
        } else if self.busy {
            "copilot.steerPlaceholder"
        } else {
            return None;
        };
        Some(cx.text(id))
    }

    pub fn message(&self, cx: &gpui::App) -> Option<Message> {
        let text = self.text(cx);
        let files: Option<Vec<_>> = self.files.iter().map(Attached::ready).collect();
        // A file still on its way holds the question back.
        let files = files?;
        let prompt = match text.trim() {
            "" if files.is_empty() => return None,
            "" => cx.text("copilot.attachments.defaultPrompt").to_string(),
            text => text.to_owned(),
        };
        // A project whose name was taken out of the question is no longer meant.
        let meant = |source: &&Source| !source.is_project() || prompt.contains(&source.mention());
        let mut sources: Vec<_> = self.sources.iter().filter(meant).cloned().collect();
        if !sources.iter().any(Source::is_project) {
            sources.extend_from_slice(self.stays_with());
        }
        // An answer from chosen sources alone is not about what was open.
        let about = self.about.clone().filter(|_| sources.is_empty());
        let place = self.place.lock().unwrap();
        let begun = place.as_ref().map(|place| place.conversation.clone());
        let spoken = self.dictates.as_ref().is_some_and(|it| it.spoken);
        Some(Message {
            sources,
            about,
            session: self.session.clone().or(begun),
            prompt,
            files,
            input: spoken.then(|| "voice".to_owned()),
            ..Default::default()
        })
    }

    /// Nothing that was said waits any more.
    fn settle(&mut self) {
        if let Some(dictates) = &mut self.dictates {
            dictates.settle();
        }
    }

    /// Whether what stands here can be sent now. A question that is on its way is waited for, and an answer that is
    /// being written takes words alone: until then everything stays where it is.
    fn may_send(&self) -> bool {
        let words_alone = self.files.is_empty() && self.sources.is_empty();
        self.closed.is_none() && !self.sending && (!self.busy || words_alone)
    }

    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.may_send() {
            return;
        }
        if let Some(message) = self.message(cx) {
            self.settle();
            self.files.clear();
            self.sources.clear();
            self.write("", window, cx);
            cx.emit(Wish::Send(Box::new(message)));
        }
    }

    fn paste(&mut self, item: &ClipboardItem, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let files = item.entries.iter().find_map(|entry| match entry {
            ClipboardEntry::ExternalPaths(paths) => Some(paths.paths().to_vec()),
            _ => None,
        });
        if self.plain {
            // A picture on the clipboard goes nowhere. Words are the field's.
            return files.is_some();
        }
        if let Some(files) = files {
            self.attach(files, window, cx);
            return true;
        }
        // Words that were copied with a picture of them are pasted as words.
        if item.text().is_some_and(|text| !text.trim().is_empty()) {
            return false;
        }
        let pictures = item.entries.iter().filter_map(|entry| match entry {
            ClipboardEntry::Image(image) => Some(image.clone()),
            _ => None,
        });
        let pictures: Vec<_> = pictures.collect();
        self.attach_pictures(&pictures, window, cx) > 0
    }

    /// Looks at what stands before the cursor, and offers what it may become.
    fn offer(&mut self, cx: &mut Context<Self>) {
        self.turn += 1;
        self.offers = None;
        cx.notify();
        if self.plain {
            return;
        }
        let field = self.field.read(cx);
        let (text, chosen) = (field.value(), field.selected_range());
        let Some((start, query)) = asked(&text[..chosen.end]) else {
            return;
        };
        let query = query.to_lowercase();
        self.show_offers(start, &query);
        if self.busy || !Workspace::of(cx).has("projects") {
            return;
        }
        let turn = self.turn;
        cx.spawn(async move |this, cx| {
            let wait = Duration::from_millis(140);
            cx.background_executor().timer(wait).await;
            _ = this.update(cx, |this, cx| {
                if this.turn != turn {
                    return;
                }
                let words = query.clone();
                cx.work(
                    move |api| sources::projects(&api, &words),
                    move |this, answer, _| {
                        if let Ok(projects) = answer
                            && this.turn == turn
                        {
                            this.projects = projects;
                            this.show_offers(start, &query);
                        }
                    },
                );
            });
        })
        .detach();
    }

    fn show_offers(&mut self, start: usize, query: &str) {
        let fits = |name: &str| name.to_lowercase().contains(query);
        let skills = self.skills.iter().filter(|skill| fits(&skill.name)).take(8);
        let mut list: Vec<_> = skills.cloned().map(Box::new).map(Offer::Skill).collect();
        if !self.busy && self.files.is_empty() {
            let known = self.known.iter().filter(|one| fits(&one.title()));
            let projects = self.projects.iter().filter(|one| fits(&one.title()));
            let sources = known.chain(projects);
            let sources = sources.filter(|source| !self.sources.contains(source));
            list.extend(sources.cloned().map(Offer::Source));
        }
        let chosen = self.offers.as_ref().map_or(0, |offers| offers.chosen);
        self.offers = (!list.is_empty()).then(|| Offers {
            start,
            chosen: chosen.min(list.len() - 1),
            list,
        });
    }

    fn walk(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(offers) = &mut self.offers {
            let count = offers.list.len() as isize;
            offers.chosen = (offers.chosen as isize + by).rem_euclid(count) as usize;
            cx.stop_propagation();
            cx.notify();
        }
    }

    /// Takes the offer that is chosen. Answers whether there was one.
    fn take(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(mut offers) = self.offers.take() else {
            return false;
        };
        let word = match offers.list.swap_remove(offers.chosen) {
            Offer::Skill(skill) => format!("@{} ", skill.name),
            Offer::Source(source) => {
                let word = if source.is_project() {
                    format!("{} ", source.mention())
                } else {
                    String::new()
                };
                self.choose_source(source, window, cx);
                word
            }
        };
        self.field.update(cx, |field, cx| {
            let end = field.selected_range().end;
            field.set_selected_range(offers.start..end, cx);
            field.replace(word, window, cx);
        });
        self.offers = None;
        cx.notify();
        true
    }

    fn offered(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let offers = self.offers.as_ref()?;
        let paint = cx.paint();
        let mut group = "";
        let mut rows: Vec<AnyElement> = vec![];
        for (at, offer) in offers.list.iter().enumerate() {
            let (of, icon, lead) = match offer {
                Offer::Skill(skill) => ("copilot.composer.skills", "bolt", &skill.description),
                Offer::Source(source) if source.is_project() => {
                    ("copilot.project.group", source.icon, &source.detail)
                }
                Offer::Source(source) if source.icon == "link" => {
                    ("copilot.source.connections", source.icon, &source.detail)
                }
                Offer::Source(source) => ("copilot.source.workspace", source.icon, &source.detail),
            };
            if of != group {
                group = of;
                rows.push(
                    quiet(cx.text(of), cx)
                        .px(px(12.))
                        .pt(px(6.))
                        .into_any_element(),
                );
            }
            let line = row()
                .id(at)
                .relative()
                .gap(px(8.))
                .mx(px(4.))
                .px(px(8.))
                .min_h(px(32.))
                .rounded(px(6.))
                .cursor_pointer()
                .when(at == offers.chosen, |line| line.bg(paint.item_highlight))
                .hover(|line| line.bg(paint.state_hover))
                .child(
                    symbol(icon)
                        .size(px(18.))
                        .text_color(paint.on_surface_variant),
                )
                .child(
                    div()
                        .flex_none()
                        .max_w(relative(0.6))
                        .truncate()
                        .child(ows_ui::cut::cut(offer.name().to_owned())),
                )
                .child(quiet(lead.clone(), cx).min_w_0().truncate())
                // The field keeps the focus: losing it would close the list before the click arrives.
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        window.prevent_default();
                        if let Some(offers) = &mut this.offers {
                            offers.chosen = at;
                        }
                        this.take(window, cx);
                    }),
                );
            let line = line.named(format!("offer {}", offer.name()));
            rows.push(line.into_any_element());
        }
        let list = column()
            .id("offers")
            .occlude()
            .absolute()
            .bottom(relative(1.))
            .left(px(0.))
            .mb(px(6.))
            .w_full()
            .max_w(px(520.))
            .max_h(px(340.))
            .overflow_y_scroll()
            .py(px(4.))
            .bg(paint.surface)
            .border_1()
            .border_color(paint.outline_variant)
            .rounded(px(8.))
            .shadow(lifted())
            .children(rows);
        Some(deferred(list).with_priority(1).into_any_element())
    }

    fn plus(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        let closed = self.closed_to_files(cx).is_some();
        let button = icon_button("add", "add", cx.text("copilot.composer.add"));
        div()
            .relative()
            .named("add")
            .child(Button::dropdown_menu(button, move |menu, _, cx| {
                let (upload, drive, mention) = (view.clone(), view.clone(), view.clone());
                let words = cx.text("copilot.composer.uploadFromComputer");
                menu.item(
                    menu_item("add-file", "attach_file", words)
                        .disabled(closed)
                        .on_click(move |_, window, cx| {
                            upload.update(cx, |this, cx| this.ask_files(window, cx));
                        }),
                )
                .item(
                    menu_item(
                        "add-drive",
                        "folder",
                        cx.text("copilot.composer.addFromDrive"),
                    )
                    .disabled(closed)
                    .on_click(move |_, window, cx| {
                        drive.update(cx, |this, cx| this.ask_drive(window, cx));
                    }),
                )
                .item(
                    menu_item(
                        "add-mention",
                        "alternate_email",
                        cx.text("copilot.source.mentions"),
                    )
                    .on_click(move |_, window, cx| {
                        mention.update(cx, |this, cx| {
                            this.field.update(cx, |field, cx| {
                                field.focus(window, cx);
                                field.insert("@", window, cx);
                            });
                        });
                    }),
                )
            }))
    }

    fn buttons(&self, cx: &mut Context<Self>) -> AnyElement {
        let recorder = self.recorder.clone();
        if let Some(recorder) = recorder.as_ref().filter(|it| it.read(cx).is_busy()) {
            return recorder.clone().into_any_element();
        }
        let voice = match (recorder, &self.dictates) {
            (Some(recorder), _) => Some(recorder.into_any_element()),
            (None, Some(dictates)) => Some(self.microphone(dictates, cx)),
            (None, None) => None,
        };
        if let Some(dictates) = &self.dictates
            && dictates.is_busy(cx)
        {
            return row().children(voice).into_any_element();
        }
        let ready = self.message(cx).is_some() && self.may_send();
        let send = if self.busy && !ready {
            Button::new("stop")
                .primary()
                .size(px(28.))
                .p_0()
                .rounded(px(14.))
                .icon(glyph("stop"))
                .tooltip(cx.text("copilot.stop"))
                .on_click(cx.listener(|_, _, _, cx| cx.emit(Wish::Stop)))
                .named("stop")
        } else {
            let paint = cx.paint();
            let send = Button::new("send");
            // With nothing to send it is gray, and not a paler shade of what can be pressed.
            let send = match ready {
                true => send.primary(),
                false => send
                    .ghost()
                    .bg(paint.surface_container_high)
                    .text_color(paint.on_surface_variant),
            };
            send.size(px(28.))
                .p_0()
                .rounded(px(14.))
                .icon(glyph("arrow_upward"))
                .tooltip(cx.text("copilot.send"))
                .disabled(!ready)
                .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx)))
                .named("send")
        };
        row()
            .justify_between()
            .child(
                row()
                    .gap(px(2.))
                    .children((!self.plain).then(|| self.plus(cx)))
                    .children(voice),
            )
            .child(div().relative().child(send))
            .into_any_element()
    }
}

/// The field is the main thing of the page: it is lifted, with a breath of the pack's own color around it.
fn glow(color: Hsla) -> Vec<BoxShadow> {
    let mut shadows = resting();
    shadows.push(BoxShadow::new(px(0.), px(6.), color.opacity(0.1)).blur_radius(px(24.)));
    shadows
}

impl Render for Composer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let writes = self.focus_handle(cx).is_focused(window);
        if let Some(why) = &self.closed {
            return div()
                .relative()
                .p(px(12.))
                .rounded(px(12.))
                .bg(paint.surface_container_low)
                .text_color(paint.on_surface_variant)
                .child(why.clone())
                .named("closed")
                .into_any_element();
        }
        let view = cx.entity();
        let field = Textarea::new(&self.field)
            .appearance(false)
            .bordered(false)
            .aria_label(self.asks.clone())
            .on_paste(move |item, window, cx| {
                view.update(cx, |this, cx| this.paste(item, window, cx))
            });
        let ground = paint.primary_container;
        let boxed = column()
            .relative()
            .p(px(8.))
            .gap(px(4.))
            .bg(paint.card)
            .border_1()
            .border_color(if writes {
                paint.primary
            } else {
                paint.soft_line()
            })
            .rounded(px(12.))
            .shadow(glow(paint.primary))
            .drag_over::<ExternalPaths>(move |frame, _, _, _| frame.bg(ground))
            .on_drop(cx.listener(|this, dropped: &ExternalPaths, window, cx| {
                if !this.plain {
                    this.attach(dropped.paths().to_vec(), window, cx);
                }
            }))
            .children(self.attached(cx))
            .children(self.limits(cx))
            .children(self.scope(cx))
            .children(self.screen(cx))
            .child(div().relative().w_full().child(field).named("field"))
            .children(self.tidied(cx))
            .child(self.buttons(cx))
            .children(self.offered(cx))
            .named("composer");
        div()
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| this.walk(-1, cx)))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| this.walk(1, cx)))
            .capture_action(cx.listener(|this, enter: &Enter, window, cx| {
                // Enter goes no further: the field would hand it on, and the system write a line break of its own.
                if !enter.shift {
                    if !this.take(window, cx) {
                        this.submit(window, cx);
                    }
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                // Tab goes on to the buttons, as everywhere else.
                if !this.take(window, cx) {
                    window.focus_next(cx);
                }
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &Escape, _, cx| {
                if this.offers.take().is_some() {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(boxed)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::asked;

    #[test]
    fn a_name_is_asked_for_at_the_beginning_of_a_word() {
        assert_eq!(asked("hello @gra"), Some((6, "gra")));
        assert_eq!(asked("@"), Some((0, "")));
        assert_eq!(asked("me@example"), None);
        assert_eq!(asked("@grace went"), None);
        assert_eq!(asked("\u{95ee}@\u{5468}"), Some((3, "\u{5468}")));
    }
}
