//! The captions' language, over the bar: in what a person reads them, and whether they hear it as well.

use super::{
    CallView,
    room::translated::{LANGUAGES, name_of},
};
use gpui::{
    App, Context, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled, Window, div,
    px,
};
use gpui_component::Disableable;
use ows_ui::{
    Named, Paints, Words,
    parts::{column, icon_button, row, switch, symbol},
    pick::choice_button,
};

impl CallView {
    /// Why captions are not translated here, by what the server says of it.
    fn why_not_translated(&self, cx: &App) -> Option<SharedString> {
        let known = self.room.read(cx).translation.as_ref();
        let state = known.map_or("unavailable", |it| it.translation.state.as_str());
        Some(cx.text(match state {
            "ready" => return None,
            "not_enabled" => "meet.translation.off",
            "not_configured" => "meet.translation.unavailable",
            _ => "meet.translation.unavailableNow",
        }))
    }

    /// Why what is said cannot be heard in another language now.
    fn why_not_spoken(&self, cx: &App) -> Option<SharedString> {
        if self.why_not_translated(cx).is_some() {
            return Some(cx.text("meet.translation.required"));
        }
        let known = self.room.read(cx).translation.as_ref()?;
        Some(cx.text(match known.spoken_interpretation.state.as_str() {
            "ready" if known.language.is_some() => return None,
            "ready" => "meet.translation.chooseLanguageFirst",
            "not_enabled" => "meet.translation.speechOff",
            _ => "meet.translation.interpretationUnavailable",
        }))
    }

    pub(super) fn languages(&self, cx: &mut Context<Self>) -> Div {
        let paint = cx.paint();
        let room = self.room.read(cx);
        let busy = room.translating;
        let known = room.translation.as_ref();
        let language = known.and_then(|it| it.language.clone());
        let hears = known.is_some_and(|it| it.interpretation);
        let (why, silent) = (self.why_not_translated(cx), self.why_not_spoken(cx));
        let quiet = |text: SharedString| {
            div()
                .text_size(px(12.))
                .line_height(px(18.))
                .text_color(paint.on_surface_variant)
                .child(text)
        };

        let mut choices = vec![(None, cx.text("meet.translation.originalLanguage"))];
        // A language that was chosen elsewhere is among them too.
        let offered = |tag: &String| LANGUAGES.iter().any(|(known, _)| known == tag);
        let other = language.clone().filter(|tag| !offered(tag));
        choices.extend(other.map(|tag| (Some(tag.clone()), name_of(&tag).to_owned().into())));
        choices.extend(LANGUAGES.map(|(tag, name)| (Some(tag.to_owned()), name.into())));
        let room = self.room.clone();
        let chosen = move |language: Option<String>, _: &mut Window, cx: &mut App| {
            room.update(cx, |room, cx| room.translate(language, cx));
        };
        let choice = if why.is_some() && language.is_none() {
            quiet(cx.text("meet.translation.originalLanguage")).into_any_element()
        } else {
            choice_button("caption-language", &language, choices, chosen).into_any_element()
        };
        let name = cx.text("meet.translation.interpretation");
        let speaks = switch("interpretation", cx)
            .checked(hears)
            .disabled(busy || (silent.is_some() && !hears))
            .accessibility_label(name.clone())
            .on_click(cx.listener(|view, on: &bool, _, cx| {
                view.room.update(cx, |room, cx| room.interpret(*on, cx));
            }));
        let hint = silent.unwrap_or_else(|| cx.text("meet.translation.spokenHint"));
        column()
            .relative()
            .w(px(380.))
            .max_w_full()
            .p(px(16.))
            .gap(px(12.))
            .rounded(px(12.))
            .border_1()
            .border_color(paint.outline_variant)
            .bg(paint.surface)
            .text_color(paint.on_surface)
            .child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child(cx.text("meet.translation.title")),
                    )
                    .child(
                        div().relative().child(
                            icon_button("close-languages", "close", cx.text("meet.close"))
                                .on_click(cx.listener(|view, _, _, cx| view.close_card(cx)))
                                .named("close-languages"),
                        ),
                    ),
            )
            .child(
                column()
                    .gap(px(6.))
                    .child(cx.text("meet.translation.targetLanguage"))
                    .child(row().child(choice))
                    .children(why.map(quiet)),
            )
            .child(
                column()
                    .gap(px(4.))
                    .child(
                        row()
                            .gap(px(8.))
                            .child(symbol("volume_up").size(px(18.)))
                            .child(div().flex_1().child(name))
                            .child(div().relative().child(speaks).named(if hears {
                                "interpretation on"
                            } else {
                                "interpretation off"
                            })),
                    )
                    .child(quiet(hint)),
            )
            .child(quiet(cx.text("meet.translation.transcriptNote")))
            .named("languages")
    }
}
