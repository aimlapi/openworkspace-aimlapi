//! A call that is not there, for pictures of how one looks (`tests/looks.rs`): nothing of it is asked of a server, and
//! no microphone and no camera is opened.

use super::{Room, Stand};
use gpui::{Context, Subscription, Task};
use ows_calls::{
    contract::{Caption, Producer, Source},
    local::Held,
    session::{Phase, Remote},
    stand_in::Moving,
};
use serde_json::Value;
use std::sync::Arc;

/// What is sent in it: by whom, what, and for a picture its colour.
pub type Sent<'a> = (&'a str, Source, Option<[u8; 3]>);

impl Room {
    /// Puts the room where a call would have brought it. `joined` and `roster` are what the server would have
    /// answered.
    pub fn pretend(
        &mut self,
        stand: Stand,
        joined: Value,
        roster: Value,
        sent: &[Sent],
        cx: &mut Context<Self>,
    ) {
        // Nothing is read again: the server knows no such call.
        self._ticks = Task::ready(());
        self._followed = [(); 2].map(|()| Subscription::new(|| {}));
        self.reading = true;
        self.stand = stand;
        self.joined = serde_json::from_value(joined).ok();
        self.roster = serde_json::from_value(roster).ok();
        self.complete = true;
        self.media.phase = Phase::Live;
        self.media.remote.clear();
        self.own.tracks.clear();
        self.own.camera = Held::Off;
        self.own.microphone = Held::Off;
        let you = self.you().to_owned();
        self.media.producers = sent
            .iter()
            .enumerate()
            .map(|(at, (participant, source, _))| Producer {
                id: format!("sent {at}"),
                participant: (*participant).to_owned(),
                endpoint: String::new(),
                source: *source,
                kind: source.kind(),
                paused: false,
            })
            .collect();
        for (producer, (participant, source, colour)) in self.media.producers.iter().zip(sent) {
            let track = match (source, colour) {
                (Source::Screen, _) => Moving::screen(),
                (Source::Camera, Some(colour)) => Moving::camera(*colour),
                _ => Moving::sound(),
            };
            if *participant != you {
                self.media.remote.push(Remote {
                    producer: producer.clone(),
                    track: Some(track),
                    problem: None,
                });
                continue;
            }
            match source {
                Source::Camera => self.own.camera = Held::On,
                Source::Microphone => self.own.microphone = Held::On,
                _ => {}
            }
            self.own.tracks.insert(*source, track as Arc<_>);
        }
        cx.notify();
    }

    /// Somebody speaks, and what they say is written under the pictures.
    pub fn pretend_speech(&mut self, participant: &str, said: &str, cx: &mut Context<Self>) {
        self.speaking.insert(participant.to_owned());
        self.captions_on = true;
        let caption = Caption {
            id: said.to_owned(),
            participant: participant.to_owned(),
            text: said.to_owned(),
            whole: true,
            ..Caption::default()
        };
        self.captions.add(caption, self.began.elapsed());
        cx.notify();
    }
}
