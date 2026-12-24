//! The lobby of a meeting or a call: how the person looks and sounds before anyone sees or hears them. Every device is off until
//! the person turns it on (docs/ui/meet.md, "The green room").

use super::{
    Desk, Room, Stand, devices,
    joining::Way,
    led::who_hears,
    look::{self, dark, filled, icon_of},
    panels::mark,
    picture::{Manner, Picture},
    room::There,
};
use crate::{
    meeting::{
        Agents,
        kept::{Kept, Place, Saved, told},
    },
    page::parts::note,
};
use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, FontWeight, Render, SharedString, Task,
    Window, div, prelude::*, px,
};
use gpui_component::{Disableable, Sizable, button::ButtonVariants, menu::DropdownMenu};
use ows_calls::{
    engine::{Camera, Device, DeviceKind, Failure, Microphone, Track, Watch},
    local::{Choice, Control},
};
use ows_ui::{
    Loaded, Named, Paints, Words, Workspace,
    parts::{avatar, button, column, failed, glyph, row, small_button, symbol, toast, waiting},
    people::{agent, person},
};
use std::{sync::Arc, time::Duration};

const NARROW: f32 = 900.;
/// The column beside the picture: what is entered, who is there, and the way in.
const SIDE: f32 = 320.;
const APART: f32 = 48.;
/// What the window's own frame takes of its height, and what stands under the picture as a rule: the devices, who sees
/// what, and the agents.
const FRAME: f32 = 95.;
const BELOW: f32 = 202.;
/// The level is drawn this often while the microphone is on.
const LEVELS: Duration = Duration::from_millis(80);

/// A device that is tried here.
#[derive(Default)]
struct Trial {
    on: bool,
    track: Option<Arc<dyn Track>>,
    problem: Option<Failure>,
    /// Raised by each start: one that was overtaken gives its device back.
    turn: usize,
}

pub struct Lobby {
    room: Entity<Room>,
    choice: Choice,
    microphone: Trial,
    camera: Trial,
    picture: Option<Entity<Picture>>,
    level: Option<(Watch, Task<()>)>,
    chimes: bool,
    was: Stand,
    pub width: f32,
    /// Who hosts the meeting for its host, and who goes in somebody's place.
    agents: Option<Entity<Agents>>,
    /// What the host has kept of the meeting.
    kept: Option<Entity<Kept>>,
}

impl Lobby {
    pub fn new(room: Entity<Room>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_in(&room, window, |lobby, room, window, cx| {
            lobby.follow(window, cx);
            let now = room.read(cx).stand;
            // Joining gave the devices to the call. It did not come about, so they are tried here again.
            if lobby.was == Stand::Joining && now == Stand::Lobby {
                lobby.start(Control::Microphone, cx);
                lobby.start(Control::Camera, cx);
            }
            lobby.was = now;
            cx.notify();
        })
        .detach();
        let desk = Desk::of(cx);
        desk.update(cx, Desk::look);
        cx.observe(&desk, |_, _, cx| cx.notify()).detach();
        let mut lobby = Self {
            was: room.read(cx).stand,
            room,
            choice: Choice::default(),
            microphone: Trial::default(),
            camera: Trial::default(),
            picture: None,
            level: None,
            chimes: false,
            width: 1200.,
            agents: None,
            kept: None,
        };
        lobby.follow(window, cx);
        lobby
    }

    fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(meeting) = self.room.read(cx).meeting.ready().cloned() else {
            return;
        };
        match &self.agents {
            Some(agents) => agents.update(cx, |agents, cx| agents.take(&meeting, cx)),
            None => {
                self.agents = Some(cx.new(|cx| Agents::new(&meeting, Place::Lobby, window, cx)))
            }
        }
        match &self.kept {
            Some(kept) => kept.update(cx, |kept, cx| kept.take(&meeting, cx)),
            None => {
                let kept = cx.new(|_| Kept::new(&meeting, Place::Lobby));
                let saved = |lobby: &mut Self, _, saved: &Saved, cx: &mut Context<Self>| {
                    lobby.room.update(cx, |room, cx| match &saved.0 {
                        Some(meeting) => room.set_meeting((**meeting).clone(), cx),
                        None => room.read_meeting(cx),
                    });
                };
                cx.subscribe(&kept, saved).detach();
                cx.observe(&kept, |_, _, cx| cx.notify()).detach();
                self.kept = Some(kept);
            }
        }
    }

    /// The host decides what is kept, and everybody else is told.
    fn keeps(&self, cx: &App) -> Option<AnyElement> {
        let kept = self.kept.clone().filter(|kept| kept.read(cx).shows(cx));
        if let Some(kept) = kept {
            return Some(kept.into_any_element());
        }
        let text = told(self.room.read(cx).meeting.ready()?)?;
        let note = note("radio_button_checked", cx.text(text), cx);
        Some(note.relative().named("lobby-kept").into_any_element())
    }

    /// Whoever goes in knows before that an agent hears them, and whether it writes down what they say.
    fn heard(&self, cx: &App) -> Vec<Div> {
        let paint = cx.paint();
        let ears = self.room.read(cx).ears().into_iter().map(|ear| {
            let name = SharedString::from(ear.name.clone().unwrap_or_default());
            row()
                .relative()
                .gap(px(8.))
                .px(px(12.))
                .py(px(8.))
                .rounded(px(8.))
                .bg(paint.surface_container)
                .child(agent(&ear.participant, name, ear.face, "listening", 24.))
                .child(mark(cx))
                .child(
                    div()
                        .min_w_0()
                        .child(who_hears(ear.name.as_deref(), ear.notes, cx)),
                )
                .named("lobby-hears")
        });
        ears.collect()
    }

    fn trial(&mut self, control: Control) -> &mut Trial {
        match control {
            Control::Camera => &mut self.camera,
            _ => &mut self.microphone,
        }
    }

    pub fn toggle(&mut self, control: Control, cx: &mut Context<Self>) {
        let trial = self.trial(control);
        trial.on = !trial.on;
        trial.problem = None;
        if trial.on {
            self.start(control, cx);
        } else {
            self.stop(control);
        }
        cx.notify();
    }

    fn start(&mut self, control: Control, cx: &mut Context<Self>) {
        self.stop(control);
        let Some(engine) = super::library(cx) else {
            let trial = self.trial(control);
            if trial.on {
                trial.on = false;
                trial.problem = Some(Failure::Unsupported);
            }
            return;
        };
        let choice = self.choice.clone();
        let trial = self.trial(control);
        if !trial.on {
            return;
        }
        let turn = trial.turn;
        let opened = if control == Control::Camera {
            engine.camera(Camera {
                device: choice.camera,
            })
        } else {
            engine.microphone(Microphone {
                device: choice.microphone,
                quiet: true,
            })
        };
        cx.spawn(async move |lobby, cx| {
            let opened = opened.await;
            let _ = lobby.update(cx, |lobby, cx| {
                let trial = lobby.trial(control);
                if trial.turn != turn {
                    if let Ok(track) = opened {
                        track.stop();
                    }
                    return;
                }
                match opened {
                    Ok(track) => {
                        trial.track = Some(track.clone());
                        if control == Control::Camera {
                            let manner = Manner {
                                mirrored: true,
                                whole: false,
                                corner: 12.,
                            };
                            lobby.picture = Some(cx.new(|cx| Picture::new(&track, manner, cx)));
                        } else {
                            let drawn = cx.spawn(async move |lobby, cx| {
                                loop {
                                    cx.background_executor().timer(LEVELS).await;
                                    if lobby.update(cx, |_, cx| cx.notify()).is_err() {
                                        break;
                                    }
                                }
                            });
                            lobby.level = Some((engine.measure(track), drawn));
                        }
                    }
                    Err(failure) => {
                        trial.on = false;
                        trial.problem = Some(failure);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn stop(&mut self, control: Control) {
        let trial = self.trial(control);
        trial.turn += 1;
        if let Some(track) = trial.track.take() {
            track.stop();
        }
        if control == Control::Camera {
            self.picture = None;
        } else {
            self.level = None;
        }
    }

    fn choose(&mut self, kind: DeviceKind, device: Option<String>, cx: &mut Context<Self>) {
        match kind {
            DeviceKind::Microphone => {
                self.choice.microphone = device;
                self.start(Control::Microphone, cx);
            }
            DeviceKind::Camera => {
                self.choice.camera = device;
                self.start(Control::Camera, cx);
            }
            DeviceKind::Speaker => self.choice.speaker = device,
        }
        cx.notify();
    }

    fn chime(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(engine) = super::library(cx) else {
            return;
        };
        self.chimes = true;
        let device = self.choice.speaker.clone();
        let played = ows_ui::work::aside(move || engine.chime(device.as_deref()));
        cx.spawn_in(window, async move |lobby, cx| {
            let played = played.await;
            let _ = lobby.update_in(cx, |lobby, window, cx| {
                lobby.chimes = false;
                if !matches!(played, Ok(Ok(()))) {
                    toast(cx.text("meet.devices.testFailed"), window, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Goes in, with what is on here on there as well.
    pub fn join(&mut self, way: Way, cx: &mut Context<Self>) {
        let on = [Control::Microphone, Control::Camera].into_iter();
        let on: Vec<_> = on.filter(|control| self.trial(*control).on).collect();
        // Some systems give a device to one at a time, so it is free before the call asks for it.
        self.stop(Control::Microphone);
        self.stop(Control::Camera);
        let choice = self.choice.clone();
        self.room
            .update(cx, |room, cx| room.enter(way, on, choice, cx));
    }

    fn preview(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let paint = dark(cx);
        let me = &Workspace::of(cx).me.user;
        let (id, name) = (me.id.clone(), me.name.clone());
        let height = width * 9. / 16.;
        let shows = self
            .picture
            .as_ref()
            .filter(|picture| picture.read(cx).shows());
        let face = person(&id, name.clone(), me.picture.clone(), height * 0.32, cx);
        let camera = self.camera.on;
        let level = self.microphone.track.as_ref().map(|track| track.level());
        div()
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(height))
            .rounded(px(12.))
            .overflow_hidden()
            .bg(paint.surface_container)
            .text_color(paint.on_surface)
            .map(|frame| match shows {
                Some(picture) => frame
                    .child(div().absolute().size_full().child(picture.clone()))
                    .named("seen myself"),
                None => frame.child(
                    column()
                        .size_full()
                        .items_center()
                        .justify_center()
                        .gap(px(12.))
                        .child(face)
                        .child(cx.text(if camera {
                            "meet.lobby.cameraStarts"
                        } else {
                            "meet.lobby.cameraOff"
                        })),
                ),
            })
            .child(
                row()
                    .absolute()
                    .bottom(px(12.))
                    .left(px(12.))
                    .h(px(28.))
                    .px(px(8.))
                    .gap(px(8.))
                    .rounded(px(4.))
                    .bg(gpui::black().opacity(0.6))
                    .text_color(gpui::white())
                    .font_weight(FontWeight::MEDIUM)
                    .children(
                        level.map(|level| meter(level, paint.primary, gpui::white().opacity(0.3))),
                    )
                    .child(name),
            )
    }

    /// A device with what turns it on and what it is: one group for each, under the picture.
    fn device(
        &self,
        id: &'static str,
        icon: &'static str,
        kind: DeviceKind,
        cx: &mut Context<Self>,
    ) -> Div {
        let paint = cx.paint();
        let now = match kind {
            DeviceKind::Microphone => &self.choice.microphone,
            DeviceKind::Camera => &self.choice.camera,
            DeviceKind::Speaker => &self.choice.speaker,
        }
        .clone();
        let desk = Desk::of(cx);
        let chosen = |device: &&Device| Some(&device.id) == now.as_ref();
        let name = desk.read(cx).devices(kind).find(chosen);
        let name = name.map(|device| device.name.clone().into());
        let name: SharedString = name.unwrap_or_else(|| cx.text("meet.devices.system"));
        let turns = match kind {
            DeviceKind::Microphone => {
                Some(self.draw_toggle(Control::Microphone, self.microphone.on, cx))
            }
            DeviceKind::Camera => Some(self.draw_toggle(Control::Camera, self.camera.on, cx)),
            DeviceKind::Speaker => None,
        };
        let front = turns.unwrap_or_else(|| {
            row()
                .size(px(40.))
                .justify_center()
                .text_color(paint.on_surface_variant)
                .child(symbol(icon).size(px(20.)))
        });
        let lobby = cx.entity();
        let choice = div()
            .relative()
            .child(
                small_button(id)
                    .ghost()
                    .label(name)
                    .dropdown_caret(true)
                    .max_w(px(160.))
                    .dropdown_menu(move |menu, _, cx| {
                        let lobby = lobby.clone();
                        let chosen = move |device, cx: &mut App| {
                            lobby.update(cx, |lobby, cx| lobby.choose(kind, device, cx));
                        };
                        devices::list(menu, kind, now.as_deref(), chosen, cx)
                    }),
            )
            .named(id);
        row()
            .flex_none()
            .h(px(48.))
            .pl(px(4.))
            .pr(px(8.))
            .gap(px(4.))
            .rounded_full()
            .bg(paint.surface)
            .border_1()
            .border_color(paint.outline_variant)
            .child(front)
            .child(choice)
    }

    fn draw_toggle(&self, control: Control, on: bool, cx: &mut Context<Self>) -> Div {
        let paint = cx.paint();
        let (icon, text, id) = match (control, on) {
            (Control::Camera, true) => ("videocam-fill", "meet.control.cameraOff", "camera"),
            (Control::Camera, false) => ("videocam_off-fill", "meet.control.cameraOn", "camera"),
            (_, true) => ("mic-fill", "meet.control.micOff", "microphone"),
            (_, false) => ("mic_off-fill", "meet.control.micOn", "microphone"),
        };
        let (ground, ink) = if on {
            (paint.primary_container, paint.on_primary_container)
        } else {
            (paint.error_container, paint.on_error_container)
        };
        let label = cx.text(text);
        div().relative().child(
            filled(button(id), ground, ink, cx)
                .with_size(icon_of(20.))
                .icon(glyph(icon))
                .p_0()
                .size(px(40.))
                .rounded_full()
                .accessibility_label(label.clone())
                .tooltip(label)
                .on_click(cx.listener(move |lobby, _, _, cx| lobby.toggle(control, cx)))
                .named(id),
        )
    }

    /// Who is there already, in a sentence and their faces.
    fn others(&self, cx: &App) -> Option<Div> {
        let paint = cx.paint();
        let There {
            people,
            total,
            started,
        } = self.room.read(cx).there()?;
        let first = &people[..people.len().min(3)];
        let names = first.iter().map(|it| it.0.clone()).collect::<Vec<_>>();
        let names = names.join(&cx.text("meet.lobby.between"));
        let more = total.saturating_sub(first.len());
        let text = if first.is_empty() && !started {
            cx.text("meet.lobby.nobody")
        } else if first.is_empty() {
            cx.text("meet.lobby.started")
        } else if more == 0 {
            cx.text_with("meet.lobby.here", &[("names", names.into())])
        } else {
            let more = more as i64;
            cx.text_with(
                "meet.lobby.hereMore",
                &[("names", names.into()), ("count", more.into())],
            )
        };
        let faces = first
            .iter()
            .map(|it| avatar(it.0.clone(), it.1.clone(), 32.));
        let there = row()
            .gap(px(12.))
            .children((!first.is_empty()).then(|| row().flex_none().gap(px(4.)).children(faces)))
            .child(
                div()
                    .min_w_0()
                    .text_color(paint.on_surface_variant)
                    .child(text),
            );
        Some(there)
    }

    /// What one goes into: who is there, what is kept of it and who listens.
    fn draw_into(&self, cx: &App) -> Div {
        let title = self.room.read(cx).title(cx);
        column()
            .gap(px(20.))
            .child(
                column()
                    .gap(px(4.))
                    .child(
                        div()
                            .text_size(px(24.))
                            .line_height(px(32.))
                            .font_weight(FontWeight::BOLD)
                            .line_clamp(2)
                            .text_ellipsis()
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(16.))
                            .line_height(px(22.))
                            .child(cx.text("meet.lobby.ready")),
                    ),
            )
            .children(self.others(cx))
            .children(self.keeps(cx))
            .children(self.heard(cx))
    }

    /// The ways in, and why the last one led nowhere.
    fn draw_ways(&self, cx: &mut Context<Self>) -> Div {
        let paint = cx.paint();
        let room = self.room.read(cx);
        let joins = room.stand == Stand::Joining;
        // Nobody goes in before it is known what is kept of them.
        let saves = self.kept.as_ref().is_some_and(|kept| kept.read(cx).saves());
        let problem = room.problem.clone();
        // Whoever has to be let in is told so before they ask, by what the meeting lets in.
        let asks = room
            .meeting
            .ready()
            .is_some_and(|meeting| meeting.access == "restricted" && meeting.you == "none");
        let elsewhere = room.stand == Stand::Elsewhere;
        let button =
            |id: &'static str, text: &str, way: Way, first: bool, cx: &mut Context<Self>| {
                let button = button(id)
                    .label(cx.text(text))
                    .w_full()
                    .h(px(40.))
                    .loading(joins && first)
                    .disabled(joins || saves)
                    .on_click(cx.listener(move |lobby, _, _, cx| lobby.join(way.clone(), cx)));
                let button = if first { button.primary() } else { button };
                div().relative().child(button.named(id))
            };
        let ways = if elsewhere {
            let here = Way {
                handover: true,
                ..Way::default()
            };
            let listens = Way {
                listens: true,
                ..Way::default()
            };
            column()
                .gap(px(8.))
                .child(
                    div()
                        .pb(px(4.))
                        .text_color(paint.on_surface_variant)
                        .child(cx.text("meet.lobby.elsewhere")),
                )
                .child(button("move-here", "meet.lobby.moveHere", here, true, cx))
                .child(button("listen", "meet.lobby.listen", listens, false, cx))
        } else {
            let text = if asks {
                "meet.lobby.ask"
            } else {
                "meet.lobby.join"
            };
            column().child(button("join", text, Way::default(), true, cx))
        };
        column()
            .gap(px(12.))
            .child(ways)
            .children(problem.map(|problem| {
                div()
                    .text_color(paint.error)
                    .child(problem)
                    .named("lobby-problem")
            }))
    }
}

/// How loud somebody is: a few bars that fill from the left.
fn meter(level: f32, on: gpui::Hsla, off: gpui::Hsla) -> Div {
    // The ear hears a tenth of the loudest as about half of it.
    let filled = (level.clamp(0., 1.).sqrt() * 5.).ceil() as usize;
    row().gap(px(2.)).children((0..5).map(|at| {
        div()
            .w(px(3.))
            .h(px(12.))
            .rounded_full()
            .bg(if at < filled { on } else { off })
    }))
}

impl Render for Lobby {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let room = self.room.clone();
        match &self.room.read(cx).is_known() {
            Loaded::Waiting => return div().size_full().child(waiting(cx)).into_any_element(),
            Loaded::Failed(error) => {
                let again = move |_: &_, _: &mut Window, cx: &mut App| {
                    room.update(cx, Room::look);
                };
                let failed = failed(error, again, cx);
                return div().size_full().child(failed).into_any_element();
            }
            Loaded::Ready(_) => {}
        }
        let paint = cx.paint();
        let narrow = self.width < NARROW;
        let wide = if narrow {
            (self.width - 48.).clamp(240., 560.)
        } else {
            (self.width - SIDE - 160.).clamp(360., 760.)
        };
        let tall = wide * 9. / 16.;
        let problems = [&self.microphone.problem, &self.camera.problem];
        let problems: Vec<_> = problems
            .into_iter()
            .flatten()
            .map(|failure| cx.text(look::failed(failure, false)))
            .collect();
        let seen = if self.camera.on {
            "meet.lobby.seen"
        } else {
            "meet.lobby.named"
        };
        // What one came for, joining, stands above them.
        let agents = self.agents.clone();
        let agents = agents.map(|agents| {
            let both = wide + if narrow { 0. } else { APART + SIDE };
            // As wide as the picture and under it.
            div().w(px(both)).child(div().w(px(wide)).child(agents))
        });
        let left = column()
            .items_center()
            .gap(px(12.))
            .child(self.preview(wide, cx))
            .child(
                row()
                    .w(px(wide))
                    .flex_wrap()
                    .justify_center()
                    .gap(px(8.))
                    .child(self.device("microphones", "mic", DeviceKind::Microphone, cx))
                    .child(self.device("cameras", "videocam", DeviceKind::Camera, cx))
                    .child(
                        self.device("speakers", "volume_up", DeviceKind::Speaker, cx)
                            // Trying it is something else than choosing it.
                            .child(div().w(px(1.)).h(px(20.)).bg(paint.outline_variant))
                            .child(
                                div().relative().child(
                                    small_button("chime")
                                        .ghost()
                                        .icon(symbol("play_arrow"))
                                        .label(cx.text(if self.chimes {
                                            "meet.devices.testing"
                                        } else {
                                            "meet.devices.test"
                                        }))
                                        .disabled(self.chimes)
                                        .on_click(cx.listener(|lobby, _, window, cx| {
                                            lobby.chime(window, cx);
                                        }))
                                        .named("chime"),
                                ),
                            ),
                    ),
            )
            .children(problems.into_iter().map(|problem| {
                div()
                    .max_w(px(wide))
                    .text_center()
                    .text_color(paint.error)
                    .child(problem)
            }))
            .child(
                div()
                    .max_w(px(wide))
                    .text_center()
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(paint.on_surface_variant)
                    .child(cx.text(seen)),
            );
        let (into, ways) = (self.draw_into(cx), self.draw_ways(cx));
        // In a narrow window all of it is one column, longer than the window. The way in stays in sight under it.
        let (both, foot) = if narrow {
            let foot = row().flex_none().justify_center().px(px(24.)).py(px(12.));
            let foot = foot.border_t_1().border_color(paint.divider_soft);
            let both = column().items_center().gap(px(24.));
            let both = both.child(left).child(into.w(px(wide)));
            (both, Some(foot.child(ways.w(px(wide)))))
        } else {
            // It stands in the middle of the picture, whatever is said below that.
            let side = column().w(px(SIDE)).min_h(px(tall)).flex_none();
            let side = side.justify_center().gap(px(20.)).child(into).child(ways);
            let both = row().items_start().gap(px(APART));
            (both.child(left).child(side), None)
        };
        // In the middle by what stands here as a rule, not by what is there already. The agents come a moment later, and
        // the way in must not move from under the pointer then.
        let free = f32::from(window.viewport_size().height) - FRAME - tall - BELOW;
        let top = if narrow { 24. } else { (free / 2.).max(24.) };
        let all = div()
            .id("lobby")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .child(
                column()
                    .w_full()
                    .items_center()
                    .gap(px(24.))
                    .p(px(24.))
                    .pt(px(top))
                    .child(both)
                    .children(agents),
            )
            .named("lobby");
        column()
            .size_full()
            .child(all)
            .children(foot)
            .into_any_element()
    }
}
