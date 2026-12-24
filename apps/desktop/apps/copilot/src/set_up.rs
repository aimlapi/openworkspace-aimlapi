//! An administrator sets the organization up with the assistant: it asks what is needed, proposes each change, and
//! makes the ones that are approved. Where Copilot is off, it is turned on here first, once the person has read which
//! model hears them. The page's are `SetupHelp.tsx` and `SetupModelConsent.tsx`.

use crate::{mode::Mode, talk::Talk, welcome::Welcome};
use gpui::{
    AnyElement, AppContext, Context, Entity, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, Window, div, px,
};
use gpui_component::Disableable;
use ows_api::models::{
    FeatureEnable, FeatureEnableInput, FeatureList, FeatureListInput,
    feature_enable::{Model, Use},
    feature_list::Feature,
};
use ows_ui::{
    Calls, Loaded, Named, Page, Route, Words, Workspace,
    board::{press, press_first},
    cards::block,
    open,
    parts::{
        column, empty, failed, heading, icon_button, main_head, row, toast_problem, waiting_rows,
    },
};

/// The feature that answers people, as the module declares it. Written in two: it is no text of the client.
const COPILOT: &str = concat!("copilot.", "assistant");

pub struct SetUp {
    feature: Loaded<Option<Feature>>,
    talk: Option<Entity<Talk>>,
    busy: bool,
    /// Whether it stands in the panel, which has a head of its own.
    beside: bool,
    _changed: Subscription,
}

/// The models that would hear people, once each use that is on has one.
fn proposed(feature: &Feature) -> Option<String> {
    let uses = feature.uses.iter().filter(|one| one.enabled);
    let models = uses.map(|one| one.proposal.as_ref().map(|model| model.model.clone()));
    let mut models: Vec<_> = models.collect::<Option<_>>()?;
    models.dedup();
    (!feature.withheld && !models.is_empty()).then(|| models.join(", "))
}

impl SetUp {
    pub fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let changed = cx.follow(&["models."], Self::read);
        let mut this = Self {
            feature: Loaded::Waiting,
            talk: None,
            busy: false,
            beside: false,
            _changed: changed,
        };
        this.read(cx);
        this
    }

    pub fn beside(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self::new(window, cx);
        this.beside = true;
        this
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        if !administers(cx) {
            return;
        }
        cx.call::<FeatureList>(FeatureListInput {}, |this, answer, _| {
            let found = |answer: ows_api::models::FeatureListOutput| {
                let mut all = answer.features.into_iter();
                all.find(|one| one.id == COPILOT)
            };
            this.feature.take(answer.map(found));
        });
    }

    fn enable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Some(feature)) = self.feature.ready() else {
            return;
        };
        let uses = feature.uses.iter().filter(|one| one.enabled);
        let uses = uses.map(|one| Use {
            r#use: one.id.clone(),
            model: one.proposal.as_ref().map(|model| Model {
                connection: model.connection.clone(),
                model: model.model.clone(),
            }),
            ..Default::default()
        });
        let input = FeatureEnableInput {
            feature: feature.id.clone(),
            expected_version: feature.version,
            uses: Some(uses.collect()),
        };
        self.busy = true;
        cx.call_in::<FeatureEnable>(window, input, |this, answer, window, cx| {
            this.busy = false;
            if let Err(error) = answer {
                toast_problem(&error, window, cx);
            }
            this.read(cx);
        });
        cx.notify();
    }

    fn talk(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<Talk> {
        let talk = self.talk.get_or_insert_with(|| {
            let talk = cx.new(|cx| Talk::new(Mode::SetUp, window, cx));
            let welcome = cx.new(|cx| Welcome::new(&talk, cx));
            let beside = self.beside;
            talk.update(cx, |talk, cx| {
                talk.welcome = Some(welcome.into());
                if beside {
                    talk.stand_beside(cx);
                }
            });
            talk
        });
        talk.clone()
    }

    /// Begins another conversation.
    fn again(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        icon_button("new-set-up", "add", cx.text("copilot.newConversation"))
            .on_click(cx.listener(|this, _, window, cx| {
                if let Some(talk) = this.talk.clone() {
                    talk.update(cx, |talk, cx| talk.show(None, window, cx));
                }
            }))
            .named("new-set-up")
    }

    /// What has to be done before the assistant can help.
    fn before(&self, feature: Option<&Feature>, cx: &mut Context<Self>) -> AnyElement {
        let consent = feature.and_then(proposed);
        let part = match &consent {
            Some(models) => {
                let given = [("model", models.into())];
                let about = cx.text_with("copilot.setup.help.enableAbout", &given);
                let on = press_first("enable-copilot", "copilot.setup.help.enable", cx)
                    .loading(self.busy)
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _, window, cx| this.enable(window, cx)));
                block(
                    cx.text("copilot.setup.help.enable"),
                    Some(about),
                    vec![],
                    cx,
                )
                .child(row().child(on))
            }
            None => {
                let why = feature.and_then(|one| one.availability.reason.as_ref());
                let models =
                    press("models", "copilot.setup.help.models", cx).on_click(|_, window, cx| {
                        open(Route::of(["admin", "p", "models.ai"]), window, cx)
                    });
                let title = cx.text("copilot.setup.help.missing");
                block(title, why.map(SharedString::from), vec![], cx).child(row().child(models))
            }
        };
        let part = part.relative().named("set-up-first");
        let part = column()
            .w_full()
            .max_w(px(720.))
            .mx_auto()
            .p(px(16.))
            .child(part);
        part.into_any_element()
    }
}

/// Only those who may change the organization's settings are helped with them.
pub fn administers(cx: &gpui::App) -> bool {
    Workspace::of(cx).me.administers()
}

impl Page for SetUp {
    fn go(&mut self, _: &Route, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(talk) = &self.talk {
            let composer = talk.read(cx).composer.clone();
            composer.update(cx, |composer, cx| composer.focus(window, cx));
        }
    }
    fn shown(&mut self, shown: bool, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(talk) = &self.talk {
            talk.update(cx, |talk, cx| talk.attend(shown, cx));
        }
    }
}

impl Render for SetUp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let on = matches!(self.feature.ready(), Some(Some(feature)) if feature.enabled);
        let begun = self.talk.is_some();
        let body = if !administers(cx) {
            let only = cx.text("copilot.setUp.administrators");
            empty("lock", only, None, cx).into_any_element()
        } else if on || begun {
            self.talk(window, cx).into_any_element()
        } else {
            match &self.feature {
                Loaded::Waiting => waiting_rows(4).into_any_element(),
                Loaded::Failed(error) => {
                    let again = cx.listener(|this, _, _, cx| this.read(cx));
                    failed(error, again, cx).into_any_element()
                }
                Loaded::Ready(feature) => self.before(feature.as_ref(), cx),
            }
        };
        let again = begun.then(|| self.again(cx));
        let head = (!self.beside).then(|| {
            main_head(cx)
                .child(heading(cx.text("copilot.setup.help.open")).flex_1())
                .children(again)
        });
        column()
            .size_full()
            .children(head)
            .child(div().flex_1().min_h_0().child(body))
    }
}
