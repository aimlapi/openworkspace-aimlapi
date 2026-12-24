//! What the others say, spoken in the language this person chose: one piece after the other, for them alone. Nothing of
//! it is sent into the call.

use super::Room;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use futures_channel::oneshot;
use gpui::{Context, Task};
use ows_calls::{contract::Interpretation, engine::Sound};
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
        let speaker = self.own.chosen.speaker.clone();
        self.interpreter.plays = Some(cx.spawn(async move |room, cx| {
            let (over, ended) = oneshot::channel();
            let over = Mutex::new(Some(over));
            let told = Box::new(move |()| {
                let over = over.lock().ok().and_then(|mut over| over.take());
                let _ = over.map(|over| over.send(()));
            });
            let started = ows_ui::work::aside(move || {
                let sound = sound_of(&next.media_type, &next.audio)?;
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

/// The samples of a file a speech model made: MP3, or WAV with plain samples of 16 bits.
fn sound_of(kind: &str, audio: &str) -> Option<Sound> {
    let file = STANDARD.decode(audio).ok()?;
    if file.starts_with(b"RIFF") {
        return wav(&file);
    }
    if !matches!(kind, "audio/mpeg" | "audio/mp3") {
        return None;
    }
    let song = nanomp3::decode_all::<i16>(&file);
    let channels = song.channels?.num().into();
    (!song.samples.is_empty()).then(|| Sound {
        rate: song.sample_rate,
        samples: mixed(&song.samples, channels),
    })
}

fn wav(file: &[u8]) -> Option<Sound> {
    let short = |at: usize| Some(u16::from_le_bytes(file.get(at..at + 2)?.try_into().ok()?));
    let long = |at: usize| Some(u32::from_le_bytes(file.get(at..at + 4)?.try_into().ok()?));
    let (mut at, mut form) = (12, None);
    loop {
        let (name, size, from) = (file.get(at..at + 4)?, long(at + 4)? as usize, at + 8);
        if name == b"fmt " {
            let plain = short(from)? == 1 && short(from + 14)? == 16;
            form = plain.then_some((usize::from(short(from + 2)?), long(from + 4)?));
        } else if name == b"data" {
            let (channels, rate) = form.filter(|(channels, rate)| *channels > 0 && *rate > 0)?;
            // Who writes while it is made may leave the size open: what is there is what plays.
            let data = &file[from..from.saturating_add(size).min(file.len())];
            let samples = data.as_chunks().0.iter().map(|it| i16::from_le_bytes(*it));
            return Some(Sound {
                rate,
                samples: mixed(&samples.collect::<Vec<_>>(), channels),
            });
        }
        at = from.checked_add(size)?.checked_add(size % 2)?;
    }
}

/// All channels as one.
fn mixed(samples: &[i16], channels: usize) -> Vec<i16> {
    let one = |all: &[i16]| {
        let sum: i32 = all.iter().map(|it| i32::from(*it)).sum();
        (sum / channels as i32) as i16
    };
    samples.chunks_exact(channels).map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(channels: u16, samples: &[i16]) -> Vec<u8> {
        let size = samples.len() as u32 * 2;
        let mut file = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        file.extend(16_u32.to_le_bytes());
        file.extend(1_u16.to_le_bytes());
        file.extend(channels.to_le_bytes());
        file.extend(24_000_u32.to_le_bytes());
        file.extend((48_000 * u32::from(channels)).to_le_bytes());
        file.extend((2 * channels).to_le_bytes());
        file.extend(16_u16.to_le_bytes());
        file.extend(b"data");
        file.extend(size.to_le_bytes());
        file.extend(samples.iter().flat_map(|it| it.to_le_bytes()));
        file
    }

    #[test]
    fn a_wav_file_is_read_and_its_channels_are_one() {
        let read = |file: &[u8]| sound_of("audio/wav", &STANDARD.encode(file));
        let sound = read(&file(1, &[1, -2, 3])).unwrap();
        assert_eq!((sound.rate, sound.samples), (24_000, vec![1, -2, 3]));
        let sound = read(&file(2, &[100, 300, -100, -300])).unwrap();
        assert_eq!(sound.samples, [200, -200]);
        let whole = file(1, &[1, 2, 3]);
        for end in 0..whole.len() {
            // Cut off anywhere it is read as far as it goes, or not at all.
            let _ = read(&whole[..end]);
        }
    }

    #[test]
    fn what_is_no_sound_is_not_played() {
        for (kind, file) in [("audio/mpeg", &b"words"[..]), ("audio/ogg", b"OggS")] {
            assert_eq!(sound_of(kind, &STANDARD.encode(file)), None, "{kind}");
        }
        assert_eq!(sound_of("audio/mpeg", "not base64"), None);
    }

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
