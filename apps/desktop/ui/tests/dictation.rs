//! Speaking into a field, walked through with a pretended microphone and a pretended workspace with a speech model:
//! nothing of the computer is opened. The pictures are in the folder `OWS_PICTURES` names.

use gpui::{
    AppContext, Context, Entity, Focusable, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, div, px,
};
use gpui_component::input::{Input, InputState};
use ows_client::{Client, Store, dictation::fitted, testing};
use ows_ui::{
    Language, Named, Paints, Workspace,
    parts::{column, icon_button, row},
    tour::Tour,
    voice::{Dictated, Dictation, Mute, pretended::Pretended, use_sound},
    when::Clock,
    workspace::{Here, Me},
};
use std::{
    sync::{Arc, mpsc::Receiver},
    time::Duration,
};

const HEARS: &str = "Remind the team about the review on Friday.";

struct Composer {
    field: Entity<InputState>,
    dictation: Entity<Dictation>,
    sent: Vec<String>,
    _said: Subscription,
}
impl Composer {
    fn new(sends: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder("Message"));
        let into = field.focus_handle(cx);
        let dictation = cx.new(|cx| {
            let made = Dictation::new("chat.voice", window, cx).into_field(into);
            if sends { made.may_send() } else { made }
        });
        let said = cx.subscribe_in(&dictation, window, |this, _, event, window, cx| {
            if let Dictated::Said {
                text,
                language,
                sends,
                ..
            } = event
            {
                this.field.update(cx, |field, cx| {
                    let (whole, at) = (field.value(), field.selected_range());
                    let words = fitted(&whole[..at.start], &whole[at.end..], text, language);
                    field.replace(words, window, cx);
                    field.focus(window, cx);
                });
                if *sends {
                    this.sent.push(this.field.read(cx).value().to_string());
                }
            }
            cx.notify();
        });
        Self {
            field,
            dictation,
            sent: vec![],
            _said: said,
        }
    }
}
impl Render for Composer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = cx.paint();
        let busy = self.dictation.read(cx).is_busy();
        let other = (!busy).then(|| icon_button("add", "add", "Add").named("add"));
        let tools = row()
            .w_full()
            .gap(px(8.))
            .children(other)
            .child(self.dictation.clone());
        let field = column()
            .w_full()
            .p(px(8.))
            .gap(px(8.))
            .rounded(px(24.))
            .border_1()
            .border_color(paint.outline)
            .child(
                div()
                    .relative()
                    .child(Input::new(&self.field).appearance(false))
                    .named("field"),
            )
            .child(tools);
        column()
            .size_full()
            .justify_center()
            .p(px(24.))
            .bg(paint.surface)
            .text_color(paint.on_surface)
            .child(field)
    }
}

struct Walk {
    tour: Tour,
    composer: Entity<Composer>,
    sent: Receiver<String>,
}
impl Walk {
    /// `model` is what the workspace says of its speech model.
    fn open(
        name: &str,
        look: &str,
        language: Language,
        width: f32,
        sends: bool,
        model: &str,
        trouble: Option<&'static str>,
    ) -> Self {
        let (address, sent) = testing::ears(model.into(), HEARS, trouble);
        let folder = std::env::temp_dir().join(format!("ows-{name}-{}", std::process::id()));
        let mut composer = None;
        let tour = Tour::open(name, look, language, (width, 220.), |window, cx| {
            let here = Here {
                api: ows_client::Api::new(&Client::default(), address, None, language.tag()),
                store: Store::open(&folder).expect("a folder of its own"),
                me: Me::default(),
                clock: Clock::new(language),
                modules: Default::default(),
                portraits: false,
            };
            Workspace::begin(here, |_, _, _| {}, cx);
            let made = cx.new(|cx| Composer::new(sends, window, cx));
            composer = Some(made.clone());
            made
        });
        let _ = std::fs::remove_dir_all(folder);
        Self {
            tour,
            composer: composer.unwrap(),
            sent,
        }
    }
    fn ready(&mut self) {
        let composer = self.composer.clone();
        self.tour.until("the speech model is known", |cx| {
            let dictation = composer.read(cx).dictation.clone();
            dictation.read(cx).is_there().then_some(())
        });
    }
    fn text(&mut self) -> String {
        let composer = self.composer.clone();
        self.tour
            .update(|_, cx| composer.read(cx).field.read(cx).value().to_string())
    }
    fn told(&self) -> Vec<String> {
        self.sent.try_iter().collect()
    }
}

fn seconds(count: f32) -> Duration {
    Duration::from_secs_f32(count)
}

fn speaks(look: &str, language: Language, width: f32) {
    let mut walk = Walk::open(
        "dictation",
        look,
        language,
        width,
        false,
        testing::EARS,
        None,
    );
    walk.ready();
    walk.tour.shot("still");
    walk.tour.click("field");
    walk.tour.write("Hello.");
    walk.tour.click("dictate");
    walk.tour.wait("dictate-said");
    walk.tour.shot("listens");
    walk.tour.wait("dictate-words");
    assert!(!walk.tour.sees("add"));
    walk.tour.pass(seconds(1.2));
    walk.tour.shot("words");
    walk.tour.click("dictate-stop");
    walk.tour.wait("add");
    assert_eq!(walk.text(), format!("Hello. {HEARS}"));
    walk.tour.shot("said");
    let told = walk.told();
    assert!(told[1].contains(r#""format":"pcm16""#), "{told:?}");
    assert!(told[3].contains(r#""ending":"review""#), "{told:?}");
    // A second and more was said, and all of it came: 32,000 bytes each second.
    let bytes: usize = told[2].trim_end_matches(" bytes").parse().unwrap();
    assert!(bytes > 32_000, "{bytes}");
    // Taken back by the button and by the key, nothing of it stays.
    for by_key in [false, true] {
        walk.tour.click("dictate");
        walk.tour.wait("dictate-words");
        if by_key {
            walk.tour.keys("escape");
        } else {
            walk.tour.click("dictate-forget");
        }
        walk.tour.wait("add");
        assert_eq!(walk.text(), format!("Hello. {HEARS}"));
        // One writes on without another click.
        walk.tour.write("!");
        assert_eq!(walk.text(), format!("Hello. {HEARS}!"));
        walk.tour.keys("backspace");
    }
}

#[test]
fn speaks_in_the_light() {
    speaks("google:light", Language::Chinese, 760.);
}
#[test]
fn speaks_in_the_dark() {
    speaks("slack:dark", Language::English, 760.);
}
#[test]
fn speaks_beside_a_thread() {
    speaks("google:dark", Language::English, 420.);
}

#[test]
fn what_is_said_can_be_sent_at_once() {
    let look = "slack:light";
    let mut walk = Walk::open(
        "dictated",
        look,
        Language::English,
        760.,
        true,
        testing::EARS,
        None,
    );
    walk.ready();
    walk.tour.click("dictate");
    walk.tour.wait("dictate-words");
    walk.tour.shot("sends");
    walk.tour.click("dictate-send");
    walk.tour.wait("add");
    let composer = walk.composer.clone();
    let sent = walk.tour.update(|_, cx| composer.read(cx).sent.clone());
    assert_eq!(sent, [HEARS]);
    assert!(walk.told()[3].contains(r#""ending":"send""#));
}

#[test]
fn without_a_speech_model_it_is_off_and_says_why() {
    let model = r#"{"use":"chat.voice","state":"unavailable","refusal":"off","reason":"Voice input in Chat is turned off for your organization.","engines":["server"],"ending":"review","silenceSeconds":0,"maxSeconds":120,"may":{"ending":true,"silence":true}}"#;
    let look = "google:light";
    let mut walk = Walk::open(
        "dictation-off",
        look,
        Language::English,
        760.,
        false,
        model,
        None,
    );
    walk.tour.pass(seconds(0.5));
    walk.tour.click("dictate");
    walk.tour.pass(seconds(0.3));
    assert!(walk.tour.sees("add"), "nothing is opened");
    assert!(walk.told().is_empty());
    // What was pressed says nothing more until one comes back to it.
    walk.tour.hover("add");
    walk.tour.pass(seconds(0.3));
    walk.tour.hover("dictate");
    walk.tour.pass(seconds(1.));
    walk.tour.shot("why");
}

#[test]
fn troubles_keep_the_words() {
    let busy = r#"{"type":"error","code":"unavailable","message":"The speech service is busy. Try again."}"#;
    let look = "slack:light";
    let mut walk = Walk::open(
        "dictation-trouble",
        look,
        Language::English,
        760.,
        false,
        testing::EARS,
        Some(busy),
    );
    walk.ready();
    // No microphone, or none allowed: the field is as it was.
    for (mute, shot) in [(Mute::Denied, "denied"), (Mute::Missing, "missing")] {
        walk.tour
            .update(|_, cx| use_sound(Arc::new(Pretended::without(mute)), cx));
        walk.tour.click("dictate");
        walk.tour.pass(seconds(0.6));
        assert!(walk.tour.sees("add"), "the field is as it was");
        walk.tour.shot(shot);
    }
    // One that goes away leaves what was understood by then, and so does a speech model that fails.
    let goes = Pretended::that_goes(seconds(1.));
    walk.tour.update(|_, cx| use_sound(Arc::new(goes), cx));
    walk.tour.click("dictate");
    walk.tour.wait("dictate-words");
    walk.tour.wait("add");
    let text = walk.text();
    assert!(HEARS.starts_with(text.trim()) && !text.is_empty(), "{text}");
    walk.tour
        .update(|_, cx| use_sound(Arc::new(Pretended::default()), cx));
    walk.tour.click("dictate");
    walk.tour.wait("dictate-words");
    walk.tour.click("dictate-stop");
    walk.tour.wait("add");
    let more = walk.text();
    assert!(more.len() > text.len(), "{text:?} became {more:?}");
    walk.tour.shot("busy");
}
