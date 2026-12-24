//! What the host decides beforehand: who comes in without asking, and what is kept of the meeting.

use super::Detail;
use crate::page::parts::{section, switch_line};
use gpui::{Context, Div, ParentElement, Styled, div, px};
use ows_api::meet::meeting_get::Meeting;
use ows_ui::{
    Words,
    parts::{column, field},
    pick::choice_button,
};

const ACCESS: [&str; 3] = ["open", "trusted", "restricted"];

impl Detail {
    pub(super) fn draw_controls(&self, meeting: &Meeting, cx: &mut Context<Self>) -> Div {
        let this = cx.entity();
        let access = ACCESS.map(|choice| {
            let label = cx.text(&format!("meet.host.access.{choice}"));
            (choice.to_owned(), label)
        });
        column()
            .gap(px(12.))
            .child(section(cx.text("meet.panel.host")))
            .child(field(
                cx.text("meet.host.accessPolicy"),
                div().flex().child(choice_button(
                    "access",
                    &meeting.access,
                    access.into(),
                    move |choice, window, cx| {
                        this.update(cx, |this, cx| {
                            this.change(|input| input.access = Some(choice), window, cx);
                        });
                    },
                )),
                cx,
            ))
            .child(switch_line(
                "guests",
                cx.text("meet.host.allowGuests"),
                None,
                meeting.guests,
                cx.listener(|this, on: &bool, window, cx| {
                    let on = *on;
                    this.change(|input| input.guests = Some(on), window, cx);
                }),
                cx,
            ))
            .child(switch_line(
                "attending",
                cx.text("meet.host.allowAttendingAgents"),
                None,
                meeting.allow_attending_agents,
                cx.listener(|this, on: &bool, window, cx| {
                    let on = *on;
                    this.change(|input| input.allow_attending_agents = Some(on), window, cx);
                }),
                cx,
            ))
            .children(self.kept.clone().filter(|kept| kept.read(cx).shows(cx)))
    }
}
