//! A telephone call that was, among the others.

use super::{
    Phone,
    active::{line, title},
    facts::Record,
};
use crate::page::names::Names;
use gpui::{AnyElement, App, SharedString, Window, div, prelude::*, px};
use gpui_component::{Sizable, button::Button};
use ows_ui::{
    Named, Paints, When, Words,
    parts::{column, quiet, row, symbol},
    when::length,
};

/// How it ended, in a word. A result this client does not know yet reads as one that was cut off.
fn result(record: &Record) -> &'static str {
    match record.result.as_str() {
        "ended" => "meet.phone.ended",
        "missed" => "meet.phone.missed",
        "declined" => "meet.phone.declined",
        "cancelled" => "meet.phone.cancelled",
        "failed" => "meet.phone.failed",
        "busy" => "meet.phone.busy",
        "transferred" => "meet.phone.transferred",
        "elsewhere" => "meet.phone.elsewhere",
        _ => "meet.phone.interrupted",
    }
}

/// `again` puts its number into the field: it is looked at again before it is dialed again.
pub fn draw(
    record: &Record,
    phone: &Phone,
    names: &Names,
    again: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let paint = cx.paint();
    let call = &record.call;
    let way = if call.incoming {
        "meet.phone.incoming"
    } else {
        "meet.calls.outgoing"
    };
    let mut told = vec![cx.text(way), cx.text(result(record))];
    if let Some(said) = &call.diagnostic
        && let Some(status) = said.status
    {
        let detail = said.detail.as_deref().unwrap_or_default();
        told.push(format!("SIP {status} {detail}").trim().to_owned().into());
    }
    let told = told.join(" · ");
    let lasted = record.ended.zip(call.answered);
    let lasted = lasted.map(|(ended, answered)| length((ended - answered).max(0) / 1000));
    let missed = call.incoming && record.result == "missed";
    let offer = (phone.call().is_none() && !call.number.is_empty()).then(|| {
        if !phone.status.can_repeat(call) {
            return quiet(cx.text("meet.phone.changed"), cx).into_any_element();
        }
        div()
            .relative()
            .child(
                Button::new("review")
                    .small()
                    .label(cx.text("meet.phone.review"))
                    .on_click(move |_, window, cx| again(window, cx))
                    .named(format!("review {}", call.id)),
            )
            .into_any_element()
    });
    let name = format!("{} · {}", title(call, names, cx), line(call, cx));
    row()
        .id(SharedString::from(format!("telephone {}", call.id)))
        .relative()
        .gap(px(12.))
        .px(px(12.))
        .py(px(10.))
        .rounded(px(8.))
        .hover(|row| row.bg(paint.surface_container))
        .child(symbol("dialpad").size(px(18.)).text_color(if missed {
            paint.error
        } else {
            paint.on_surface_variant
        }))
        .child(
            column()
                .flex_1()
                .min_w_0()
                .child(div().truncate().child(name))
                .child(quiet(format!("{} · {told}", cx.long(call.at)), cx).truncate()),
        )
        .children(lasted.map(|lasted| quiet(lasted, cx)))
        .children(offer)
        .named(format!("telephone {}", call.id))
        .into_any_element()
}
