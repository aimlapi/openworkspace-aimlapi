//! What a person says, becoming text while they speak: a voice session of the workspace (platform/core/src/voice.ts).
//! The workspace's speech model hears it. The page can also use the recognizer of its browser, which has no counterpart
//! here, so this client offers none and the workspace says whether there is a model instead.

use crate::{
    Api, CallError,
    api::Refused,
    socket::{Conversation, Heard, converse},
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::{
    collections::BTreeMap,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const SESSIONS: &str = "/workspace-api/models/voice/sessions";
const ROUTE: &str = "/workspace-api/models/voice";
const PROTOCOLS: &[&str] = &["open-workspace.voice.v1"];
/// How many values a second the workspace takes.
pub const RATE: usize = 16_000;
/// A tenth of a second, the most one message brings.
const PIECE: usize = RATE / 10;
/// How long the workspace has to get ready, which is also how much it lets one say before.
const START: Duration = Duration::from_secs(5);
/// How long it has for the last words.
const LAST: Duration = Duration::from_secs(30);

/// What is asked of the workspace. It needs no more than the use, such as `chat.voice`.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Asked {
    #[serde(rename = "use")]
    pub what: String,
    /// The language spoken, where it is not the one the person set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// Names and terms that are likely to be said.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hints: Vec<String>,
}

/// The session the workspace granted.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct Session {
    engine: String,
    ticket: String,
    pub language: String,
    /// The longest one may speak.
    pub max_seconds: f64,
    /// The silence that ends it, or 0 where none does.
    pub silence_seconds: f64,
    /// `send` or `review`: what finishing does unless the person says otherwise.
    pub ending: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Told {
    /// The workspace hears what is said, and what was said since the beginning.
    Listens(Session),
    /// The words so far.
    Words(String),
    /// All of it. Nothing comes after.
    Done(String),
    /// Nothing comes after. The words so far are what there is.
    Failed(CallError),
}

/// Somebody who is listened to. Dropping it forgets what was said.
pub struct Speaker(mpsc::Sender<Do>);
impl Speaker {
    /// Hands on 16-bit values of one channel at [`RATE`].
    pub fn say(&self, values: Vec<i16>) {
        let _ = self.0.send(Do::Say(values));
    }
    /// Asks for the last words. `sends` is what becomes of them, which the audit keeps.
    pub fn stop(&self, sends: bool) {
        let _ = self.0.send(Do::Stop(sends));
    }
}
impl Drop for Speaker {
    fn drop(&mut self) {
        let _ = self.0.send(Do::Forget);
    }
}

enum Do {
    Say(Vec<i16>),
    Stop(bool),
    Forget,
    Hear(Heard),
}

/// Asks the workspace to listen, on a thread of its own. One may speak at once: what is said before the workspace is
/// ready is kept until then.
pub fn listen(api: Api, asked: Asked, tell: impl FnMut(Told) + Send + 'static) -> Speaker {
    let (say, said) = mpsc::channel();
    let heard = say.clone();
    thread::Builder::new()
        .name("dictation".into())
        .spawn(move || {
            let mut tell = tell;
            let last = match hear(&api, &asked, heard, &said, &mut tell) {
                Ok(Some(text)) => Told::Done(text),
                Ok(None) => return,
                Err(error) => Told::Failed(error),
            };
            tell(last);
        })
        .expect("a thread starts");
    Speaker(say)
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
enum Said {
    Ready,
    Partial {
        segment: u64,
        text: String,
    },
    Final {
        segment: u64,
        text: String,
    },
    Done {
        text: String,
    },
    Error {
        code: String,
        message: String,
    },
    #[serde(other)]
    Later,
}

/// Answers all that was said, or nothing where it was to be forgotten.
fn hear(
    api: &Api,
    asked: &Asked,
    heard: mpsc::Sender<Do>,
    said: &mpsc::Receiver<Do>,
    tell: &mut impl FnMut(Told),
) -> Result<Option<String>, CallError> {
    let session: Session = api.post(SESSIONS, asked)?;
    // Only what the workspace itself hears was asked for.
    if session.engine != "server" {
        return Err(CallError::Unreadable(SESSIONS.into()));
    }
    let socket = converse(api.clone(), ROUTE, PROTOCOLS, move |what| {
        let _ = heard.send(Do::Hear(what));
    });
    let (mut ready, mut stops) = (false, None);
    let mut early: Vec<i16> = vec![];
    let mut segments = BTreeMap::new();
    let mut until = Some(Instant::now() + START);
    loop {
        let next = match until {
            None => said.recv().ok(),
            Some(until) => said
                .recv_timeout(until.saturating_duration_since(Instant::now()))
                .ok(),
        };
        match next.ok_or(CallError::Offline)? {
            Do::Say(values) if ready => send(&socket, &values),
            Do::Say(values) => {
                early.extend(values);
                if early.len() > START.as_secs() as usize * RATE {
                    return Err(CallError::Offline);
                }
            }
            Do::Stop(sends) => {
                stops = Some(sends);
                if ready {
                    until = Some(Instant::now() + LAST);
                    stop(&socket, sends);
                }
            }
            Do::Forget => {
                socket.send(json!({ "type": "cancel" }).to_string());
                return Ok(None);
            }
            Do::Hear(Heard::Closed) => return Err(CallError::Offline),
            Do::Hear(Heard::Opened(_)) => {
                let start = json!({
                    "type": "start", "ticket": session.ticket, "format": "pcm16", "sampleRate": RATE, "version": 1,
                });
                socket.send(start.to_string());
            }
            Do::Hear(Heard::Text(text)) => {
                match serde_json::from_str(&text).unwrap_or(Said::Later) {
                    Said::Ready => {
                        (ready, until) = (true, None);
                        tell(Told::Listens(session.clone()));
                        send(&socket, &std::mem::take(&mut early));
                        if let Some(sends) = stops {
                            until = Some(Instant::now() + LAST);
                            stop(&socket, sends);
                        }
                    }
                    Said::Partial { segment, text } | Said::Final { segment, text } => {
                        segments.insert(segment, text);
                        let words = segments.values().map(String::as_str);
                        tell(Told::Words(join(words, &session.language)));
                    }
                    Said::Done { text } => return Ok(Some(text)),
                    Said::Error { code, message } => {
                        return Err(CallError::Refused(Box::new(Refused {
                            code,
                            message,
                            ..Default::default()
                        })));
                    }
                    Said::Later => {}
                }
            }
        }
    }
}

fn send(socket: &Conversation, values: &[i16]) {
    for piece in values.chunks(PIECE) {
        socket.send_bytes(piece.iter().flat_map(|value| value.to_le_bytes()).collect());
    }
}

fn stop(socket: &Conversation, sends: bool) {
    let ending = if sends { "send" } else { "review" };
    socket.send(json!({ "type": "stop", "ending": ending }).to_string());
}

/// Whether a language writes its words without a space between them.
fn unspaced(language: &str) -> bool {
    let first = language.split('-').next().unwrap_or_default();
    ["zh", "ja", "ko", "yue", "wuu"].contains(&first.to_lowercase().as_str())
}
/// Han, Hiragana, Katakana and Hangul, and the marks that belong to them.
fn dense(letter: char) -> bool {
    matches!(letter,
        '\u{1100}'..='\u{11ff}' | '\u{2e80}'..='\u{2fdf}' | '\u{3001}' | '\u{3002}' | '\u{3005}' | '\u{3007}'
        | '\u{300c}'..='\u{300f}' | '\u{3021}'..='\u{3029}' | '\u{3038}'..='\u{303b}' | '\u{3041}'..='\u{30ff}'
        | '\u{3131}'..='\u{318e}' | '\u{31f0}'..='\u{31ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'
        | '\u{ac00}'..='\u{d7a3}' | '\u{f900}'..='\u{faff}' | '\u{ff01}' | '\u{ff0c}' | '\u{ff1a}' | '\u{ff1b}'
        | '\u{ff1f}' | '\u{ff66}'..='\u{ff9f}' | '\u{20000}'..='\u{3ffff}')
}
/// What stands between two pieces of what was said.
fn gap(left: &str, right: &str, language: &str) -> &'static str {
    let (Some(end), Some(begin)) = (left.chars().next_back(), right.chars().next()) else {
        return "";
    };
    let latin =
        |letter: char| letter.is_ascii_digit() || (letter.is_alphabetic() && !dense(letter));
    let none = end.is_whitespace()
        || begin.is_whitespace()
        || dense(end)
        || dense(begin)
        || ".,;:!?)]}".contains(begin)
        || "([{".contains(end)
        || (unspaced(language) && !(latin(end) && latin(begin)));
    if none { "" } else { " " }
}

fn join<'a>(pieces: impl Iterator<Item = &'a str>, language: &str) -> String {
    let mut text = String::new();
    for piece in pieces.map(str::trim).filter(|piece| !piece.is_empty()) {
        text.push_str(gap(&text, piece, language));
        text.push_str(piece);
    }
    text
}

/// What was said, to be put between what stands before and after the cursor: with the space each side needs.
pub fn fitted(before: &str, after: &str, said: &str, language: &str) -> String {
    let said = said.trim();
    if said.is_empty() {
        return String::new();
    }
    let (left, right) = (gap(before, said, language), gap(said, after, language));
    format!("{left}{said}{right}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Client,
        testing::{EARS, ears},
    };

    #[test]
    fn pieces_are_joined_as_their_language_writes_them() {
        let join = |pieces: &[&str], language| join(pieces.iter().copied(), language);
        assert_eq!(
            join(&["Hello ", "", "there", ", Ada."], "en-US"),
            "Hello there, Ada."
        );
        assert_eq!(
            join(&["\u{4f60}\u{597d}", "\u{4e16}\u{754c}"], "zh-CN"),
            "\u{4f60}\u{597d}\u{4e16}\u{754c}"
        );
        assert_eq!(join(&["Open", "Workspace"], "zh-CN"), "Open Workspace");
        assert_eq!(fitted("I said", "again", " hello ", "en-US"), " hello ");
        assert_eq!(fitted("", ".", "hello", "en-US"), "hello");
        assert_eq!(fitted("a", "b", "  ", "en-US"), "");
    }

    type Say = (Speaker, mpsc::Receiver<Told>, mpsc::Receiver<String>);
    fn speaks(trouble: Option<&'static str>) -> Say {
        let (address, sent) = ears(EARS.into(), "Hello there.", trouble);
        let api = Api::new(&Client::default(), address, None, "en-US");
        let (tell, told) = mpsc::channel();
        let asked = Asked {
            what: "chat.voice".into(),
            ..Default::default()
        };
        let speaker = listen(api, asked, move |what| {
            let _ = tell.send(what);
        });
        (speaker, told, sent)
    }
    fn next<T>(told: &mpsc::Receiver<T>) -> T {
        told.recv_timeout(Duration::from_secs(10))
            .expect("something comes")
    }

    fn listens(told: &mpsc::Receiver<Told>) -> Session {
        match next(told) {
            Told::Listens(session) => session,
            other => panic!("{other:?} came instead"),
        }
    }

    #[test]
    fn what_is_said_before_the_workspace_is_ready_is_not_lost() {
        let (speaker, told, sent) = speaks(None);
        for _ in 0..5 {
            speaker.say(vec![7; 1_600]);
        }
        assert_eq!(listens(&told).max_seconds, 120.);
        assert_eq!(next(&told), Told::Words("Hello".into()));
        assert_eq!(next(&told), Told::Words("Hello there.".into()));
        speaker.stop(false);
        assert_eq!(next(&told), Told::Done("Hello there.".into()));
        assert_eq!(next(&sent), "0 bytes");
        assert!(next(&sent).contains(r#""ticket":"t""#));
        assert_eq!(next(&sent), "16000 bytes");
        assert!(next(&sent).contains("review"));
    }

    #[test]
    fn a_failure_comes_in_the_words_of_the_workspace() {
        let (speaker, told, _sent) = speaks(Some(
            r#"{"type":"error","code":"unavailable","message":"Busy."}"#,
        ));
        speaker.stop(true);
        listens(&told);
        assert!(matches!(next(&told), Told::Failed(error) if error.code() == "unavailable"));
        // One who goes is forgotten, and hears nothing more.
        let (speaker, told, sent) = speaks(None);
        listens(&told);
        drop(speaker);
        next(&sent);
        next(&sent);
        next(&sent);
        assert!(next(&sent).contains("cancel"));
        assert!(told.recv_timeout(Duration::from_secs(10)).is_err());
    }
}
