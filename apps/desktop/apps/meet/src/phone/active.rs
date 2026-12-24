//! A call to a telephone, from its first ring to its end, on the dark ground every call has.

use super::{
    Change, Phone,
    facts::Call,
    keypad::{self, LOW, Measure},
};
use crate::{
    call::look::{Tone, dark, filled, icon_of, round},
    page::names::Names,
};
use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, FocusHandle, FontWeight, KeyDownEvent, Role,
    SharedString, Subscription, Task, Window, div, prelude::*, px,
};
use gpui_component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    menu::DropdownMenu,
};
use ows_calls::engine::DeviceKind;
use ows_ui::{
    Named, Paints, When, Words,
    fields::{Offer, panel, problem, select},
    parts::{button, column, field, glyph, quiet, row, symbol},
    people::person,
    when::length,
};
use std::time::{Duration, SystemTime};

/// How much room the call takes: in a low window its end stays in sight.
#[derive(Clone, Copy)]
struct Fit {
    face: f32,
    disc: f32,
    /// Above and below everything, between its parts, and between two rows of discs.
    pad: f32,
    gap: f32,
    rows: f32,
}
impl Fit {
    fn of(window: &Window) -> Self {
        let height = f32::from(window.viewport_size().height);
        if height > LOW {
            return Self {
                face: 96.,
                disc: 64.,
                pad: 36.,
                gap: 20.,
                rows: 20.,
            };
        }
        // From the client's least height to where there is room for all of it.
        let share = ((height - 560.) / (LOW - 560.)).clamp(0., 1.);
        let between = |least: f32, most: f32| least + (most - least) * share;
        Self {
            face: between(60., 96.),
            disc: between(54., 64.),
            pad: between(14., 24.),
            gap: between(8., 20.),
            rows: between(10., 20.),
        }
    }
}

pub struct Active {
    phone: Entity<Phone>,
    names: Entity<Names>,
    focus: FocusHandle,
    keys: bool,
    _tick: Task<()>,
    _subscriptions: Vec<Subscription>,
}

/// The name at the other end, or the number, or that nobody knows.
pub fn title(call: &Call, names: &Names, cx: &App) -> SharedString {
    match &call.peer {
        Some(peer) if call.line.is_none() && names.member(peer).is_some() => names.name(peer, cx),
        _ if call.number.is_empty() => cx.text("meet.phone.unknown"),
        _ => call.number.clone().into(),
    }
}
/// The line a call goes over, or that it stays in the house.
pub fn line(call: &Call, cx: &App) -> SharedString {
    match &call.line_name {
        Some(name) => name.clone().into(),
        None => cx.text("meet.phone.internal"),
    }
}

fn now() -> i64 {
    let now = SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default();
    now.as_millis() as i64
}

impl Active {
    pub fn new(phone: Entity<Phone>, names: Entity<Names>, cx: &mut Context<Self>) -> Self {
        let subscriptions = vec![
            cx.observe(&phone, |this, phone, cx| {
                let call = phone.read(cx).call().cloned();
                match call {
                    Some(call) => this.names.update(cx, |names, cx| names.want(call.peer, cx)),
                    None => this.keys = false,
                }
                cx.notify();
            }),
            cx.observe(&names, |_, _, cx| cx.notify()),
        ];
        // The time of the call goes on while nothing else happens.
        let tick = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let told = this.update(cx, |this, cx| {
                    let call = this.phone.read(cx).call();
                    if call.is_some_and(|call| call.answered.is_some()) {
                        cx.notify();
                    }
                });
                if told.is_err() {
                    return;
                }
            }
        });
        Self {
            phone,
            names,
            focus: cx.focus_handle(),
            keys: false,
            _tick: tick,
            _subscriptions: subscriptions,
        }
    }

    fn draw_face(&self, call: &Call, size: f32, cx: &App) -> AnyElement {
        let paint = dark(cx);
        let names = self.names.read(cx);
        let member = call.peer.as_ref().filter(|_| call.line.is_none());
        match member.and_then(|id| names.member(id)) {
            Some(member) => {
                let (name, picture) = (member.name.clone(), member.picture.clone());
                person(&member.user_id, name, picture, size, cx).into_any_element()
            }
            None => row()
                .justify_center()
                .size(px(size))
                .rounded_full()
                .bg(paint.surface_container_high)
                .child(symbol("call-fill").size(px(size * 0.46)))
                .into_any_element(),
        }
    }

    /// Who it is and how the call stands, with their picture where there is room for one.
    fn draw_party(&self, call: &Call, fit: Option<Fit>, status: SharedString, cx: &App) -> Div {
        let small = fit.is_none();
        let paint = dark(cx);
        let counts = call.answered.is_some() && !call.held;
        let state = div()
            .id("telephone-state")
            .role(if counts { Role::Timer } else { Role::Status })
            .relative()
            .text_size(px(16.))
            .font_weight(FontWeight::MEDIUM)
            .child(status)
            .named("telephone-state");
        let face = fit.map(|fit| self.draw_face(call, fit.face, cx));
        let under_it = fit.map_or(0., |fit| fit.gap * 0.6);
        let name = title(call, self.names.read(cx), cx);
        let member = name.as_ref() != call.number.as_str() && !call.number.is_empty();
        let under = if member && call.line.is_none() {
            let number = [("number", call.number.clone().into())];
            cx.text_with("meet.phone.extension", &number)
        } else {
            line(call, cx)
        };
        column()
            .items_center()
            .max_w_full()
            .gap(px(if small { 2. } else { 6. }))
            .children(face)
            .child(div().pt(px(under_it)).child(state))
            .child(
                div()
                    .max_w_full()
                    .truncate()
                    .text_size(px(if small { 22. } else { 28. }))
                    .line_height(px(if small { 28. } else { 36. }))
                    .font_weight(FontWeight::MEDIUM)
                    .child(ows_ui::cut::cut(name)),
            )
            .child(div().text_color(paint.on_surface_variant).child(under))
    }

    /// A control as a disc with its name under it.
    fn disc(id: &'static str, button: Button, size: f32, name: SharedString, cx: &App) -> Div {
        column()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .relative()
                    .child(button.size(px(size)).rounded_full().named(id)),
            )
            .child(
                div()
                    .max_w_full()
                    .text_center()
                    .text_size(px(12.))
                    .line_height(px(18.))
                    .text_color(dark(cx).on_surface)
                    .child(name),
            )
    }

    fn draw_ringing(&self, call: &Call, fit: Fit, cx: &mut Context<Self>) -> Div {
        let paint = dark(cx);
        let busy = self.phone.read(cx).busy;
        let light = cx.paint();
        let declines = round(
            "phone-decline",
            "call_end-fill",
            cx.text("meet.ring.decline"),
            Tone::Leave,
            (fit.disc, fit.disc),
            cx,
        );
        let declines = declines
            .disabled(busy)
            .on_click(cx.listener(|this, _, _, cx| {
                this.phone.update(cx, |phone, cx| phone.hang_up(cx));
            }));
        let answers = filled(button("phone-answer"), light.success, light.surface, cx)
            .with_size(icon_of(24.))
            .icon(glyph("call-fill"))
            .accessibility_label(cx.text("meet.phone.answer"))
            .loading(busy)
            .on_click(cx.listener(|this, _, _, cx| {
                this.phone.update(cx, |phone, cx| phone.answer(cx));
            }));
        self.ground(paint.surface, fit.pad, fit.gap)
            .child(self.draw_party(call, Some(fit), cx.text("meet.phone.incoming"), cx))
            .child(
                row()
                    .items_start()
                    .w(px(300.))
                    .child(Self::disc(
                        "phone-decline",
                        declines,
                        fit.disc,
                        cx.text("meet.ring.decline"),
                        cx,
                    ))
                    .child(Self::disc(
                        "phone-answer",
                        answers,
                        fit.disc,
                        cx.text("meet.phone.answer"),
                        cx,
                    )),
            )
    }

    fn ground(&self, ground: gpui::Hsla, pad: f32, gap: f32) -> Div {
        column()
            .flex_1()
            .size_full()
            .min_h_0()
            .items_center()
            .justify_between()
            .px(px(16.))
            .py(px(pad))
            .gap(px(gap))
            .rounded(px(12.))
            .bg(ground)
    }

    fn draw_tools(&self, call: &Call, fit: Fit, cx: &mut Context<Self>) -> Div {
        let phone = self.phone.read(cx);
        let (muted, keys) = (phone.muted, phone.takes_keys());
        let held = call.held;
        let size = (fit.disc, fit.disc);
        let plain =
            |id, icon, name: &str, cx: &App| round(id, icon, cx.text(name), Tone::Plain, size, cx);

        let audio = plain("phone-audio", "volume_up", "meet.phone.audioDevice", cx);
        let audio = audio.on_click(cx.listener(|this, _, window, cx| {
            let view = cx.new(|cx| Sound::new(this.phone.clone(), cx));
            panel(
                |cx| cx.text("meet.phone.audioDevice"),
                420.,
                view,
                window,
                cx,
            );
        }));
        let details = plain("phone-details", "info", "meet.phone.details", cx);
        let details = details.on_click(cx.listener(|this, _, window, cx| {
            let view = cx.new(|cx| Details::new(this.phone.clone(), cx));
            panel(|cx| cx.text("meet.phone.details"), 420., view, window, cx);
        }));
        let (icon, name, tone) = if muted {
            ("mic_off-fill", "meet.phone.unmute", Tone::Off)
        } else {
            ("mic-fill", "meet.phone.mute", Tone::Plain)
        };
        let mute = round("phone-mute", icon, cx.text(name), tone, size, cx);
        let mute = mute.on_click(cx.listener(|this, _, _, cx| {
            this.phone.update(cx, |phone, cx| phone.mute(cx));
        }));
        let small = plain(
            "phone-minimize",
            "close_fullscreen",
            "meet.phone.minimize",
            cx,
        );
        let small = small.on_click(cx.listener(|this, _, _, cx| {
            this.phone.update(cx, |phone, cx| phone.look_away(true, cx));
        }));
        let why =
            (!keys && !held && call.state == "connected").then(|| cx.text("meet.phone.noKeys"));
        let keypad = plain("phone-keys", "dialpad", "meet.phone.keypad", cx)
            .disabled(!keys)
            .when_some(why, |keypad, why| keypad.tooltip(why))
            .on_click(cx.listener(|this, _, window, cx| {
                this.keys = true;
                this.focus.focus(window, cx);
                cx.notify();
            }));
        let tool =
            |id, button, name: &str, cx: &App| Self::disc(id, button, fit.disc, cx.text(name), cx);
        column()
            .w_full()
            .max_w(px(348.))
            .gap(px(fit.rows))
            .child(
                row()
                    .items_start()
                    .child(tool("phone-audio", audio, "meet.phone.audioDevice", cx))
                    .child(tool("phone-details", details, "meet.phone.details", cx))
                    .child(tool("phone-mute", mute, name, cx)),
            )
            .child(
                row()
                    .items_start()
                    .child(tool("phone-minimize", small, "meet.phone.minimize", cx))
                    .child(tool(
                        "phone-end",
                        self.draw_end(fit.disc, cx),
                        "meet.phone.end",
                        cx,
                    ))
                    .child(tool("phone-keys", keypad, "meet.phone.keypad", cx)),
            )
    }

    fn draw_end(&self, size: f32, cx: &mut Context<Self>) -> Button {
        let name = cx.text("meet.phone.end");
        round(
            "phone-end",
            "call_end-fill",
            name,
            Tone::Leave,
            (size, size),
            cx,
        )
        .disabled(self.phone.read(cx).busy)
        .on_click(cx.listener(|this, _, _, cx| {
            this.phone.update(cx, |phone, cx| phone.hang_up(cx));
        }))
    }

    /// Holding the call and giving it to somebody else, once it is answered.
    fn draw_second(&self, call: &Call, cx: &mut Context<Self>) -> Option<Div> {
        // Somebody else holds it: only they let it go on.
        if call.state != "connected" || (call.held && !call.mine) {
            return None;
        }
        let phone = self.phone.read(cx);
        let (busy, others) = (phone.busy, phone.status.others(call).next().is_some());
        let paint = dark(cx);
        let (icon, name, ground, ink) = if call.mine {
            (
                "play_arrow",
                "meet.phone.resume",
                paint.primary,
                paint.on_primary,
            )
        } else {
            (
                "pause",
                "meet.phone.hold",
                paint.surface_container_high,
                paint.on_surface,
            )
        };
        let change = if call.mine {
            Change::Resume
        } else {
            Change::Hold
        };
        let second = |id, icon, name: &str, ground, ink, cx: &App| {
            filled(button(id), ground, ink, cx)
                .h(px(42.))
                .px(px(20.))
                .rounded_full()
                .disabled(busy)
                .icon(glyph(icon).size(px(18.)))
                .label(cx.text(name))
        };
        let hold = second("phone-hold", icon, name, ground, ink, cx).on_click(cx.listener(
            move |this, _, _, cx| {
                let change = change.clone();
                this.phone.update(cx, |phone, cx| phone.change(change, cx));
            },
        ));
        let transfer = others.then(|| {
            let (name, ground) = ("meet.phone.transfer", paint.surface_container_high);
            let button = second(
                "phone-transfer",
                "arrow_outward",
                name,
                ground,
                paint.on_surface,
                cx,
            );
            let button = button.on_click(cx.listener(|this, _, window, cx| {
                let (phone, names) = (this.phone.clone(), this.names.clone());
                let view = cx.new(|cx| Transfer::new(phone, names, cx));
                panel(|cx| cx.text("meet.phone.transfer"), 420., view, window, cx);
            }));
            div().relative().child(button.named("phone-transfer"))
        });
        Some(
            row()
                .gap(px(8.))
                .child(div().relative().child(hold.named("phone-hold")))
                .children(transfer),
        )
    }

    fn status(call: &Call, cx: &App) -> SharedString {
        match (call.held, call.answered) {
            (true, _) => cx.text("meet.phone.held"),
            (_, Some(answered)) => length(((now() - answered) / 1000).max(0)).into(),
            _ if call.state == "ringing" => cx.text("meet.phone.ringing"),
            _ => cx.text("meet.phone.connecting"),
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.keys || event.keystroke.modifiers.modified() {
            return;
        }
        let typed = event.keystroke.key_char.as_deref().unwrap_or_default();
        match typed.chars().next() {
            _ if event.keystroke.key == "escape" => self.keys = false,
            Some(key @ ('0'..='9' | '*' | '#')) if !event.is_held => {
                self.phone.update(cx, |phone, cx| phone.press(key, cx));
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn draw_keys(&self, call: &Call, window: &Window, cx: &mut Context<Self>) -> Div {
        let paint = dark(cx);
        let measure = Measure::of(window);
        let dress = |key: char, button: Button| {
            button.on_click(cx.listener(move |this, _, _, cx| {
                this.phone.update(cx, |phone, cx| phone.press(key, cx));
            }))
        };
        let keys = keypad::keys(measure, &paint, false, dress, cx);
        let end = self.draw_end(measure.key, cx).named("phone-end");
        let hide = button("hide-keys")
            .ghost()
            .label(cx.text("meet.phone.hideKeys"))
            .text_color(paint.on_surface)
            .on_click(cx.listener(|this, _, _, cx| {
                this.keys = false;
                cx.notify();
            }));
        let fit = Fit::of(window);
        // More of it than elsewhere is needed for the keys.
        let low = f32::from(window.viewport_size().height) <= LOW;
        let pad = if low { 12. } else { fit.pad };
        self.ground(paint.surface, pad, fit.gap)
            .child(self.draw_party(call, None, Self::status(call, cx), cx))
            .child(
                column()
                    .items_center()
                    .gap(px(measure.row + 6.))
                    .child(keys)
                    .child(div().relative().child(end))
                    .child(div().relative().child(hide.named("hide-keys"))),
            )
    }
}

impl Render for Active {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let paint = dark(cx);
        let phone = self.phone.read(cx);
        let (call, trouble) = (phone.call().cloned(), phone.problem);
        let trouble =
            trouble.map(|trouble| problem(cx.text(trouble.text()), cx).into_any_element());
        let fit = Fit::of(window);
        let stage = call.map(|call| {
            if call.rings() {
                self.draw_ringing(&call, fit, cx)
            } else if self.keys && !call.held {
                self.draw_keys(&call, window, cx)
            } else {
                self.ground(paint.surface, fit.pad, fit.gap)
                    .child(self.draw_party(&call, Some(fit), Self::status(&call, cx), cx))
                    .children(self.draw_second(&call, cx))
                    .child(self.draw_tools(&call, fit, cx))
            }
        });
        column()
            .id("telephone")
            .role(Role::Region)
            .aria_label(cx.text("meet.phone.current"))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .w_full()
            .max_w(px(460.))
            .h_full()
            .max_h(px(700.))
            .rounded(px(12.))
            .overflow_hidden()
            .bg(paint.surface)
            .text_color(paint.on_surface)
            .children(stage)
            .children(trouble.map(|trouble| div().p(px(12.)).child(trouble)))
            .named("telephone")
    }
}

/// The microphone and the speaker of the call.
struct Sound {
    phone: Entity<Phone>,
    _observed: Vec<Subscription>,
}
impl Sound {
    fn new(phone: Entity<Phone>, cx: &mut Context<Self>) -> Self {
        let desk = crate::call::look_at_devices(cx);
        let observed = vec![
            cx.observe(&phone, |_, _, cx| cx.notify()),
            cx.observe(&desk, |_, _, cx| cx.notify()),
        ];
        Self {
            phone,
            _observed: observed,
        }
    }

    fn draw(&self, kind: DeviceKind, cx: &mut Context<Self>) -> Div {
        let (microphone, speaker) = self.phone.read(cx).devices();
        let speaks = kind == DeviceKind::Speaker;
        let (id, label, now) = if speaks {
            ("phone-speaker", "meet.devices.speaker", speaker)
        } else {
            ("phone-microphone", "meet.devices.microphone", microphone)
        };
        let name = crate::call::devices::name(kind, now.as_deref(), cx);
        let phone = self.phone.clone();
        let chosen = move |device: Option<String>, cx: &mut App| {
            phone.update(cx, |phone, cx| match kind {
                DeviceKind::Speaker => phone.use_speaker(device, cx),
                _ => phone.use_microphone(device, cx),
            });
        };
        let button =
            button(id)
                .label(name)
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, cx| {
                    crate::call::devices::list(menu, kind, now.as_deref(), chosen.clone(), cx)
                });
        let button = div().relative().child(button).named(id);
        field(cx.text(label), div().flex().child(button), cx)
    }
}
impl Render for Sound {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let trouble = self.phone.read(cx).problem;
        let trouble =
            trouble.map(|trouble| problem(cx.text(trouble.text()), cx).into_any_element());
        column()
            .pt(px(8.))
            .gap(px(16.))
            .child(self.draw(DeviceKind::Speaker, cx))
            .child(self.draw(DeviceKind::Microphone, cx))
            .children(trouble)
    }
}

/// What is known of the call: its line, both numbers, how it sounds and since when it is.
struct Details {
    phone: Entity<Phone>,
    _observed: Subscription,
}
impl Details {
    fn new(phone: Entity<Phone>, cx: &mut Context<Self>) -> Self {
        let observed = cx.observe(&phone, |_, _, cx| cx.notify());
        Self {
            phone,
            _observed: observed,
        }
    }
}
impl Render for Details {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let phone = self.phone.read(cx);
        let mut facts: Vec<(&str, SharedString)> = vec![];
        if let Some(call) = phone.call() {
            let own = match &call.line {
                Some(id) => phone.status.line(id).map(|line| line.number.clone()),
                None => Some(phone.status.number.clone()),
            };
            let own = own.map(SharedString::from);
            let other = if call.number.is_empty() {
                cx.text("meet.phone.unknown")
            } else {
                call.number.clone().into()
            };
            let (caller, recipient) = if call.incoming {
                (Some(other), own)
            } else {
                (own, Some(other))
            };
            facts.push(("meet.phone.line", line(call, cx)));
            facts.extend(caller.map(|number| ("meet.phone.caller", number)));
            facts.extend(recipient.map(|number| ("meet.phone.recipient", number)));
            let format = phone.format().map(|format| format.to_uppercase().into());
            facts.extend(format.map(|format| ("meet.phone.encoding", format)));
            facts.push(("meet.phone.started", cx.long(call.at)));
        }
        let facts = facts.into_iter().map(|(label, value)| {
            row()
                .justify_between()
                .gap(px(16.))
                .child(quiet(cx.text(label), cx))
                .child(div().min_w_0().text_right().child(value))
        });
        column().pt(px(8.)).gap(px(16.)).children(facts)
    }
}

/// Gives the call to somebody else in the house.
struct Transfer {
    phone: Entity<Phone>,
    names: Entity<Names>,
    to: String,
    _observed: Vec<Subscription>,
}
impl Transfer {
    fn new(phone: Entity<Phone>, names: Entity<Names>, cx: &mut Context<Self>) -> Self {
        let members = phone.read(cx).status.extensions.iter();
        let members: Vec<_> = members.map(|one| one.user.clone()).collect();
        names.update(cx, |names, cx| names.want(members, cx));
        let observed = vec![
            cx.observe(&phone, |_, _, cx| cx.notify()),
            cx.observe(&names, |_, _, cx| cx.notify()),
        ];
        Self {
            phone,
            names,
            to: String::new(),
            _observed: observed,
        }
    }
}
impl Render for Transfer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let phone = self.phone.read(cx);
        let names = self.names.read(cx);
        let none = Offer::new("", cx.text("meet.phone.choose"));
        let others = phone.call().into_iter();
        let others = others.flat_map(|call| phone.status.others(call));
        let others = others.map(|one| {
            let name = names.name(&one.user, cx);
            Offer::new(&one.user, format!("{name} · {}", one.number))
        });
        let offers: Vec<_> = std::iter::once(none).chain(others).collect();
        // The call may be over, or somebody may have lost their number, while this is open.
        let known = offers.iter().any(|offer| offer.value == self.to);
        let ready = known && !self.to.is_empty() && !phone.busy;
        let this = cx.entity().downgrade();
        let set = move |to: String, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |this, cx| {
                this.to = to;
                cx.notify();
            });
        };
        let to = select("transfer-to", &self.to, offers, false, set);
        column()
            .gap(px(16.))
            .child(quiet(cx.text("meet.phone.transferHint"), cx))
            .child(field(cx.text("meet.phone.target"), to, cx))
            .child(
                row().justify_end().child(
                    div().relative().child(
                        button("transfer")
                            .primary()
                            .icon(glyph("arrow_outward").size(px(18.)))
                            .label(cx.text("meet.phone.transfer"))
                            .disabled(!ready)
                            .on_click(cx.listener(|this, _, window, cx| {
                                let change = Change::Transfer(this.to.clone());
                                this.phone.update(cx, |phone, cx| phone.change(change, cx));
                                gpui_component::WindowExt::close_dialog(window, cx);
                            }))
                            .named("transfer"),
                    ),
                ),
            )
    }
}
