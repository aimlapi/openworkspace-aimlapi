//! The language a person reads the captions in, which is theirs alone: nobody else's captions change with it, and the
//! transcript keeps what was said as it was said.

use super::Room;
use gpui::Context;
use ows_api::meet::{
    CaptionsList, CaptionsListInput, TranslationCaptions, TranslationCaptionsInput, TranslationGet,
    TranslationGetInput, TranslationSet, TranslationSetInput, captions_list::Caption as Said,
};
use ows_calls::contract::{Caption, Translation};
use ows_ui::{Calls as _, Words};

/// `LIVE_TRANSLATION_LANGUAGES` of `platform/core/src/call-translation.ts`, each by its name in itself.
pub const LANGUAGES: [(&str, &str); 14] = [
    ("en", "English"),
    ("zh-CN", "\u{4e2d}\u{6587}\u{ff08}\u{7b80}\u{4f53}\u{ff09}"),
    ("zh-TW", "\u{4e2d}\u{6587}\u{ff08}\u{7e41}\u{9ad4}\u{ff09}"),
    ("es", "Espa\u{f1}ol"),
    ("fr", "Fran\u{e7}ais"),
    ("de", "Deutsch"),
    ("ja", "\u{65e5}\u{672c}\u{8a9e}"),
    ("ko", "\u{d55c}\u{ad6d}\u{c5b4}"),
    ("pt-BR", "Portugu\u{ea}s"),
    ("ar", "\u{627}\u{644}\u{639}\u{631}\u{628}\u{64a}\u{629}"),
    ("hi", "\u{939}\u{93f}\u{928}\u{94d}\u{926}\u{940}"),
    ("it", "Italiano"),
    ("ru", "\u{420}\u{443}\u{441}\u{441}\u{43a}\u{438}\u{439}"),
    ("nl", "Nederlands"),
];

/// A language's name in itself, or its tag where it is none of those offered.
pub fn name_of(tag: &str) -> &str {
    let exact = LANGUAGES
        .iter()
        .find(|(known, _)| known.eq_ignore_ascii_case(tag));
    let base = tag.split('-').next().unwrap_or(tag);
    let near = || {
        LANGUAGES
            .iter()
            .find(|(known, _)| known.eq_ignore_ascii_case(base))
    };
    exact.or_else(near).map_or(tag, |(_, name)| name)
}

/// A caption the server was asked for, as the live ones are.
pub(super) fn told(said: Said) -> Caption {
    Caption {
        id: said.id,
        participant: said.participant,
        by_agent: said.by_agent.unwrap_or_default(),
        text: said.text,
        whole: said.r#final,
        translation: said.translation.map(|it| Translation {
            language: it.language,
            text: it.text,
        }),
        start_at: said.start_at,
        end_at: said.end_at,
    }
}

impl Room {
    pub fn read_translation(&mut self, cx: &mut Context<Self>) {
        let Some(call) = self.id().map(str::to_owned) else {
            return;
        };
        cx.call::<TranslationGet>(TranslationGetInput { call }, |room, answer, _| {
            // Where it is not offered at all nothing is said of it.
            if let Ok(answer) = answer {
                if !answer.interpretation {
                    room.interpret_no_more();
                }
                room.translation = Some(answer);
            }
        });
    }

    /// Reads the captions in another language from now on, or as they were spoken.
    pub fn translate(&mut self, language: Option<String>, cx: &mut Context<Self>) {
        self.set_translation(Some(language), None, cx);
    }

    /// Hears what is said in the chosen language as well, or no longer.
    pub fn interpret(&mut self, on: bool, cx: &mut Context<Self>) {
        self.set_translation(None, Some(on), cx);
    }

    fn set_translation(
        &mut self,
        language: Option<Option<String>>,
        interpretation: Option<bool>,
        cx: &mut Context<Self>,
    ) {
        let Some(call) = self.id().map(str::to_owned) else {
            return;
        };
        let input = TranslationSetInput {
            call,
            language: language.clone(),
            interpretation,
        };
        self.translating = true;
        cx.call::<TranslationSet>(input, move |room, answer, cx| {
            room.translating = false;
            match answer {
                Ok(_) => {
                    room.read_translation(cx);
                    if let Some(language) = language {
                        room.translate_shown(language, cx);
                    }
                }
                Err(error) => room.problem = Some(cx.problem(&error)),
            }
        });
        cx.notify();
    }

    /// What is shown already changes its language at once.
    fn translate_shown(&mut self, language: Option<String>, cx: &mut Context<Self>) {
        let (Some(call), true) = (self.id().map(str::to_owned), self.captions_on) else {
            return;
        };
        let shown: Vec<_> = self.captions.lines().map(|line| line.id.clone()).collect();
        let take = move |room: &mut Self, captions: Vec<Said>| {
            for said in captions.into_iter().filter(|it| shown.contains(&it.id)) {
                room.captions.add(told(said), room.began.elapsed());
            }
        };
        if language.is_some() {
            let input = TranslationCaptionsInput {
                call,
                language,
                ..Default::default()
            };
            cx.call::<TranslationCaptions>(input, move |room, answer, _| {
                take(room, answer.map(|it| it.captions).unwrap_or_default());
            });
        } else {
            let input = CaptionsListInput {
                call,
                after: None,
                limit: None,
            };
            cx.call::<CaptionsList>(input, move |room, answer, _| {
                take(room, answer.map(|it| it.captions).unwrap_or_default());
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_is_called_as_its_speakers_call_it() {
        assert_eq!(name_of("pt-BR"), "Portugu\u{ea}s");
        assert_eq!(name_of("fr-CA"), "Fran\u{e7}ais");
        assert_eq!(name_of("sv"), "sv");
    }
}
