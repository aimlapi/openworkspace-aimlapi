//! A connection for a call to a telephone: the microphone one way, the other person the other way.

use super::{
    audio::Hold,
    connection::{self, failed, theirs},
    own::{self, PIECE},
};
use libwebrtc::{
    MediaType,
    media_stream_track::MediaStreamTrack,
    peer_connection::{IceGatheringState, OfferOptions, PeerConnection},
    peer_connection_factory::{ContinualGatheringPolicy, PeerConnectionFactory},
    rtp_sender::RtpSender,
    rtp_transceiver::{RtpTransceiverDirection, RtpTransceiverInit},
    session_description::{SdpType, SessionDescription},
};
use ows_calls::{
    engine::{Failure, Later, State, Statistics, Tell, Track},
    telephone::{Telephone, Wish, tones},
};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

/// How long ways to reach this computer are looked for. A relay that does not answer holds up nobody longer.
const PATIENCE: Duration = Duration::from_millis(3500);
/// How long a key sounds and how long it is quiet after it, in pieces of ten milliseconds, as a browser does it.
const KEY: (u32, u32) = (10, 7);
const LOUD: f32 = 0.25;

pub struct Line {
    peer: PeerConnection,
    mouth: Arc<Mouth>,
    /// The speaker, for as long as there is a connection.
    hold: Mutex<Option<Hold>>,
}

/// What is sent: the microphone, or the notes of keys that were pressed.
struct Mouth {
    factory: PeerConnectionFactory,
    sender: RtpSender,
    now: Mutex<Speaks>,
}
struct Speaks {
    microphone: Arc<dyn Track>,
    keys: VecDeque<(f32, f32)>,
    /// Whether keys are being played, which goes on until there are none left.
    plays: bool,
}

impl Line {
    pub fn new(
        factory: &PeerConnectionFactory,
        hold: Hold,
        wish: &Wish,
        told: Tell<State>,
    ) -> Result<Self, Failure> {
        let known = factory.get_rtp_sender_capabilities(MediaType::Audio).codecs;
        let formats = wish.formats.iter().flat_map(|format| {
            let name = format!("audio/{format}");
            let own = known.iter();
            own.filter(move |codec| codec.mime_type.eq_ignore_ascii_case(&name))
        });
        let formats: Vec<_> = formats.cloned().collect();
        if formats.is_empty() {
            return Err(Failure::Unsupported);
        }
        let microphone = theirs(&*wish.microphone)?;
        let mut settings = connection::configuration(&wish.servers, false);
        // This side is described once: a way that is found later could not be told to anybody.
        settings.continual_gathering_policy = ContinualGatheringPolicy::GatherOnce;
        let peer = factory.create_peer_connection(settings).map_err(failed)?;
        connection::tell(&peer, told);
        let init = RtpTransceiverInit {
            direction: RtpTransceiverDirection::SendRecv,
            stream_ids: vec!["telephone".into()],
            send_encodings: vec![],
        };
        let section = peer.add_transceiver(microphone, init).map_err(failed)?;
        section.set_codec_preferences(formats).map_err(failed)?;
        Ok(Self {
            peer,
            mouth: Arc::new(Mouth {
                factory: factory.clone(),
                sender: section.sender(),
                now: Mutex::new(Speaks {
                    microphone: wish.microphone.clone(),
                    keys: VecDeque::new(),
                    plays: false,
                }),
            }),
            hold: Mutex::new(Some(hold)),
        })
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        self.close();
    }
}

impl Telephone for Line {
    fn offer(&self) -> Later<String> {
        let peer = self.peer.clone();
        Box::pin(async move {
            // By itself the library offers to speak, and not to hear anybody.
            let both = OfferOptions {
                offer_to_receive_audio: None,
                ..OfferOptions::default()
            };
            let offer = peer.create_offer(both).await;
            let offer = offer.map_err(failed)?;
            let (tell, told) = mpsc::channel();
            let over = tell.clone();
            peer.on_ice_candidate(Some(Box::new(move |way| {
                let _ = tell.send(Some(way.candidate()));
            })));
            peer.on_ice_gathering_state_change(Some(Box::new(move |state| {
                if matches!(state, IceGatheringState::Complete) {
                    let _ = over.send(None);
                }
            })));
            let text = offer.to_string();
            peer.set_local_description(offer).await.map_err(failed)?;
            super::apart("call-ways", move || Ok(reached(text, &told))).await
        })
    }

    fn answered(&self, answer: &str) -> Later<()> {
        let answer = SessionDescription::parse(answer, SdpType::Answer).map_err(failed);
        let peer = self.peer.clone();
        Box::pin(async move { peer.set_remote_description(answer?).await.map_err(failed) })
    }

    fn speak(&self, microphone: Arc<dyn Track>) -> Result<(), Failure> {
        let track = theirs(&*microphone)?;
        let mut now = self.mouth.now.lock().unwrap();
        now.microphone = microphone;
        // Keys that are being played give the word back to it.
        if now.plays {
            return Ok(());
        }
        self.mouth.sender.set_track(Some(track)).map_err(failed)
    }

    fn press(&self, key: char) -> Result<(), Failure> {
        let notes = tones(key).ok_or(Failure::Unsupported)?;
        {
            let mut now = self.mouth.now.lock().unwrap();
            now.keys.push_back(notes);
            if std::mem::replace(&mut now.plays, true) {
                return Ok(());
            }
        }
        let mouth = self.mouth.clone();
        let thread = std::thread::Builder::new().name("call-keys".into());
        if let Err(error) = thread.spawn(move || mouth.play()) {
            let mut now = self.mouth.now.lock().unwrap();
            now.keys.clear();
            now.plays = false;
            return Err(failed(error));
        }
        Ok(())
    }

    fn statistics(&self) -> Later<Statistics> {
        let peer = self.peer.clone();
        Box::pin(async move {
            let rows = peer.get_stats().await.map_err(failed)?;
            Ok(connection::statistics(&rows))
        })
    }

    fn close(&self) {
        let hold = self.hold.lock().unwrap().take();
        if hold.is_some() {
            self.peer.close();
        }
    }
}

/// An offer with the ways to reach this computer, as they are found. It has one section, so they stand at its end.
fn reached(mut offer: String, found: &mpsc::Receiver<Option<String>>) -> String {
    let until = Instant::now() + PATIENCE;
    let next = || found.recv_timeout(until.saturating_duration_since(Instant::now()));
    while let Ok(Some(way)) = next() {
        offer.push_str(&format!("a={way}\r\n"));
    }
    offer + "a=end-of-candidates\r\n"
}

impl Mouth {
    /// Plays the keys there are, and gives the word back to the microphone.
    fn play(&self) {
        let source = own::source();
        let track = super::sound(&self.factory, source.clone());
        self.send(track);
        let (began, mut pieces) = (Instant::now(), 0);
        while let Some((low, high)) = self.next() {
            for piece in 0..KEY.0 + KEY.1 {
                let loud = if piece < KEY.0 { LOUD } else { 0. };
                let frame = own::tones(&[low, high], loud, pieces * 480);
                let _ = super::wait(source.capture_frame(&frame));
                pieces += 1;
                let next = began + PIECE * pieces;
                std::thread::sleep(next.saturating_duration_since(Instant::now()));
            }
        }
    }

    fn next(&self) -> Option<(f32, f32)> {
        let mut now = self.now.lock().unwrap();
        let key = now.keys.pop_front();
        if key.is_none() {
            now.plays = false;
            if let Ok(microphone) = theirs(&*now.microphone) {
                self.send(microphone);
            }
        }
        key
    }

    fn send(&self, track: MediaStreamTrack) {
        if let Err(error) = self.sender.set_track(Some(track)) {
            eprintln!("telephone: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ows_calls::engine::Microphone;

    #[test]
    fn an_offer_is_to_speak_and_to_hear() {
        let engine = crate::pretended([0, 0, 0], 440.);
        let microphone = engine.microphone(Microphone::default());
        let wish = Wish {
            servers: vec![],
            microphone: super::super::wait(microphone).unwrap(),
            formats: vec!["PCMU".into()],
        };
        let line = engine.telephone(wish, Box::new(|_| {})).unwrap();
        let offer = super::super::wait(line.offer()).unwrap();
        assert!(offer.contains("a=sendrecv"), "{offer}");
    }

    #[test]
    fn an_offer_names_every_way_that_was_found() {
        let (tell, told) = mpsc::channel();
        for way in ["candidate:1 1 udp 1 192.0.2.1 5000 typ host", "candidate:2"] {
            tell.send(Some(way.to_owned())).unwrap();
        }
        tell.send(None).unwrap();
        let offer = reached("v=0\r\nm=audio 9 X 0\r\n".into(), &told);
        let lines: Vec<_> = offer.lines().collect();
        assert_eq!(lines[2], "a=candidate:1 1 udp 1 192.0.2.1 5000 typ host");
        assert_eq!(lines[3..], ["a=candidate:2", "a=end-of-candidates"]);
        // Where nobody says that this was all, it is what there was when the library went.
        drop(tell);
        assert!(reached(String::new(), &told).starts_with("a=end"));
    }
}
