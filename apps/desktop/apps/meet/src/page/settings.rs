//! The person's own settings for their calls: what the workspace does with their microphone and camera, and how fine
//! a recording they start is. The page keeps the same ones, and the call reads them.

use gpui::{
    AnyElement, Context, IntoElement, ParentElement, Render, Styled, Subscription, Window, div, px,
};
use gpui_component::scroll::ScrollableElement;
use ows_api::meet::{
    PreferencesGet, PreferencesGetInput, PreferencesUpdate, PreferencesUpdateInput,
    preferences_get::Preferences,
};
use ows_ui::{
    Calls, Loaded, Named, Words,
    parts::{column, failed, heading, main_head, quiet, switch, toast_problem, waiting_rows},
    pick::small_choice_button,
    pieces::{choice, ground, group, page},
};

const TOUCH_UP: [&str; 3] = ["off", "subtle", "smooth"];
pub const QUALITIES: [&str; 3] = ["standard", "high", "screen_hd"];

pub struct Settings {
    kept: Loaded<Preferences>,
    _followed: Subscription,
}

impl Settings {
    pub fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            kept: Loaded::Waiting,
            _followed: cx.follow(&["meet.preferences."], Self::read),
        };
        this.read(cx);
        this
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        cx.read::<PreferencesGet>("", PreferencesGetInput {}, |this, answer, _| {
            this.kept.take(answer.map(|answer| answer.preferences));
        });
    }

    fn change(
        &mut self,
        input: PreferencesUpdateInput,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.call_in::<PreferencesUpdate>(window, input, |this, answer, window, cx| match answer {
            Ok(answer) => this.kept = Loaded::Ready(answer.preferences),
            Err(error) => {
                toast_problem(&error, window, cx);
                this.read(cx);
            }
        });
    }

    fn draw(&self, kept: &Preferences, cx: &mut Context<Self>) -> impl IntoElement {
        let (this, that) = (cx.entity(), cx.entity());
        let touch_ups = TOUCH_UP.map(|choice| {
            let label = cx.text(&format!("meet.enhance.appearance.{choice}"));
            (choice.to_owned(), label)
        });
        let qualities = QUALITIES.map(|choice| {
            let label = cx.text(&format!("meet.recording.quality.{choice}"));
            (choice.to_owned(), label)
        });
        let noise = Self::draw_switch(
            "noise",
            "meet.devices.noise",
            kept.noise_suppression,
            |on| PreferencesUpdateInput {
                noise_suppression: Some(on),
                ..Default::default()
            },
            cx,
        );
        let studio = Self::draw_switch(
            "studio",
            "meet.enhance.studioSound",
            kept.studio_sound,
            |on| PreferencesUpdateInput {
                studio_sound: Some(on),
                ..Default::default()
            },
            cx,
        );
        let lighting = Self::draw_switch(
            "lighting",
            "meet.enhance.lighting",
            kept.lighting_adjustment,
            |on| PreferencesUpdateInput {
                lighting_adjustment: Some(on),
                ..Default::default()
            },
            cx,
        );
        let touch_up = small_choice_button(
            "touch-up",
            &kept.appearance_touch_up,
            touch_ups.into(),
            move |choice, window, cx| {
                this.update(cx, |this, cx| {
                    let input = PreferencesUpdateInput {
                        appearance_touch_up: Some(choice),
                        ..Default::default()
                    };
                    this.change(input, window, cx);
                });
            },
        );
        let quality = small_choice_button(
            "quality",
            &kept.recording_quality,
            qualities.into(),
            move |choice, window, cx| {
                that.update(cx, |this, cx| {
                    let input = PreferencesUpdateInput {
                        recording_quality: Some(choice),
                        ..Default::default()
                    };
                    this.change(input, window, cx);
                });
            },
        );
        let touch_up = choice(cx.text("meet.enhance.appearance"), None, touch_up, cx);
        let quality = choice(cx.text("meet.recording.qualityLabel"), None, quality, cx);
        let audio = vec![noise, studio];
        let video = vec![
            lighting,
            touch_up.into_any_element(),
            quality.into_any_element(),
        ];
        page(640.)
            .gap(px(24.))
            .child(quiet(cx.text("meet.settings.lead"), cx))
            .child(group(Some(cx.text("meet.settings.audio")), audio, cx))
            .child(group(Some(cx.text("meet.settings.video")), video, cx))
    }

    /// One thing that is on or off in every call.
    fn draw_switch(
        id: &'static str,
        label: &str,
        on: bool,
        input: impl Fn(bool) -> PreferencesUpdateInput + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = cx.text(label);
        let control = switch(id, cx)
            .checked(on)
            .accessibility_label(label.clone())
            .on_click(cx.listener(move |this, on: &bool, window, cx| {
                this.change(input(*on), window, cx);
            }));
        let control = div().relative().named(id).child(control);
        choice(label, None, control, cx).into_any_element()
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.kept {
            Loaded::Waiting => waiting_rows(5).into_any_element(),
            Loaded::Failed(error) => {
                failed(error, cx.listener(|this, _, _, cx| this.read(cx)), cx).into_any_element()
            }
            Loaded::Ready(kept) => self.draw(&kept.clone(), cx).into_any_element(),
        };
        column()
            .size_full()
            .child(main_head(cx).child(heading(cx.text("meet.settings.title"))))
            .child(ground(cx).child(column().size_full().overflow_y_scrollbar().child(body)))
    }
}
