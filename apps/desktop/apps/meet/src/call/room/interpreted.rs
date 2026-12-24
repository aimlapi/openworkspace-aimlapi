//! What the others say, spoken in the language this person chose: one piece after the other, for them alone. Nothing of
//! it is sent into the call.

use super::Room;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use futures_channel::oneshot;
use gpui::{Context, Task};
use ows_calls::{contract::Interpretation, engine::Sound};
use ows_ui::voice::{Reader, Samples};
use std::{
    collections::{HashSet, VecDeque},
    sync::Mutex,
};

/// More than this many waiting are too old to be of use: the oldest is left out.
const WAITING: usize = 20;

#[derive(Default)]
pub(super) struct Interpreter {
    /// The captions that were spoken or wait for it: a message may come twice.
    known: HashSet<(String, String)>,
    waiting: VecDeque<Interpretation>,
    /// The one that is heard now, until this is dropped.
    plays: Option<Task<()>>,
}

impl Interpreter {
    fn take(&mut self, next: Interpretation) {
        let name = (next.caption_id.clone(), next.language.clone());
        if self.known.insert(name) {
            self.waiting.push_back(next);
        }
        if self.waiting.len() > WAITING {
            self.waiting.pop_front();
        }
    }
}

impl Room {
    pub(super) fn hear_interpretation(&mut self, next: Interpretation, cx: &mut Context<Self>) {
        let wanted = self.translation.as_ref();
        if wanted.is_some_and(|it| it.interpretation) {
            self.interpreter.take(next);
            self.speak_next(cx);
        }
    }

    fn speak_next(&mut self, cx: &mut Context<Self>) {
        if self.interpreter.plays.is_some() {
            return;
        }
        let Some(next) = self.interpreter.waiting.pop_front() else {
            return;
        };
        let Some(engine) = super::super::library(cx) else {
            return;
        };
        let (reads, speaker) = (Reader::of(cx), self.own.chosen.speaker.clone());
        self.interpreter.plays = Some(cx.spawn(async move |room, cx| {
            let (over, ended) = oneshot::channel();
            let over = Mutex::new(Some(over));
            let told = Box::new(move |()| {
                let over = over.lock().ok().and_then(|mut over| over.take());
                let _ = over.map(|over| over.send(()));
            });
            let started = ows_ui::work::aside(move || {
                let file = STANDARD.decode(&next.audio).ok()?;
                let Samples { rate, values } = reads.read(&next.media_type, &file)?;
                let sound = Sound {
                    rate,
                    samples: values,
                };
                engine.say(sound, speaker.as_deref(), told).ok()
            });
            match started.await {
                // Dropping what was answered would end it.
                Ok(Some(_plays)) => drop(ended.await),
                _ => eprintln!("an interpretation could not be played"),
            }
            let _ = room.update(cx, |room, cx| {
                room.interpreter.plays = None;
                room.speak_next(cx);
            });
        }));
    }

    /// Ends what is heard, and forgets what would have followed.
    pub(super) fn interpret_no_more(&mut self) {
        self.interpreter.waiting.clear();
        self.interpreter.plays = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_that_comes_twice_is_spoken_once_and_the_oldest_waits_no_longer() {
        let said = |id: usize| Interpretation {
            caption_id: id.to_string(),
            language: "de".into(),
            ..Default::default()
        };
        let mut interpreter = Interpreter::default();
        interpreter.take(said(0));
        interpreter.take(said(0));
        assert_eq!(interpreter.waiting.len(), 1);
        (1..=WAITING).for_each(|id| interpreter.take(said(id)));
        assert_eq!(interpreter.waiting.len(), WAITING);
        assert_eq!(interpreter.waiting[0].caption_id, "1");
    }
}
