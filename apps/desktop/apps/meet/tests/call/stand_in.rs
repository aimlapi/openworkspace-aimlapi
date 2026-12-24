//! The stand-ins a workspace of a test asks instead of real models: what they answer next is said here. Each is known by
//! its address: `OWS_CALLS_MODEL` (tests/support/model-stub.mjs), `OWS_CALLS_SPEECH` (tests/support/speech-stub.mjs) and
//! `OWS_CALLS_VOICE`, by which it is said who speaks in a call.

#![allow(dead_code, reason = "each program of walks asks for some of it")]

use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpStream,
};

/// Whether this workspace has them. Without them there is no agent to walk with.
pub fn known() -> bool {
    ["OWS_CALLS_MODEL", "OWS_CALLS_SPEECH", "OWS_CALLS_VOICE"]
        .iter()
        .all(|name| std::env::var(name).is_ok())
}

fn tell(place: &str, path: &str, what: &Value) -> Value {
    let to = std::env::var(place).unwrap();
    let to = to.trim_start_matches("http://");
    let body = what.to_string();
    let mut line = TcpStream::connect(to).unwrap();
    let head = format!(
        "POST {path} HTTP/1.0\r\nhost: {to}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n",
        body.len()
    );
    line.write_all((head + &body).as_bytes()).unwrap();
    let mut answer = String::new();
    line.read_to_string(&mut answer).unwrap();
    assert!(answer.contains(" 200 "), "{path} answers {answer}");
    let body = answer.split_once("\r\n\r\n").map_or("", |(_, body)| body);
    serde_json::from_str(body).unwrap_or_default()
}

/// What the model that talks answers next, in this order.
pub fn answers(responses: Value) {
    let script = json!({ "model": "gpt-4.1", "responses": responses });
    tell("OWS_CALLS_MODEL", "/stub/script", &script);
}

/// What is heard from now on, whoever speaks.
pub fn heard(text: &str) {
    tell("OWS_CALLS_SPEECH", "/stub/say", &json!({ "text": text }));
}

/// Whatever is read aloud from now on takes this long.
pub fn lasts(ms: u64) {
    let long = json!({ "fixedSpeechMs": ms });
    tell("OWS_CALLS_SPEECH", "/stub/delay", &long);
}

/// Somebody in a call speaks for this long. Answers whether anybody listens to them.
pub fn speaks(participant: &str, ms: u64) -> bool {
    let what = json!({ "participant": participant, "ms": ms });
    let tracks = tell("OWS_CALLS_VOICE", "/speak", &what);
    tracks.as_u64().is_some_and(|tracks| tracks > 0)
}
