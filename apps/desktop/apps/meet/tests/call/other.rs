//! The second person of a walk: in the same program, with a library and made-up devices of their own.

use ows_calls::{
    call::{Call, Start},
    contract::{Refused, Source},
    local::{Choice, Control},
    session::Phase,
    signaling::Place,
};
use ows_client::Api;
use serde_json::{Value, json};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

/// Somebody else in the call, or another device of the same person.
pub struct Other {
    pub api: Api,
    pub call: Call,
    pub id: String,
    pub participant: String,
}
impl Other {
    pub fn joins(api: Api, code: &str, on: &[Control], handover: bool) -> Self {
        let input = json!({ "code": code, "clientKind": "page", "handover": handover });
        Self::comes(api, "meet.session.join", input, on)
    }
    /// Into a call that is no meeting by itself, such as a breakout room.
    pub fn enters(api: Api, call: &str, on: &[Control]) -> Self {
        let input = json!({ "call": call, "clientKind": "page" });
        Self::comes(api, "rtc.call.join", input, on)
    }

    fn comes(api: Api, way: &'static str, mut input: Value, on: &[Control]) -> Self {
        // A meeting says what it is beside it.
        let read = |mut said: Value| match said["join"].take() {
            Value::Null => said,
            joined => joined,
        };
        let joined = read(api.call_value(way, &input).unwrap());
        input["endpoint"] = joined["endpoint"].clone();
        input["handover"] = false.into();
        let asks = api.clone();
        let id = joined["call"]["id"].as_str().unwrap().to_owned();
        let start = Start {
            api: api.clone(),
            engine: ows_engine::pretended([129, 201, 149], 660.),
            place: Place {
                call: id.clone(),
                endpoint: joined["endpoint"].as_str().unwrap().to_owned(),
                epoch: joined["call"]["mediaEpoch"].as_u64().unwrap(),
            },
            grant: joined["grant"].as_str().unwrap().into(),
            servers: vec![],
            meeting: true,
            again: Arc::new(move || {
                let joined = asks.call_value(way, &input);
                let joined = joined
                    .map_err(|error| Refused::new("unavailable", None, &error.to_string()))?;
                let joined = read(joined);
                let epoch = joined["call"]["mediaEpoch"].as_u64().unwrap_or_default();
                let grant = joined["grant"].as_str();
                Ok(grant.map(|grant| (grant.to_owned(), epoch)))
            }),
            on: on.to_vec(),
            choice: Choice::default(),
        };
        let other = Self {
            api,
            call: Call::start(start, |_| {}),
            id,
            participant: joined["participant"].as_str().unwrap().into(),
        };
        other.until("the other one is live", |other| {
            other.call.media().phase == Phase::Live
        });
        other
    }
    pub fn until(&self, what: &str, holds: impl Fn(&Self) -> bool) {
        let began = Instant::now();
        while !holds(self) {
            let now = self.call.media();
            assert!(
                began.elapsed() < Duration::from_secs(20),
                "{what}: {:?} {:?} {:?} {:?}",
                now.phase,
                now.reason,
                now.stopped,
                now.local
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    /// Pictures of the others come here, and not only the word of them.
    pub fn sees(&self, source: Source, what: &str) {
        let find = |other: &Self| {
            let mut all = other.call.media().remote.into_iter();
            all.find(|it| it.producer.source == source)?.track
        };
        self.until(what, |other| find(other).is_some());
        let (told, seen) = std::sync::mpsc::channel();
        let told = std::sync::Mutex::new(told);
        let _watch = find(self).unwrap().watch(Box::new(move |_| {
            let _ = told.lock().unwrap().send(());
        }));
        seen.recv_timeout(Duration::from_secs(20)).expect(what);
    }
    pub fn asks(&self, capability: &str, input: Value) {
        self.api.call_value(capability, &input).unwrap();
    }
}

/// Whoever a walk brought into a call goes with it, also where the walk fails. A device that only ends its media stays
/// in the call, and the person counts as busy from then on.
impl Drop for Other {
    fn drop(&mut self) {
        self.call.leave();
        let left = json!({ "call": self.id });
        let _ = self.api.call_value("rtc.call.leave", &left);
    }
}

/// A meeting that begins now: its code, and the link to it.
pub fn meeting(host: &Api, title: &str, access: &str) -> (String, String) {
    let input = json!({ "title": title, "access": access });
    let made = host.call_value("meet.meeting.create", &input).unwrap();
    let text = |name: &str| made["meeting"][name].as_str().unwrap().to_owned();
    (text("code"), text("link"))
}
