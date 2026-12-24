//! What stands around an answer: how the times in the question were read, and what the answer comes from.

use crate::{sources, talk::Talk};
use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, Role, SharedString, Styled, div,
    prelude::*, px,
};
use gpui_component::tooltip::Tooltip;
use jiff::civil::{Date, DateTime, Time, Weekday};
use ows_api::copilot::{
    run_read::{Passage, SourceCitation, Value2},
    session_read::Turn as Run,
};
use ows_ui::{
    Named, Paints, When, Words, open_link,
    parts::{column, quiet, row, small_button, symbol},
    route::encode,
};

/// A reading of a time, as the person writes dates.
fn shown(value: &Value2, cx: &App) -> String {
    let clock = cx.clock();
    let day = |text: &Option<String>| {
        let text = text.as_deref().unwrap_or_default();
        text.parse::<Date>()
            .map_or(text.to_owned(), |date| clock.date_of(date))
    };
    match value.kind.as_str() {
        "date" => day(&value.date),
        "range" => format!("{} \u{2013} {}", day(&value.start), day(&value.end)),
        "time" => {
            let text = value.time.as_deref().unwrap_or_default();
            text.parse::<Time>()
                .map_or(text.to_owned(), |time| clock.time_as(time))
        }
        _ => {
            let text = value.local.as_deref().unwrap_or_default();
            let at = text.parse::<DateTime>().map_or(text.to_owned(), |at| {
                format!("{} {}", clock.date_of(at.date()), clock.time_as(at.time()))
            });
            let zone = value.time_zone.as_deref().unwrap_or_default();
            format!("{at} ({zone})")
        }
    }
}
/// The day a choice says, written out so that it can be read in one way only.
fn plain(value: &Value2) -> String {
    let text = match value.kind.as_str() {
        "date" => value.date.clone(),
        "range" => value.start.clone(),
        "time" => value.time.clone(),
        _ => value
            .local
            .as_ref()
            .map(|local| local.chars().take(10).collect()),
    };
    text.unwrap_or_default()
}

/// How the times in the question were read. One that can be read in two ways offers both.
pub fn times(run: &Run, cx: &mut Context<Talk>) -> Option<AnyElement> {
    let time = run.time.as_ref().filter(|time| !time.mentions.is_empty())?;
    let paint = cx.paint();
    let first = Weekday::from_monday_one_offset(time.frame.week.first_day as i8);
    let day = first.map_or(String::new(), |day| cx.clock().weekday(day, false));
    let frame = [
        ("zone", (&time.frame.time_zone).into()),
        ("day", day.into()),
    ];
    // What was read is told in one line. What the person is asked stands over it, with its choices.
    let mut read: Vec<SharedString> = vec![];
    let mut asked = vec![];
    for mention in &time.mentions {
        let words = ("words", (&mention.text).into());
        match (mention.state.as_str(), &mention.value) {
            ("ambiguous", _) => {
                let choices = mention.candidates.iter().flatten().map(|choice| {
                    let (label, said) = (shown(&choice.value, cx), plain(&choice.value));
                    let name = format!("date {said}");
                    small_button(SharedString::from(name.clone()))
                        .label(label)
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.say(said.clone(), window, cx);
                        }))
                        .named(name)
                });
                let choices: Vec<_> = choices.collect();
                asked.push(
                    column()
                        .gap(px(6.))
                        .child(cx.text_with("copilot.time.which", &[words]))
                        .child(row().flex_wrap().gap(px(6.)).children(choices)),
                );
            }
            ("unresolved", _) => {
                asked.push(div().child(cx.text_with("copilot.time.needsMore", &[words])));
            }
            (_, Some(value)) => {
                let value = ("value", shown(value, cx).into());
                read.push(cx.text_with("copilot.time.read", &[words, value]));
            }
            _ => {}
        }
    }
    if read.is_empty() && asked.is_empty() {
        return None;
    }
    read.push(cx.text_with("copilot.time.frame", &frame));
    let read = read.join(" \u{b7} ");
    let lines = column()
        .flex_1()
        .min_w_0()
        .gap(px(6.))
        .children(asked)
        .child(read);
    let shown = row()
        .relative()
        .items_start()
        .gap(px(6.))
        .text_size(px(12.))
        .line_height(px(18.))
        .text_color(paint.on_surface_variant)
        .child(symbol("schedule").size(px(14.)).flex_none().mt(px(2.)))
        .child(lines)
        .named("times");
    Some(shown.into_any_element())
}

/// Where in the workspace a passage stands.
fn place_of(passage: &Passage) -> Option<String> {
    let anchor = &passage.anchor;
    let id = encode(&passage.resource.id);
    let part = |part: &Option<String>| part.as_deref().map(encode);
    Some(match anchor.kind.as_str() {
        "minutes" | "source" => anchor.href.clone().filter(|href| href.starts_with('#'))?,
        "message" => {
            let mut path = format!("#/chat/c/{}", part(&anchor.conversation)?);
            if let Some(thread) = part(&anchor.thread) {
                path = format!("{path}/t/{thread}");
            }
            format!("{path}/m/{id}")
        }
        "mailPart" => format!("#/mail/message/{}", part(&anchor.message_id)?),
        "calendarEvent" => format!(
            "#/calendar?event={}&calendar={}",
            part(&anchor.event_id)?,
            part(&anchor.calendar_id)?
        ),
        "task" => format!("#/calendar/tasks/item/{}", part(&anchor.task_id)?),
        "decision" => format!("#/projects/{}", part(&anchor.decision_id)?),
        "transcriptSegment" => format!(
            "#/meet/transcript/{id}/{}",
            part(&anchor.transcript_revision)?
        ),
        _ if passage.resource.r#type == "drive.file" => {
            format!("#/file/{id}?passage={}", encode(&passage.id))
        }
        _ => return None,
    })
}

/// What a passage is called, its icon, and what is said of it beside its name.
fn said_of(passage: &Passage, cx: &App) -> (String, &'static str, String) {
    let (kind, icon) = sources::name_of(&passage.resource.r#type, cx.language());
    let first = passage.text.lines().find(|line| !line.trim().is_empty());
    let title = first.unwrap_or(&kind).trim();
    let title: String = title.chars().take(120).collect();
    let when = (passage.updated_at > 0).then(|| cx.clock().short(passage.updated_at));
    let lead: Vec<_> = std::iter::once(kind.clone()).chain(when).collect();
    (title, icon, lead.join(" \u{b7} "))
}

/// Where an answer is from, as a small thing among others: its name, what it is on hover, and the way there.
fn source(
    name: &str,
    icon: &str,
    lead: impl Into<SharedString>,
    link: Option<String>,
    cx: &App,
) -> AnyElement {
    let paint = cx.paint();
    let named = format!("cited {name}");
    let lead: SharedString = lead.into();
    let words: SharedString = match lead.is_empty() {
        true => name.to_owned().into(),
        false => format!("{name}\n{lead}").into(),
    };
    let chip = row()
        .id(SharedString::from(named.clone()))
        .relative()
        .h(px(28.))
        .max_w(px(260.))
        .gap(px(6.))
        .px(px(8.))
        .rounded(px(6.))
        .bg(paint.surface_container_low)
        .text_size(px(13.))
        .aria_label(words.clone())
        .tooltip(move |window, cx| Tooltip::new(words.clone()).build(window, cx))
        .child(
            symbol(icon)
                .size(px(16.))
                .flex_none()
                .text_color(paint.primary),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .child(ows_ui::cut::cut(name.to_owned())),
        );
    match link {
        Some(link) => chip
            .role(Role::Link)
            .cursor_pointer()
            .hover(|chip| chip.bg(paint.state_hover))
            .on_click(move |_, window, cx| open_link(&link, window, cx))
            .named(named)
            .into_any_element(),
        None => chip.named(named).into_any_element(),
    }
}

/// What the answer comes from.
pub fn sources_of(citations: &[SourceCitation], answer: &str, cx: &App) -> Option<AnyElement> {
    if citations.is_empty() {
        return None;
    }
    let mut rows: Vec<AnyElement> = vec![];
    for citation in citations {
        match (citation.kind.as_str(), &citation.passage) {
            ("workspace", Some(passage)) => {
                let (title, icon, lead) = said_of(passage, cx);
                rows.push(source(&title, icon, lead, place_of(passage), cx));
            }
            ("project", _) => {
                let project = citation.project_id.as_deref().map(encode);
                let title = citation.title.clone().unwrap_or_default();
                let link = project.map(|id| format!("#/projects/p/{id}"));
                let word = cx.text("copilot.context.project");
                rows.push(source(&title, "assignment", word, link, cx));
                let mut items: Vec<_> = citation.items.iter().flatten().collect();
                // The answer names some of them by their tag: those come first.
                let named = |tag: &Option<String>| {
                    tag.as_ref()
                        .is_some_and(|tag| answer.contains(&format!("[{tag}]")))
                };
                items.sort_by_key(|item| !named(&item.tag));
                for item in items.into_iter().take(6) {
                    let quote = item.quotes.iter().flatten().next();
                    let lead = quote.map(|quote| quote.text.replace('\n', " "));
                    let link = Some(item.href.clone());
                    let lead = lead.unwrap_or_default();
                    rows.push(source(&item.label, "notes", lead, link, cx));
                }
            }
            _ => {
                let label = citation.label.clone().unwrap_or_default();
                let lead = citation.operation.clone().unwrap_or_default();
                let link = citation.href.clone();
                let link = link.filter(|link| link.starts_with("https://"));
                rows.push(source(&label, "link", lead, link, cx));
            }
        }
    }
    Some(
        column()
            .gap(px(6.))
            .child(quiet(cx.text("copilot.source.cited"), cx))
            .child(row().flex_wrap().gap(px(6.)).children(rows))
            .into_any_element(),
    )
}
