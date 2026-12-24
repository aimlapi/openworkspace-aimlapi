//! The calls of the person's own agent: when it may ring, and what is there while it does, whichever app is open. A
//! call hears the person all the time it lasts. That is in the browser until the client can listen itself.

use crate::{
    frame::is_member,
    private::Private,
    scheduled::{times, zone_here},
    tasks::face,
};
use gpui::{
    AnyView, App, AppContext, Context, FontWeight, IntoElement, ParentElement, Render, Role,
    SharedString, Styled, Subscription, Task, Window, anchored, deferred, div, prelude::*, px,
};
use gpui_component::{
    Disableable,
    button::{Button, ButtonVariants},
};
use jiff::{ToSpan, ZonedDateTime, civil::Date};
use ows_api::{
    calendar::{EventList, EventListInput},
    copilot::{
        AgentCallConfigure, AgentCallConfigureInput, AgentCallRespond, AgentCallRespondInput,
        AgentConversationGet, AgentConversationGetInput, AgentGet, AgentGetInput,
        agent_conversation_get::{Calling, Invitation},
        agent_get::Agent,
    },
    notifications::{AttentionPreferencesGet, AttentionPreferencesGetInput},
};
use ows_client::{Api, CallError, api::Refused};
use ows_ui::{
    Answer, Calls, Named, Paints, Route, When, Words, Workspace,
    form::{Choice, Form, Given, ask},
    parts::{Ask, column, quiet, row, symbol, toast, toast_problem},
    when::Clock,
    workspace::open_in_browser,
};
use std::time::Duration;

/// How far ahead the events are read that a call can be about.
const DAYS: i64 = 30;
/// Every quarter of an hour can be chosen for a call.
const STEP: usize = 15;

/// The moment a day and a time mean where the person is.
fn moment(clock: &Clock, day: &str, time: &str) -> Option<i64> {
    let time = jiff::fmt::strtime::parse("%H:%M", time).ok()?.to_time();
    let at = day.parse::<Date>().ok()?.to_datetime(time.ok()?);
    let at = clock.zone.to_ambiguous_timestamp(at).unambiguous().ok()?;
    Some(at.as_millisecond())
}

/// The events of the next weeks, with when each is.
fn events(api: &Api, clock: &Clock) -> Answer<Vec<(String, String, i64)>> {
    let now = clock.now();
    let until = now.checked_add(DAYS.days()).unwrap_or(now.clone());
    let text = |at: &ZonedDateTime| at.timestamp().strftime("%Y-%m-%dT%H:%M:%SZ").to_string();
    let found = api.call::<EventList>(&EventListInput {
        from: Some(text(&now)),
        to: Some(text(&until)),
        time_zone: now.time_zone().iana_name().map(str::to_owned),
        ..Default::default()
    })?;
    let mut known = std::collections::HashSet::new();
    let all = found.occurrences.into_iter().flatten();
    // An event that comes again is one event, at its next time.
    let all = all.filter(|one| one.hidden != Some(true) && known.insert(one.event.clone()));
    let all = all.filter_map(|one| {
        let at = one.start.parse::<jiff::Timestamp>().ok()?;
        Some((one.event, one.title, at.as_millisecond()))
    });
    Ok(all.collect())
}

/// Asks when the agent may call.
pub fn settings(calling: Calling, window: &mut Window, cx: &mut Context<Private>) {
    let clock = cx.clock().clone();
    let has_calendar = Workspace::of(cx).has("calendar");
    cx.work_in(
        window,
        move |api| match has_calendar {
            // Without its events a call can still be asked for.
            true => events(&api, &clock).or(Ok(vec![])),
            false => Ok(vec![]),
        },
        move |_, events: Answer<_>, window, cx| {
            choose(calling, events.unwrap_or_default(), window, cx);
        },
    );
}

fn choose(
    calling: Calling,
    events: Vec<(String, String, i64)>,
    window: &mut Window,
    cx: &mut Context<Private>,
) {
    let clock = cx.clock().clone();
    let set = calling.at.map(|at| clock.at(at));
    let form = Form::new(window, cx, |form| {
        form.yes("enabled", "copilot.call.allow", calling.enabled);
        form.yes("proposal", "copilot.call.onProposal", calling.on_proposal)
            .when("enabled", &["true"]);
        let zone = zone_here(form.app());
        let at = form
            .app()
            .text_with("copilot.call.at", &[("zone", zone.into())]);
        let day = set.as_ref().map(|at| at.date().to_string());
        form.day("day", "", day.as_deref())
            .called(at)
            .when("enabled", &["true"]);
        let time = set.as_ref().map(|at| at.time().strftime("%H:%M"));
        let time = time.map_or_else(|| "09:00".to_owned(), |time| time.to_string());
        let all = times(&time, STEP, form.app());
        form.one("time", "copilot.scheduled.time", &time, all)
            .when("enabled", &["true"]);
        let mut choices: Vec<Choice> = vec![("", form.app().text("copilot.call.noEvent")).into()];
        let chosen = calling.calendar_event.clone().unwrap_or_default();
        if !chosen.is_empty() && events.iter().all(|(id, ..)| *id != chosen) {
            let before = form.app().text("copilot.call.selectedEvent");
            choices.push((chosen.clone(), before).into());
        }
        choices.extend(events.into_iter().map(|(id, title, at)| {
            let name = format!("{title} \u{b7} {}", clock.short(at));
            (id, SharedString::from(name)).into()
        }));
        if choices.len() > 1 {
            form.one("event", "copilot.call.event", &chosen, choices)
                .when("enabled", &["true"]);
        }
    });
    let words = Ask::new(
        cx.text("copilot.call.settings"),
        cx.text("copilot.call.save"),
    );
    let (view, version) = (cx.entity(), calling.version);
    let (clock, late) = (cx.clock().clone(), cx.text("copilot.call.future"));
    ask(
        words,
        form,
        move |api, given| configure(api, given, version, &clock, &late),
        move |_, window, cx| {
            toast(cx.text("copilot.call.saved"), window, cx);
            view.update(cx, |this, cx| this.read(window, cx));
        },
        window,
        cx,
    );
}

fn configure(
    api: &Api,
    given: &Given,
    version: i64,
    clock: &Clock,
    late: &SharedString,
) -> Answer<()> {
    let enabled = given.yes("enabled");
    let day = given.some("day").filter(|_| enabled);
    let at = day
        .as_ref()
        .and_then(|day| moment(clock, day, &given.text("time")));
    let now = clock.now().timestamp().as_millisecond();
    if day.is_some() && at.is_none_or(|at| at <= now) {
        return Err(CallError::Refused(Box::new(Refused {
            code: "invalid_input".into(),
            message: late.to_string(),
            ..Default::default()
        })));
    }
    api.call::<AgentCallConfigure>(&AgentCallConfigureInput {
        enabled,
        on_proposal: enabled && given.yes("proposal"),
        calendar_event: at.and(given.some("event")),
        at,
        expected_version: version,
    })?;
    Ok(())
}

/// Shows a call of the agent over whatever is open.
struct Ringing {
    call: Option<(Invitation, Agent)>,
    busy: bool,
    /// Reads again when nobody has answered in time.
    ends: Option<Task<()>>,
    _changed: Subscription,
}

/// The view for `ows_ui::workspace::over`.
pub fn ringing(_: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| {
        let changed = cx.follow(&["copilot.agent."], Ringing::read);
        let mut this = Ringing {
            call: None,
            busy: false,
            ends: None,
            _changed: changed,
        };
        this.read(cx);
        this
    })
    .into()
}

/// Whether nothing is to disturb the person now, by their word or their calendar.
fn is_quiet(api: &Api, now: i64) -> Answer<bool> {
    let set = api.call::<AttentionPreferencesGet>(&AttentionPreferencesGetInput::default())?;
    let until = [set.paused_until, set.focus_until].into_iter().flatten();
    Ok(until.into_iter().any(|until| until as i64 > now))
}

impl Ringing {
    fn read(&mut self, cx: &mut Context<Self>) {
        if !Workspace::of(cx).has("copilot") || !is_member(cx) {
            return;
        }
        let tells = Workspace::of(cx).has("notifications");
        let now = cx.clock().now().timestamp().as_millisecond();
        cx.work(
            move |api| {
                let input = AgentConversationGetInput {
                    include_notices: Some(false),
                };
                let call = api.call::<AgentConversationGet>(&input)?.invitation;
                let goes = |call: &Invitation| match call.state.as_str() {
                    "accepted" => true,
                    "ringing" => call.expires_at > now,
                    _ => false,
                };
                let Some(call) = call.filter(goes) else {
                    return Ok(None);
                };
                if call.state == "ringing" && tells && is_quiet(&api, now)? {
                    return Ok(None);
                }
                Ok(Some((
                    call,
                    api.call::<AgentGet>(&AgentGetInput::default())?,
                )))
            },
            move |this, answer: Answer<_>, cx| {
                this.call = answer.ok().flatten();
                let rings = this.call.as_ref();
                let rings = rings.filter(|(call, _)| call.state == "ringing");
                this.ends = rings.map(|(call, _)| {
                    let left = (call.expires_at - now).max(0) as u64 + 500;
                    cx.spawn(async move |this, cx| {
                        let left = Duration::from_millis(left);
                        cx.background_executor().timer(left).await;
                        _ = this.update(cx, |this, cx| {
                            this.call = None;
                            cx.notify();
                            this.read(cx);
                        });
                    })
                });
                cx.notify();
            },
        );
    }

    fn respond(&mut self, decision: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some((call, _)) = &self.call else {
            return;
        };
        self.busy = true;
        let input = AgentCallRespondInput {
            id: call.id.clone(),
            decision: decision.into(),
        };
        cx.call_in::<AgentCallRespond>(window, input, |this, answer, window, cx| {
            this.busy = false;
            match answer {
                Ok(_) => this.call = None,
                Err(error) => toast_problem(&error, window, cx),
            }
            this.read(cx);
        });
        cx.notify();
    }
}

impl Render for Ringing {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some((call, agent)) = &self.call else {
            return div();
        };
        let paint = cx.paint();
        let rings = call.state == "ringing";
        let title = match rings {
            true => cx.text_with(
                "copilot.call.incomingNamed",
                &[("name", (&agent.name).into())],
            ),
            false => cx.text("copilot.call.title"),
        };
        let lead = match rings {
            true => "copilot.call.answerInBrowser",
            false => "copilot.call.goesOnInBrowser",
        };
        let (no, decision) = match rings {
            true => ("copilot.call.decline", "decline"),
            false => ("copilot.call.end", "end"),
        };
        let yes = match rings {
            true => "copilot.call.accept",
            false => "copilot.call.chat",
        };
        // In the browser the person accepts, and lets it hear them. What is accepted here nobody would hear.
        let answer = Button::new("answer")
            .primary()
            .icon(symbol("open_in_new"))
            .label(cx.text(yes))
            .on_click(|_, _, cx| open_in_browser(&Route::of(["chat", "agent"]), cx))
            .named("answer-agent");
        let away = Button::new("decline")
            .icon(symbol("call_end"))
            .label(cx.text(no))
            .disabled(self.busy)
            .on_click(cx.listener(move |this, _, window, cx| this.respond(decision, window, cx)))
            .named("decline-agent");
        let card = column()
            .id("agent-rings")
            .role(Role::AlertDialog)
            .aria_label(title.clone())
            .w(px(360.))
            .p(px(16.))
            .gap(px(12.))
            .rounded(px(16.))
            .shadow_xl()
            .occlude()
            .bg(paint.surface_container_high)
            .text_color(paint.on_surface)
            .child(
                row().gap(px(12.)).child(face(agent, "working", 44.)).child(
                    column()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(16.))
                                .font_weight(FontWeight::MEDIUM)
                                .child(title),
                        )
                        .child(quiet(cx.text(lead), cx)),
                ),
            )
            .child(row().gap(px(8.)).justify_end().child(away).child(answer));
        let corner = window.viewport_size();
        let at = gpui::point(corner.width - px(20.), corner.height - px(20.));
        let card = div().relative().child(card.named("agent-rings"));
        div().child(
            deferred(
                anchored()
                    .anchor(gpui::Anchor::BottomRight)
                    .position(at)
                    .child(card),
            )
            .with_priority(2),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ows_ui::Language;

    #[test]
    fn a_day_and_a_time_are_a_moment_where_the_person_is() {
        let mut clock = Clock::new(Language::English);
        clock.place("Asia/Tokyo");
        let at = moment(&clock, "2027-01-04", "09:15");
        let expected = "2027-01-04T00:15:00Z".parse::<jiff::Timestamp>().unwrap();
        assert_eq!(at, Some(expected.as_millisecond()));
        assert_eq!(moment(&clock, "2027-01-04", "9 pm"), None);
        // A time that is skipped when the clocks go forward is none.
        clock.place("America/New_York");
        assert_eq!(moment(&clock, "2027-03-14", "02:30"), None);
    }
}
