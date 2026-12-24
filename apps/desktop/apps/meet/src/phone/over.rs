//! What of a telephone call is there whichever app is open: a telephone that rings, and the strip that leads back to
//! the call the person is in.

use super::{
    Phone,
    active::{line, title},
    facts::Call,
};
use crate::{
    call::{
        Desk,
        look::{Tone, dark, filled, round},
    },
    page::names::Names,
};
use gpui::{
    Anchor, AnyElement, AnyView, App, AppContext, Context, Div, Entity, FontWeight, Render, Role,
    SharedString, Subscription, Task, Window, anchored, deferred, div, point, prelude::*, px,
};
use gpui_component::Disableable;
use ows_ui::{
    Named, Paints, Route, Words,
    fields::problem,
    open,
    parts::{button, column, glyph, row, symbol},
};
use std::time::Duration;

/// How often the chime of a telephone sounds.
const CHIME: Duration = Duration::from_millis(3500);

pub struct Over {
    phone: Entity<Phone>,
    names: Entity<Names>,
    /// The call the chime sounds for.
    chimes: Option<(String, Task<()>)>,
    _subscriptions: Vec<Subscription>,
}

/// The view that shows a telephone that rings and the strip, for `ows_ui::workspace::over`.
pub fn ringing(window: &mut Window, cx: &mut App) -> AnyView {
    let phone = Phone::of(cx);
    phone.update(cx, Phone::begin);
    let view = cx.new(|cx| {
        let names = cx.new(|_| Names::default());
        let (desk, handle) = (Desk::of(cx), window.window_handle());
        let subscriptions = vec![
            cx.observe(&phone, move |_: &mut Over, _, cx| {
                cx.notify();
                // The window is asked for once what changed is told to everybody.
                let over = cx.entity();
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, window, cx| {
                        over.update(cx, |over, cx| over.ring(window, cx));
                    });
                });
            }),
            cx.observe(&names, |_, _, cx| cx.notify()),
            // The place for calls came to be shown, or went.
            cx.observe(&desk, |_, _, cx| cx.notify()),
        ];
        Over {
            phone,
            names,
            chimes: None,
            _subscriptions: subscriptions,
        }
    });
    view.into()
}

/// Leads to the call, wherever the person is.
fn back(window: &mut Window, cx: &mut App) {
    Phone::of(cx).update(cx, |phone, cx| phone.look_away(false, cx));
    open(Route::of(["meet", "calls"]), window, cx);
}

impl Over {
    /// Sounds as long as the telephone rings, and tells whoever looks elsewhere.
    fn ring(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let call = self.phone.read(cx).call().cloned();
        let peer = call.as_ref().and_then(|call| call.peer.clone());
        self.names.update(cx, |names, cx| names.want(peer, cx));
        let call = call.filter(|call| call.rings() && !call.other);
        let known = self.chimes.as_ref().map(|(id, _)| id.as_str());
        if known == call.as_ref().map(|call| call.id.as_str()) {
            return;
        }
        self.chimes = None;
        let Some(call) = call else { return };
        if !window.is_window_active() {
            window.request_attention();
        }
        // It does not sound over a call the person is talking in.
        let engine = crate::call::library(cx).filter(|_| !crate::call::goes_on(cx));
        let sounds = cx.spawn(async move |_, cx| {
            while let Some(engine) = engine.clone() {
                let _ = ows_ui::work::aside(move || engine.chime(None)).await;
                cx.background_executor().timer(CHIME).await;
            }
        });
        self.chimes = Some((call.id, sounds));
    }

    fn draw_card(&self, call: &Call, cx: &mut Context<Self>) -> AnyElement {
        let paint = cx.paint();
        let phone = self.phone.read(cx);
        let busy = phone.busy;
        let trouble = phone.problem;
        let trouble =
            trouble.map(|trouble| problem(cx.text(trouble.text()), cx).into_any_element());
        let name = title(call, self.names.read(cx), cx);
        let kind = cx.text("meet.phone.incoming");
        let lead = format!("{kind} · {}", line(call, cx));
        let action = |id, icon: &str, text: &str, ground, cx: &App| {
            filled(button(id), ground, paint.surface, cx)
                .h(px(40.))
                .flex_1()
                .rounded_full()
                .icon(glyph(icon))
                .label(cx.text(text))
                .disabled(busy)
        };
        let declines = action(
            "phone-ring-decline",
            "call_end-fill",
            "meet.ring.decline",
            paint.error,
            cx,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.phone.update(cx, |phone, cx| phone.hang_up(cx));
        }))
        .named("phone-ring-decline");
        let answers = action(
            "phone-ring-answer",
            "call",
            "meet.phone.answer",
            paint.success,
            cx,
        )
        .on_click(cx.listener(|this, _, window, cx| {
            this.phone.update(cx, |phone, cx| phone.answer(cx));
            // Who has another call is told here that it comes first, and stays where they are.
            if this.phone.read(cx).busy {
                back(window, cx);
            }
        }))
        .named("phone-ring-answer");
        column()
            .id("phone-ring")
            .role(Role::AlertDialog)
            .aria_label(SharedString::from(format!("{name}, {lead}")))
            .w(px(340.))
            .p(px(20.))
            .gap(px(16.))
            .rounded(px(12.))
            .shadow_xl()
            .occlude()
            .bg(paint.surface_container_high)
            .text_color(paint.on_surface)
            .child(
                row()
                    .gap(px(16.))
                    .child(
                        row()
                            .justify_center()
                            .flex_none()
                            .size(px(48.))
                            .rounded_full()
                            .bg(paint.primary_container)
                            .text_color(paint.on_primary_container)
                            .child(symbol("call-fill").size(px(24.))),
                    )
                    .child(
                        column()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(20.))
                                    .line_height(px(28.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(ows_ui::cut::cut(name)),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_color(paint.on_surface_variant)
                                    .child(ows_ui::cut::cut(lead)),
                            ),
                    ),
            )
            .children(trouble)
            .child(
                row()
                    .gap(px(8.))
                    .child(div().relative().flex_1().flex().child(declines))
                    .child(div().relative().flex_1().flex().child(answers)),
            )
            .named("phone-ring")
            .into_any_element()
    }

    fn draw_strip(&self, call: &Call, cx: &mut Context<Self>) -> Div {
        let paint = dark(cx);
        let phone = self.phone.read(cx);
        let (icon, text, tone) = if phone.muted {
            ("mic_off-fill", "meet.phone.unmute", Tone::Off)
        } else {
            ("mic-fill", "meet.phone.mute", Tone::Plain)
        };
        let busy = phone.busy;
        let mute = round(
            "phone-strip-mute",
            icon,
            cx.text(text),
            tone,
            (40., 40.),
            cx,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.phone.update(cx, |phone, cx| phone.mute(cx));
        }))
        .named("phone-strip-mute");
        let end = cx.text("meet.phone.end");
        let ends = round(
            "phone-strip-end",
            "call_end-fill",
            end,
            Tone::Leave,
            (56., 40.),
            cx,
        )
        .disabled(busy)
        .on_click(cx.listener(|this, _, _, cx| {
            this.phone.update(cx, |phone, cx| phone.hang_up(cx));
        }))
        .named("phone-strip-end");
        let (ground, ink) = (paint.primary_container, paint.on_primary_container);
        let leads = filled(button("phone-back"), ground, ink, cx)
            .h(px(40.))
            .rounded_full()
            .label(cx.text("meet.phone.return"))
            .on_click(|_, window, cx| back(window, cx))
            .named("phone-back");
        let held = call.held.then(|| {
            div()
                .text_size(px(12.))
                .text_color(paint.on_surface_variant)
                .child(cx.text("meet.phone.held"))
        });
        row()
            .flex_none()
            .h(px(64.))
            .px(px(16.))
            .gap(px(12.))
            .bg(paint.surface_container)
            .text_color(paint.on_surface)
            .child(
                div()
                    .flex_none()
                    .size(px(8.))
                    .rounded_full()
                    .bg(if call.held {
                        paint.warning
                    } else {
                        paint.success
                    }),
            )
            .child(
                column()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(ows_ui::cut::cut(title(call, self.names.read(cx), cx))),
                    )
                    .children(held),
            )
            .child(div().relative().child(mute))
            .child(div().relative().child(leads))
            .child(div().relative().child(ends))
            .named("phone-strip")
    }
}

impl Render for Over {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let phone = self.phone.read(cx);
        // Where the place for calls is shown, it shows the call itself.
        let elsewhere = phone.away || !phone.shown;
        let call = phone.call().cloned();
        let call = call.filter(|call| !call.other && elsewhere);
        let (rings, goes_on) = match call {
            Some(call) if call.rings() => (Some(call), None),
            call => (None, call),
        };
        let strip = goes_on.map(|call| self.draw_strip(&call, cx));
        let corner = point(window.viewport_size().width - px(16.), px(56.));
        let card = rings.map(|call| {
            let place = anchored().anchor(Anchor::TopRight).position(corner);
            deferred(place.child(self.draw_card(&call, cx))).with_priority(1)
        });
        column().flex_none().children(card).children(strip)
    }
}
