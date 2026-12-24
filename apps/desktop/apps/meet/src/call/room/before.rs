//! What is known of a meeting or a call before the person is in it, for its lobby.

use super::{At, Ending, Room, Stand};
use gpui::Context;
use ows_api::rtc::{CallGet, CallGetInput, CallGetOutput};
use ows_ui::{Calls as _, Loaded, people::Face};
use std::time::Instant;

/// Who is there already.
pub struct There {
    /// The first of them, by name and picture.
    pub people: Vec<(String, Option<String>)>,
    pub total: usize,
    pub started: bool,
}

/// An agent that hears whoever goes in.
pub struct Ear {
    pub participant: String,
    pub name: Option<String>,
    pub face: Option<Face>,
    /// Whether it writes down what is said.
    pub notes: bool,
}

pub(super) fn is_over(roster: &CallGetOutput) -> bool {
    matches!(roster.call.state.as_str(), "ended" | "failed")
}

impl Room {
    /// Whether the lobby has something to say, or why it does not.
    pub fn is_known(&self) -> Loaded<()> {
        match &self.meeting {
            _ if !self.is_meeting() => self.looked.clone(),
            Loaded::Waiting => Loaded::Waiting,
            Loaded::Ready(_) => Loaded::Ready(()),
            Loaded::Failed(error) => Loaded::Failed(error.clone()),
        }
    }

    /// Reads what the lobby says. Nothing is joined by that, and nobody who rings is answered.
    pub fn look(&mut self, cx: &mut Context<Self>) {
        let At::Call(call) = &self.at else {
            return self.read_meeting(cx);
        };
        self.turn += 1;
        self.read_at = Some(Instant::now());
        let turn = self.turn;
        let input = CallGetInput {
            call: call.clone(),
            stage: None,
        };
        cx.call::<CallGet>(input, move |room, answer, cx| {
            if room.turn != turn || room.stand != Stand::Lobby {
                return;
            }
            match answer {
                Ok(roster) if is_over(&roster) => room.stand = Stand::Over(Ending::Refused),
                Ok(roster) => {
                    room.roster = Some(roster);
                    room.looked = Loaded::Ready(());
                }
                // A huddle says nothing of itself to somebody who was not in it yet. They may still join.
                Err(error) if error.code() == "not_found" => room.looked = Loaded::Ready(()),
                Err(error) => room.looked.take(Err(error)),
            }
            cx.notify();
        });
    }

    pub fn there(&self) -> Option<There> {
        if let Some(meeting) = self.meeting.ready() {
            let lobby = meeting.lobby.as_ref();
            let people = lobby.map_or(&[][..], |lobby| &lobby.people);
            let state = meeting.call.as_ref().and_then(|call| call.state.as_deref());
            return Some(There {
                people: people
                    .iter()
                    .map(|it| (it.name.clone(), it.picture.clone()))
                    .collect(),
                total: lobby.map_or(0, |lobby| lobby.count.max(0) as usize),
                started: state.is_some_and(|state| !["ended", "failed"].contains(&state)),
            });
        }
        let roster = self.roster.as_ref()?;
        let people = self.people().map(|it| &it.user);
        let people: Vec<_> = people
            .map(|user| (user.name.clone(), user.picture.clone()))
            .collect();
        let started = roster.call.state == "active";
        // Whoever a call rings is told who is in it once they are in it too, and it is not empty until then.
        (started || !people.is_empty()).then_some(There {
            total: people.len(),
            people,
            started,
        })
    }

    pub fn ears(&self) -> Vec<Ear> {
        // The two say the same in types of their own.
        macro_rules! ears {
            ($call:expr) => {
                $call
                    .and_then(|call| call.listening.as_deref())
                    .unwrap_or_default()
                    .iter()
                    .map(|ear| Ear {
                        participant: ear.participant.clone(),
                        name: ear.name.clone(),
                        face: ear.face.as_ref().map(|face| Face {
                            shape: face.shape.clone(),
                            color: face.color.clone(),
                            eyes: face.eyes.clone(),
                        }),
                        notes: ear.notes,
                    })
                    .collect()
            };
        }
        match self.meeting.ready() {
            Some(meeting) => ears!(meeting.call.as_ref()),
            None => ears!(self.roster.as_ref().map(|roster| &roster.call)),
        }
    }
}
