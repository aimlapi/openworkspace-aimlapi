//! What is kept of a meeting, for whoever hosts it to decide: AI notes, and the video with them. It stands in the
//! details of a meeting and in its lobby, and saves against the revision the host saw.

use crate::page::{
    meetings::hosts,
    parts::{link, note, switch_line_while},
};
use gpui::{
    AnyElement, App, Context, Div, EventEmitter, IntoElement, ParentElement, Render, SharedString,
    Styled, Window, div, px,
};
use ows_api::meet::{
    MeetingUpdate, MeetingUpdateInput, meeting_get::Meeting, meeting_update::AutoCapture,
};
use ows_ui::{
    Calls, Named, Paints, Words, Workspace,
    parts::{column, field, quiet, row, symbol, toast_problem},
    pick::choice_button,
};

const QUALITIES: [&str; 3] = ["standard", "high", "screen_hd"];

#[derive(Clone, Copy, PartialEq)]
pub enum Place {
    Details,
    Lobby,
}

/// What the server made of a change. None where it refused: the meeting is to be read again.
pub struct Saved(pub Option<Box<Meeting>>);

pub struct Kept {
    meeting: Meeting,
    place: Place,
    saves: bool,
}
impl EventEmitter<Saved> for Kept {}

/// Whether notes are written, and whether the video is kept.
fn both(meeting: &Meeting) -> (bool, bool) {
    let kept = meeting.auto_capture.clone().unwrap_or_default();
    let notes = kept.notes == Some(true) && kept.notes_audio == Some(true);
    (notes, kept.recording == Some(true))
}

/// What whoever does not host a meeting is told before they go in, where something of it is kept.
pub fn told(meeting: &Meeting) -> Option<&'static str> {
    match both(meeting) {
        _ if hosts(meeting) => None,
        (true, true) => Some("meet.green.bothHint"),
        (false, true) => Some("meet.green.videoHint"),
        (true, false) => Some("meet.green.notesHint"),
        (false, false) => None,
    }
}

/// Whether the workspace can write notes. One that only records cannot.
fn writes(workspace: &Workspace) -> bool {
    workspace.has("minutes") && workspace.has("transcription")
}

impl Kept {
    pub fn new(meeting: &Meeting, place: Place) -> Self {
        Self {
            meeting: meeting.clone(),
            place,
            saves: false,
        }
    }
    pub fn take(&mut self, meeting: &Meeting, cx: &mut Context<Self>) {
        self.meeting = meeting.clone();
        cx.notify();
    }
    /// Whether a change is on its way. Nobody goes in before it is known what is kept.
    pub fn saves(&self) -> bool {
        self.saves
    }
    /// Whether there is anything to decide here.
    pub fn shows(&self, cx: &App) -> bool {
        let (notes, video) = both(&self.meeting);
        let workspace = Workspace::of(cx);
        hosts(&self.meeting) && workspace.has("recording") && (writes(workspace) || notes || video)
    }

    fn save(&mut self, kept: AutoCapture, window: &mut Window, cx: &mut Context<Self>) {
        if self.saves {
            return;
        }
        self.saves = true;
        let input = MeetingUpdateInput {
            meeting: self.meeting.id.clone(),
            expected_revision: Some(self.meeting.revision),
            auto_capture: Some(kept),
            ..Default::default()
        };
        cx.call_in::<MeetingUpdate>(window, input, |this, answer, window, cx| {
            this.saves = false;
            let saved = match answer {
                Ok(answer) => {
                    let mut meeting = answer.meeting;
                    // It says nothing about who is there now, which stays as it was read.
                    meeting.lobby = meeting.lobby.or(this.meeting.lobby.take());
                    this.meeting = meeting.clone();
                    Some(Box::new(meeting))
                }
                Err(error) => {
                    toast_problem(&error, window, cx);
                    None
                }
            };
            cx.emit(Saved(saved));
            cx.notify();
        });
        cx.notify();
    }
    fn keep(&mut self, notes: bool, video: bool, window: &mut Window, cx: &mut Context<Self>) {
        let kept = AutoCapture {
            notes: Some(notes),
            notes_audio: Some(notes),
            recording: Some(video),
            ..Default::default()
        };
        self.save(kept, window, cx);
    }

    fn line(
        &self,
        (id, icon): (&'static str, &str),
        (label, hint): (SharedString, Option<SharedString>),
        on: bool,
        changed: impl Fn(&mut Self, bool, &mut Window, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) -> Div {
        let changed =
            cx.listener(move |this, on: &bool, window, cx| changed(this, *on, window, cx));
        let line = switch_line_while(self.saves, id, label, hint, on, changed, cx);
        if self.place == Place::Details {
            return line;
        }
        let icon = symbol(icon).size(px(20.)).flex_none();
        row()
            .items_start()
            .gap(px(10.))
            .child(icon.text_color(cx.paint().primary))
            .child(line.flex_1().min_w_0())
    }

    /// How good the video is.
    fn draw_quality(&self, cx: &mut Context<Self>) -> Div {
        let this = cx.entity();
        let now = self.meeting.auto_capture.as_ref();
        let now = now.and_then(|kept| kept.quality.clone());
        let qualities = QUALITIES.map(|choice| {
            let label = cx.text(&format!("meet.recording.quality.{choice}"));
            (choice.to_owned(), label)
        });
        field(
            cx.text("meet.recording.qualityLabel"),
            div().flex().child(choice_button(
                "capture-quality",
                &now.unwrap_or("standard".into()),
                qualities.into(),
                move |choice, window, cx| {
                    this.update(cx, |this, cx| {
                        let kept = AutoCapture {
                            notes: Some(true),
                            notes_audio: Some(true),
                            recording: Some(true),
                            quality: Some(choice),
                            ..Default::default()
                        };
                        this.save(kept, window, cx);
                    });
                },
            )),
            cx,
        )
    }

    /// Ends what was set in a way that cannot be chosen any more. What it did not say anything about stays.
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let off = both(&self.meeting).0.then_some(false);
        let kept = AutoCapture {
            notes: off,
            notes_audio: off,
            recording: Some(false),
            ..Default::default()
        };
        self.save(kept, window, cx);
    }

    fn cancels(&self, cx: &mut Context<Self>) -> AnyElement {
        link(
            "cancel-video",
            cx.text("meet.green.cancelVideo"),
            cx.listener(|this, _, window, cx| this.cancel(window, cx)),
            cx,
        )
        .named("cancel-video")
        .into_any_element()
    }
}

impl Render for Kept {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (notes, video) = both(&self.meeting);
        let lobby = self.place == Place::Lobby;
        // The lobby has other things around it, so this is one of its cards there.
        let mut ground = column().gap(px(12.));
        if lobby {
            let paint = cx.paint();
            ground = ground
                .p(px(12.))
                .rounded(px(8.))
                .bg(paint.surface_container);
        }
        if !writes(Workspace::of(cx)) {
            // Something set earlier still records. It can be turned off, and nothing can be added to it.
            let text = if video {
                "meet.green.scheduledVideo"
            } else {
                "meet.green.scheduledAudio"
            };
            return ground
                .child(note("radio_button_checked", cx.text(text), cx))
                .child(self.cancels(cx));
        }
        let hint = if video && notes {
            "meet.green.notesVideo"
        } else {
            "meet.green.notesHint"
        };
        let (label, hint) = (cx.text("meet.green.notes"), cx.text(hint));
        let first = self.line(
            ("notes", "edit"),
            (label, Some(hint)),
            notes,
            move |this, on, window, cx| this.keep(on, on && video, window, cx),
            cx,
        );
        let second = notes.then(|| {
            let hint = (!lobby).then(|| cx.text("meet.green.videoHint"));
            self.line(
                ("video", "videocam"),
                (cx.text("meet.green.video"), hint),
                video,
                |this, on, window, cx| this.keep(true, on, window, cx),
                cx,
            )
        });
        let old = (!notes && video).then(|| {
            column()
                .gap(px(6.))
                .child(quiet(cx.text("meet.green.legacyVideo"), cx))
                .child(self.cancels(cx))
        });
        let ground = ground
            .child(first)
            .children(second)
            .children((notes && video && !lobby).then(|| self.draw_quality(cx)))
            .children(old);
        let whose = (notes || video).then(|| cx.text("meet.green.recordingAccess"));
        match whose {
            Some(whose) if lobby => column().gap(px(8.)).child(ground).child(quiet(whose, cx)),
            Some(whose) => ground.child(note("lock", whose, cx)),
            None => ground,
        }
    }
}
