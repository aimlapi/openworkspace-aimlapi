//! The sound of a call: the microphone, the connection, and the two descriptions that are exchanged for it.

use super::{Problem, control};
use futures_channel::mpsc::{UnboundedReceiver, unbounded};
use futures_util::StreamExt;
use ows_calls::{
    contract::IceServer,
    engine::{Engine, Failure, Microphone, State, Track},
    telephone::{Telephone, Wish, chosen, formats},
};
use ows_client::Api;
use ows_ui::work;
use std::sync::Arc;

pub struct Talk {
    pub id: String,
    pub line: Arc<dyn Telephone>,
    pub microphone: Arc<dyn Track>,
    /// What both ends send, as `pcmu`.
    pub format: Option<String>,
    pub device: Option<String>,
    pub speaker: Option<String>,
}
impl Drop for Talk {
    fn drop(&mut self) {
        self.microphone.stop();
        self.line.close();
    }
}
impl Talk {
    /// Goes on over another connection.
    pub fn turn_to(&mut self, line: Arc<dyn Telephone>, format: Option<String>) {
        std::mem::replace(&mut self.line, line).close();
        self.format = format;
    }
    /// Speaks from another microphone, and gives the one before back.
    pub fn speak(&mut self, track: Arc<dyn Track>, device: Option<String>) -> Result<(), Failure> {
        if let Err(failure) = self.line.speak(track.clone()) {
            track.stop();
            return Err(failure);
        }
        std::mem::replace(&mut self.microphone, track).stop();
        self.device = device;
        Ok(())
    }
}

/// How the connection of a call is.
pub struct States {
    call: String,
    told: UnboundedReceiver<State>,
}
impl States {
    /// The call, once its connection is lost for good. Nothing where it was closed here.
    pub async fn lost(&mut self) -> Option<String> {
        while let Some(state) = self.told.next().await {
            match state {
                State::Failed => return Some(self.call.clone()),
                State::Closed => return None,
                _ => {}
            }
        }
        None
    }
}

/// What a call is made of.
pub struct Order {
    pub call: String,
    /// `start`, `answer` or `retune`.
    pub action: &'static str,
    /// The setting of the line, as `auto`.
    pub codec: String,
    pub servers: Vec<IceServer>,
}

/// Opens the microphone and makes the call.
pub async fn begin(
    engine: Arc<dyn Engine>,
    api: Api,
    device: String,
    order: Order,
) -> Result<(Talk, States), Problem> {
    let wish = Microphone {
        device: None,
        quiet: true,
    };
    let microphone = engine.microphone(wish).await;
    let microphone = microphone.map_err(|_| Problem::Microphone)?;
    let id = order.call.clone();
    match again(engine, api, device, order, microphone.clone()).await {
        Ok((line, format, states)) => Ok((
            Talk {
                id,
                line,
                microphone,
                format,
                device: None,
                speaker: None,
            },
            states,
        )),
        Err(problem) => {
            microphone.stop();
            Err(problem)
        }
    }
}

/// Makes the connection of a call for a microphone that is open.
pub async fn again(
    engine: Arc<dyn Engine>,
    api: Api,
    device: String,
    order: Order,
    microphone: Arc<dyn Track>,
) -> Result<(Arc<dyn Telephone>, Option<String>, States), Problem> {
    let (tell, told) = unbounded();
    let wish = Wish {
        servers: order.servers,
        microphone,
        formats: formats(&order.codec),
    };
    let line = engine.telephone(
        wish,
        Box::new(move |state| {
            let _ = tell.unbounded_send(state);
        }),
    );
    let line = line.map_err(|failure| match failure {
        Failure::Unsupported => Problem::Codec,
        _ => Problem::Failure,
    })?;
    let offer = line.offer().await.map_err(|_| Problem::Failure)?;
    let (call, action) = (order.call.clone(), order.action);
    let (asks, own) = (api.clone(), device.clone());
    let answer = work::aside(move || control(&asks, &own, &call, action, Some(offer))).await;
    let answer = answer.map_err(|_| Problem::Failure)?;
    let answer = answer.map_err(|_| Problem::Failure)?;
    let described = answer["sdp"].as_str().unwrap_or_default();
    if line.answered(described).await.is_err() {
        // The other end is being called already, and nobody here would hear them.
        let call = order.call.clone();
        let _ = work::aside(move || control(&api, &device, &call, "end", None)).await;
        line.close();
        return Err(Problem::Failure);
    }
    let states = States {
        call: order.call,
        told,
    };
    Ok((line, chosen(described), states))
}
