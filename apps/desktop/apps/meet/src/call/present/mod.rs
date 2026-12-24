//! A file of the workspace that somebody presents in the call: everyone opens it on their own screen, and whoever
//! follows goes where the presenter goes (docs/ui/meet.md, "Presenting"). The editor is the page's own, led by its
//! address. So the client tells the others which slide it is at, and not where in a document it scrolled to, which the
//! screen says.

mod draw;
mod pick;
mod place;
mod spoken;

pub use pick::ask;
pub use spoken::title as wished;

use super::{Room, panels::Hosting};
use gpui::{AppContext, Context, Entity, Subscription, Task, Window};
use ows_api::{
    Capability,
    meet::{
        PresentGet, PresentGetInput, PresentGetOutput, PresentNarrate, PresentNarrateInput,
        PresentStart, PresentStartInput, PresentStop, PresentStopInput, PresentView,
        PresentViewInput,
        present_get::{Presentation, View},
        present_start,
    },
    office::{SlideRead, SlideReadInput},
};
use ows_ui::{Calls, Route, Words};
use ows_web::{Part, WebPage};
use serde::Deserialize;
use std::time::{Duration, Instant};

/// How often the presenter's place is asked for. The page hears of it from the file's own room, which this client is not
/// in.
const BEAT: Duration = Duration::from_secs(1);
/// And how often whether anything is presented, for when the workspace's word of it was missed.
const SELDOM: Duration = Duration::from_secs(15);

/// What the page leaves out of an editor in a call (`modules/meet/client/meet.css`): the notes, which are for the
/// presenter alone and stand beside the deck there, and for whoever only looks, what adds slides.
const HIDDEN: &[&str] = &[
    "[data-u-comp=slide-speaker-notes-display]",
    "aside:has([data-u-comp=slide-thumbnail-item]) > header",
];

/// A slide, as its presenter needs it.
#[derive(Clone, Debug, Default, Deserialize)]
struct Slide {
    id: String,
    #[serde(default)]
    notes: String,
    #[serde(default)]
    elements: Vec<Element>,
}
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Element {
    role: String,
    text: String,
}
impl Slide {
    fn title(&self) -> Option<&str> {
        let titled = self.elements.iter().find(|it| it.role == "title");
        let text = titled?.text.trim();
        (!text.is_empty()).then_some(text)
    }
}
#[derive(Deserialize)]
struct Deck {
    slides: Vec<Slide>,
}

/// What only the presenter of a deck sees beside it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Aside {
    #[default]
    Nothing,
    Slides,
    Notes,
}

pub struct Presented {
    room: Entity<Room>,
    hosting: Entity<Hosting>,
    known: PresentGetOutput,
    /// The person goes where the presenter goes.
    follows: bool,
    /// The editor is to go to the presenter's place even if it was sent there last.
    again: bool,
    deck: Vec<Slide>,
    aside: Aside,
    /// Since when the slideshow runs that the person presents, and whether they see their notes beside it.
    played: Option<Instant>,
    console: bool,
    /// The file and whether it is only to be looked at, with its editor.
    page: Option<((String, bool), Entity<WebPage>)>,
    /// Whether an agent can speak about a page at this moment. Asked once somebody could have it do so.
    narrates: Option<bool>,
    busy: bool,
    read_at: Option<Instant>,
    _beats: Task<()>,
    _news: Subscription,
}

impl Presented {
    pub fn new(room: Entity<Room>, hosting: Entity<Hosting>, cx: &mut Context<Self>) -> Self {
        cx.observe(&hosting, |_, _, cx| cx.notify()).detach();
        let beats = cx.spawn(async move |this, cx| {
            let beat = |this: &mut Self, cx: &mut Context<Self>| {
                let pause = if this.now().is_some() { BEAT } else { SELDOM };
                if this.read_at.is_none_or(|at| at.elapsed() >= pause) {
                    this.read(cx);
                }
            };
            while this.update(cx, beat).is_ok() {
                cx.background_executor().timer(BEAT).await;
            }
        });
        Self {
            room,
            hosting,
            known: PresentGetOutput::default(),
            follows: true,
            again: false,
            deck: vec![],
            aside: Aside::Nothing,
            played: None,
            console: false,
            page: None,
            narrates: None,
            busy: false,
            read_at: None,
            _beats: beats,
            _news: cx.follow(&["meet.presentation."], Self::read),
        }
    }

    /// What is presented now.
    pub fn now(&self) -> Option<&Presentation> {
        self.known.presentation.as_ref()
    }
    fn view(&self) -> Option<&View> {
        self.now()?.view.as_ref()
    }

    /// Whether it is this person's own presentation.
    pub fn is_mine(&self, cx: &gpui::App) -> bool {
        let you = self.room.read(cx).you();
        self.now().is_some_and(|it| it.presenter.participant == you)
    }

    /// Whether the person may open the file themselves. Who may see it only while it is presented has no editor of
    /// their own to see it in.
    fn may_open(&self, cx: &gpui::App) -> bool {
        let rights = self.known.effective_rights.as_ref();
        self.is_mine(cx) || rights.is_some_and(|rights| rights.access == "own")
    }

    /// Why the person may only look, though they may do more with the file at other times.
    fn only_looks(&self) -> Option<&str> {
        let rights = self.known.effective_rights.as_ref()?;
        rights.view_only_reason.as_deref()
    }

    /// Whether the person appointed the agent that would speak about the file: it is theirs to have it do so.
    fn has_speaker(&self, cx: &gpui::App) -> bool {
        let agent = self.now().and_then(|it| it.presenter.kind.as_deref()) == Some("agent");
        self.hosting.read(cx).is_mine(cx) && (agent || self.is_mine(cx))
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        let room = self.room.read(cx);
        // Only a meeting has files presented in it.
        let Some(call) = room.id().filter(|_| room.is_meeting()) else {
            return;
        };
        let input = PresentGetInput {
            call: call.to_owned(),
        };
        self.read_at = Some(Instant::now());
        cx.call::<PresentGet>(input, |this, answer, cx| {
            // What cannot be read now is read again a moment later.
            if let Ok(answer) = answer {
                this.took(answer, cx);
            }
        });
    }

    fn took(&mut self, mut new: PresentGetOutput, cx: &mut Context<Self>) {
        let of = |it: Option<&Presentation>| it.map(|it| (it.file.id.clone(), it.since));
        let same = of(self.now()) == of(new.presentation.as_ref());
        if let (true, Some(old), Some(now)) = (same, self.view(), &mut new.presentation) {
            // An answer to what the person did can overtake one that was asked for before it.
            let revision = now.view.as_ref().map_or(0, |view| view.revision);
            if revision < old.revision {
                now.view = Some(old.clone());
            }
        }
        self.known = new;
        if !same {
            (self.follows, self.again) = (true, false);
            (self.aside, self.console, self.played) = (Aside::Nothing, false, None);
            self.deck.clear();
            self.read_deck(cx);
        }
        self.time_show(cx);
        if self.has_speaker(cx) && self.narrates.is_none() {
            self.narrates = Some(true);
            cx.usable(PresentNarrate::ID, |this, can, _| this.narrates = Some(can));
        }
    }

    /// The slides of a deck, for whoever leads through them or wants to know which one the presenter is at.
    fn read_deck(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.now().map(|it| it.file.clone()) else {
            return;
        };
        if file.kind != "slide" || !self.may_open(cx) {
            return;
        }
        let input = SlideReadInput {
            id: file.id.clone(),
            ..Default::default()
        };
        cx.call::<SlideRead>(input, move |this, answer, cx| {
            let deck = answer.ok().and_then(|deck| serde_json::to_value(deck).ok());
            let deck = deck.and_then(|deck| serde_json::from_value::<Deck>(deck).ok());
            let still = this.now().is_some_and(|it| it.file.id == file.id);
            let (true, Some(deck)) = (still, deck) else {
                return;
            };
            this.deck = deck.slides;
            // Everyone begins at the first slide, unless a lecture is further on already.
            if this.is_mine(cx)
                && place::slide(this.view()).is_none()
                && let Some(first) = this.deck.first().map(|slide| slide.id.clone())
            {
                this.turn(first, false, true, cx);
            }
        });
    }

    fn time_show(&mut self, cx: &mut Context<Self>) {
        let shows = place::plays(self.view()) && self.is_mine(cx);
        if shows != self.played.is_some() {
            self.played = shows.then(Instant::now);
            self.console = shows;
        }
    }

    // The editor.

    /// Has the editor show what the person is to see now.
    pub fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(now) = self.now().filter(|_| self.may_open(cx)) else {
            self.page = None;
            return;
        };
        let file = now.file.id.clone();
        let to = place::address(&file, &now.file.kind, self.view());
        let looks = self.only_looks().is_some() && !self.is_mine(cx);
        let key = (file.clone(), looks);
        if let Some((known, page)) = &self.page
            && *known == key
        {
            if !self.follows {
                return;
            }
            let mut to = to;
            if std::mem::take(&mut self.again) && *page.read(cx).route() == to {
                // An address that is there already leads nowhere: the editor goes by the file's own and back.
                to = Route::of(["file", &file]);
                cx.spawn(async move |this, cx| {
                    let timer = cx.background_executor().timer(Duration::from_millis(150));
                    timer.await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
            return page.clone().update(cx, |page, cx| page.go(to, window, cx));
        }
        let place = format!("file/{file}");
        let part = Part {
            still: looks,
            hides: if looks { HIDDEN } else { &HIDDEN[..1] },
        };
        let page = cx.new(|cx| WebPage::within(&[&place], to, part, window, cx));
        cx.observe(&page, |_, _, cx| cx.notify()).detach();
        self.page = Some((key, page));
        cx.notify();
    }

    // What the person does.

    fn ask<C: Capability>(
        &mut self,
        input: C::Input,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, C::Output, &mut Context<Self>) + 'static,
    ) {
        self.busy = true;
        cx.call::<C>(input, |this, answer, cx| {
            this.busy = false;
            match answer {
                Ok(answer) => then(this, answer, cx),
                Err(error) => {
                    let problem = cx.problem(&error);
                    this.room.update(cx, |room, cx| room.say(problem, cx));
                }
            }
            this.read(cx);
        });
        cx.notify();
    }

    fn call(&self, cx: &gpui::App) -> String {
        self.room.read(cx).id().unwrap_or_default().to_owned()
    }

    /// Takes everyone who follows to a slide.
    fn turn(&mut self, slide: String, plays: bool, first: bool, cx: &mut Context<Self>) {
        let Some(file) = self.now().map(|it| it.file.id.clone()) else {
            return;
        };
        let operation = place::turn(&file, &slide, plays);
        let input = PresentViewInput {
            call: self.call(cx),
            file,
            operation: ows_api::meet::present_view::Operation {
                id: operation.id,
                params: operation.params,
            },
            initial: first.then_some(true),
            ..Default::default()
        };
        self.ask::<PresentView>(input, cx, |this, answer, cx| {
            if let Some(now) = &mut this.known.presentation {
                now.view = Some(answer.view);
            }
            this.time_show(cx);
        });
    }

    /// Where in the deck the presenter is, counted from nothing.
    fn at(&self) -> Option<usize> {
        let slide = place::slide(self.view())?;
        self.deck.iter().position(|it| it.id == slide)
    }

    fn step(&mut self, on: bool, cx: &mut Context<Self>) {
        let at = self.at().unwrap_or(0);
        let to = if on { Some(at + 1) } else { at.checked_sub(1) };
        if let Some(slide) = to.and_then(|to| self.deck.get(to)) {
            self.turn(slide.id.clone(), self.played.is_some(), false, cx);
        }
    }

    /// Begins the slideshow at the slide that is shown, or ends it there.
    fn play(&mut self, plays: bool, cx: &mut Context<Self>) {
        if let Some(slide) = self.deck.get(self.at().unwrap_or(0)) {
            self.turn(slide.id.clone(), plays, false, cx);
        }
    }

    fn follow(&mut self, follows: bool, cx: &mut Context<Self>) {
        (self.follows, self.again) = (follows, follows);
        self.read(cx);
        cx.notify();
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) {
        let input = PresentStopInput {
            call: self.call(cx),
        };
        self.ask::<PresentStop>(input, cx, |_, _, _| {});
    }

    /// Presents the same file in the other's place, from where they were.
    fn take_over(&mut self, cx: &mut Context<Self>) {
        let Some(file) = self.now().map(|it| it.file.id.clone()) else {
            return;
        };
        let input = PresentStartInput {
            call: self.call(cx),
            file,
            takeover: Some(true),
            view: place::best(self.view()).map(|at| present_start::View {
                id: at.id.clone(),
                params: at.params.clone(),
            }),
            ..Default::default()
        };
        self.ask::<PresentStart>(input, cx, |_, _, _| {});
    }

    /// Has the agent speak: about this page alone, or on from it in a lecture.
    fn narrate(&mut self, action: Option<&str>, cx: &mut Context<Self>) {
        let input = PresentNarrateInput {
            call: self.call(cx),
            action: action.map(str::to_owned),
            ..Default::default()
        };
        self.ask::<PresentNarrate>(input, cx, |_, _, _| {});
    }
}
