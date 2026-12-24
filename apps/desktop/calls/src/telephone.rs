//! A call to a telephone, as the media library makes it: one sound each way, on a connection of its own. It is
//! described once and with every way to reach this computer, because the service between here and the telephone network
//! answers once.

use crate::{
    contract::IceServer,
    engine::{Failure, Later, Statistics, Track},
    sdp::Description,
};
use std::sync::Arc;

/// What a telephone call starts with.
pub struct Wish {
    pub servers: Vec<IceServer>,
    pub microphone: Arc<dyn Track>,
    /// The formats the line may have, the one that is wanted first.
    pub formats: Vec<String>,
}

pub trait Telephone: Send + Sync {
    /// What this side offers, with the ways to reach it that were found within a few seconds.
    fn offer(&self) -> Later<String>;
    fn answered(&self, answer: &str) -> Later<()>;
    /// Speaks from another microphone.
    fn speak(&self, microphone: Arc<dyn Track>) -> Result<(), Failure>;
    /// Sends the two tones of a key in place of the microphone, after those of the keys before it.
    fn press(&self, key: char) -> Result<(), Failure>;
    fn statistics(&self) -> Later<Statistics>;
    fn close(&self);
}

/// The formats a line may have, by its setting: one, or `auto` for those every telephone knows and then the others
/// (`platform/core/src/phone.ts`).
pub fn formats(setting: &str) -> Vec<String> {
    let all = match setting {
        "auto" => vec!["pcmu", "pcma", "g722", "opus"],
        one => vec![one],
    };
    all.into_iter().map(str::to_owned).collect()
}

/// The format an answer chose, as `pcmu`. The first one named is the one that is sent.
pub fn chosen(answer: &str) -> Option<String> {
    let description = Description::read(answer);
    let sound = description.sections.iter();
    let sound = sound.into_iter().find(|section| section.kind == "audio")?;
    sound.first_format()
}

/// The notes of a key, a low one and a high one (ITU-T Q.23).
pub fn tones(key: char) -> Option<(f32, f32)> {
    let at = "123A456B789C*0#D".find(key)?;
    Some((
        [697., 770., 852., 941.][at / 4],
        [1209., 1336., 1477., 1633.][at % 4],
    ))
}

/// Whether the notes of a key come through a format as they are. One that is made for speech bends them, and what
/// listens for a key at the other end may miss it.
pub fn carries_tones(format: &str) -> bool {
    matches!(format, "pcmu" | "pcma" | "g722")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_says_what_is_sent() {
        let answer = |formats: &str, lines: &str| {
            format!("v=0\r\nm=audio 9 UDP/TLS/RTP/SAVPF {formats}\r\n{lines}a=mid:0\r\n")
        };
        assert_eq!(chosen(&answer("8 101", "")).as_deref(), Some("pcma"));
        let named = "a=rtpmap:0 PCMU/8000\r\na=rtpmap:111 opus/48000/2\r\n";
        assert_eq!(chosen(&answer("111 0", named)).as_deref(), Some("opus"));
        assert_eq!(chosen(&answer("0", named)).as_deref(), Some("pcmu"));
        assert_eq!(chosen(&answer("97", named)), None);
        assert_eq!(chosen("v=0\r\n"), None);
    }

    #[test]
    fn every_key_has_two_notes() {
        assert_eq!(tones('1'), Some((697., 1209.)));
        assert_eq!(tones('5'), Some((770., 1336.)));
        assert_eq!(tones('*'), Some((941., 1209.)));
        assert_eq!(tones('#'), Some((941., 1477.)));
        assert_eq!(tones('+'), None);
    }

    #[test]
    fn a_line_has_one_format_or_any() {
        assert_eq!(formats("auto").len(), 4);
        assert_eq!(formats("pcma"), ["pcma"]);
        let clear: Vec<_> = formats("auto")
            .into_iter()
            .filter(|format| carries_tones(format))
            .collect();
        assert_eq!(clear, ["pcmu", "pcma", "g722"]);
    }
}
