//! What the person does in a call: their devices, their hand, and leaving it.

use super::{At, Ending, Main, Room, Stand, Way};
use futures_channel::oneshot;
use gpui::{Context, SharedString};
use ows_api::{
    Capability,
    rtc::{
        CallEnd, CallEndInput, CallLeave, CallLeaveInput, ParticipantHand, ParticipantHandInput,
    },
};
use ows_calls::local::{Choice, Control};
use ows_ui::{Calls as _, Words};

impl Room {
    pub fn toggle(&self, control: Control) {
        if let Some(call) = &self.call {
            call.toggle(control);
        }
    }
    /// A screen or window by the engine's name of it, or nothing where the system asks the person itself.
    pub fn share(&self, screen: Option<String>) {
        if let Some(call) = &self.call {
            call.share(screen);
        }
    }
    pub fn stop_sharing(&self) {
        if let Some(call) = &self.call {
            call.stop_sharing();
        }
    }
    pub fn choose(&self, control: Control, device: Option<String>) {
        if let Some(call) = &self.call {
            call.choose(control, device);
        }
    }
    pub fn play_on(&self, speaker: Option<String>) {
        if let Some(call) = &self.call {
            call.play_on(speaker);
        }
    }
    /// Says over the stage what went wrong.
    pub fn say(&mut self, problem: SharedString, cx: &mut Context<Self>) {
        self.problem = Some(problem);
        cx.notify();
    }
    /// The person read what went wrong.
    pub fn forgive(&mut self, cx: &mut Context<Self>) {
        self.problem = None;
        if let Some(call) = &self.call {
            call.forgive();
        }
        cx.notify();
    }

    /// Does something in the call, reads it again, and says what went wrong.
    pub fn act<C: Capability>(&mut self, input: C::Input, cx: &mut Context<Self>) {
        self.problem = None;
        cx.call::<C>(input, |room, answer, cx| {
            if let Err(error) = answer {
                room.problem = Some(cx.problem(&error));
            }
            room.read_meeting(cx);
            room.read(cx);
        });
    }

    pub fn hand(&mut self, cx: &mut Context<Self>) {
        let raised = self.yourself().is_some_and(|own| own.hand.is_some());
        let Some(call) = self.id().map(str::to_owned) else {
            return;
        };
        let input = ParticipantHandInput {
            call,
            raised: !raised,
        };
        self.act::<ParticipantHand>(input, cx);
    }

    /// Leaves, or ends the call for everyone. Capture stops at once, whatever the server answers.
    pub fn leave(&mut self, everyone: bool, cx: &mut Context<Self>) {
        let Some(joined) = &self.joined else {
            self.give_up_place(cx);
            return self.finish(Ending::Left);
        };
        let call = joined.call.id.clone();
        if everyone {
            cx.call::<CallEnd>(CallEndInput { call }, |room, answer, cx| match answer {
                Ok(_) => room.end(Ending::Ended, cx),
                Err(error) => room.problem = Some(cx.problem(&error)),
            });
            return;
        }
        let endpoint = joined.endpoint.clone();
        cx.call::<CallLeave>(CallLeaveInput { call, endpoint }, |_, _, _| {});
        self.give_up_place(cx);
        self.finish(Ending::Left);
        cx.notify();
    }

    /// Leaves because the client ends. The answer is not looked at.
    pub(in crate::call) fn quit(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Option<oneshot::Receiver<()>> {
        if !self.goes_on() {
            return None;
        }
        let calls = [self.joined.take(), self.main.take().map(Main::into_joined)];
        self.finish(Ending::Left);
        let api = ows_ui::Workspace::of(cx).api.clone();
        Some(ows_ui::work::aside(move || {
            for joined in calls.into_iter().flatten() {
                let (call, endpoint) = (joined.call.id, joined.endpoint);
                let _ = api.call::<CallLeave>(&CallLeaveInput { call, endpoint });
            }
        }))
    }

    /// Back to where the call was entered from, after it ended for this person.
    pub fn rejoin(&mut self, cx: &mut Context<Self>) {
        self.joined = None;
        self.roster = None;
        self.problem = None;
        self.voices.clear();
        self.leading = None;
        match self.at {
            At::Meeting(_) => {
                self.stand = Stand::Lobby;
                self.read_meeting(cx);
            }
            At::Call(_) => self.enter(Way::default(), vec![], Choice::default(), cx),
        }
        cx.notify();
    }
}
