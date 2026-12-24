//! When a flow runs by the clock: how often, on whose clock, and what a change of the clocks does to it.

use super::{
    Editor, Fact,
    form::{hint, labeled, wrong},
    text::{Kind, Line},
};
use crate::{
    draw::offered,
    library::Zone,
    model::schedule::{Length, Repeat, Timing, Unit, metadata},
    words,
};
use gpui::{App, Context, Div, FontWeight, SharedString, Window, div, prelude::*, px};
use jiff::civil;
use ows_api::Capability;
use ows_ui::{
    Language, Paints, When, Words,
    parts::{chip, column, quiet, row},
    when::offset,
};
use serde_json::{Value, json};

const SETTINGS: &str = "/document/metadata/schedule";

/// The part of the world a zone's name begins with.
fn part(zone: &str) -> &'static str {
    match zone.split('/').next() {
        Some("Asia") => "flows.groups.asia",
        Some("Europe") => "flows.groups.europe",
        Some("America") => "flows.groups.americas",
        Some("Africa") => "flows.groups.africa",
        Some("Australia" | "Pacific") => "flows.groups.oceania",
        _ => "flows.groups.other",
    }
}

/// A time without a zone, as the server writes it, the way a person reads one.
fn read_as(time: &str, cx: &App) -> Option<String> {
    let time: civil::DateTime = time.parse().ok()?;
    let clock = cx.clock();
    let join = match cx.language() {
        Language::English => ", ",
        Language::Chinese => " ",
    };
    let (day, time) = (clock.date_of(time.date()), clock.time_as(time.time()));
    Some(format!("{day}{join}{time}"))
}

impl Editor {
    /// Writes one setting of the schedule. An empty one is left out.
    fn set_timing(&mut self, key: &str, value: Option<Value>, cx: &mut Context<Self>) {
        self.change(
            "",
            |definition| {
                let kept = metadata(definition);
                let settings = kept.entry("schedule").or_insert_with(|| json!({}));
                let Some(settings) = settings.as_object_mut() else {
                    return;
                };
                match value {
                    Some(value) => drop(settings.insert(key.to_owned(), value)),
                    None => drop(settings.shift_remove(key)),
                }
                if settings.is_empty() {
                    kept.shift_remove("schedule");
                }
            },
            cx,
        );
    }

    pub(super) fn timing(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        const OWN: &str = "own cron";
        let mut timing = Timing::of(&self.definition);
        let is_cron = !matches!(timing.repeat, Repeat::Every | Repeat::After);
        // An expression typed by hand stays that, even where it says the same as one of the choices.
        if is_cron && self.manual.contains_key(OWN) {
            timing.repeat = Repeat::Custom;
        }
        let place = |repeat: Repeat| {
            let at = Repeat::ALL.iter().position(|one| *one == repeat);
            at.unwrap_or_default().to_string()
        };
        let options = Repeat::ALL.map(|one| (place(one), cx.text(one.label())));
        let before = timing.clone();
        let choice = self.select(
            "repeat",
            options.to_vec(),
            &place(timing.repeat),
            cx,
            move |this, chosen, _, cx| {
                let at: usize = chosen.parse().unwrap_or_default();
                let repeat = Repeat::ALL.get(at).copied().unwrap_or(Repeat::Daily);
                match repeat {
                    Repeat::Custom => drop(this.manual.insert(OWN.to_owned(), String::new())),
                    _ => drop(this.manual.remove(OWN)),
                }
                let next = Timing {
                    repeat,
                    ..before.clone()
                };
                this.change("", |definition| next.write(definition), cx);
                cx.notify();
            },
        );
        let mut form = column().w_full().gap(px(16.)).child(labeled(
            cx.text("flows.schedule.recurrence"),
            choice,
            cx,
        ));
        if is_cron && timing.repeat != Repeat::Custom {
            form = form.child(self.clock_time(&timing, cx));
        }
        if is_cron {
            let line = Line::new("cron", Kind::Name, self.at("/schedule/cron")).hint("0 9 * * 1-5");
            let typed = self.plain(line, window, cx, |this, text, cx| {
                this.manual.insert(OWN.to_owned(), String::new());
                this.put("/schedule/cron", Some(text.into()), cx);
            });
            form = form.child(
                labeled(cx.text("flows.schedule.cron"), typed, cx)
                    .child(hint(cx.text("flows.schedule.cronHint"), cx)),
            );
        }
        for (repeat, at, label) in [
            (
                Repeat::Every,
                "/schedule/every",
                "flows.schedule.everyLabel",
            ),
            (
                Repeat::After,
                "/schedule/after",
                "flows.schedule.afterLabel",
            ),
        ] {
            if timing.repeat == repeat {
                let length = self.length(at, window, cx, move |this, text, cx| {
                    this.put(at, Some(text.into()), cx);
                });
                form = form.child(labeled(cx.text(label), length, cx));
            }
        }
        let settings = self.at(SETTINGS);
        let zone = settings["timeZone"].as_str().unwrap_or_default().to_owned();
        let skipped = settings["dst"]["skipped"] == "shiftForward";
        let later = settings["dst"]["repeated"] == "later";
        let dst = json!({
            "skipped": if skipped { "shiftForward" } else { "skip" },
            "repeated": if later { "later" } else { "earlier" },
        });
        form = form.child(labeled(
            cx.text("flows.schedule.timeZone"),
            self.zones(&zone, cx),
            cx,
        ));
        for (key, label, choices) in [
            (
                "skipped",
                "flows.schedule.dstSkipped",
                ["skip", "shiftForward"],
            ),
            (
                "repeated",
                "flows.schedule.dstRepeated",
                ["earlier", "later"],
            ),
        ] {
            let options = choices.map(|choice| {
                let label = cx.text(&format!("{label}.{choice}"));
                (choice.to_owned(), label)
            });
            let current = dst[key].as_str().unwrap_or_default().to_owned();
            let kept = dst.clone();
            let choice = self.select(
                SharedString::from(key),
                options.to_vec(),
                &current,
                cx,
                move |this, chosen, _, cx| {
                    let mut next = kept.clone();
                    next[key] = chosen.into();
                    this.set_timing("dst", Some(next), cx);
                },
            );
            form = form.child(labeled(cx.text(label), choice, cx));
        }
        let options = ["cancel", "keep"].map(|choice| {
            let label = cx.text(&format!("flows.schedule.expired.{choice}"));
            (choice.to_owned(), label)
        });
        let expired = settings["expired"].as_str().unwrap_or("cancel");
        let choice = self.select(
            "expired",
            options.to_vec(),
            expired,
            cx,
            |this, chosen, _, cx| {
                this.set_timing("expired", Some(chosen.into()), cx);
            },
        );
        form = form.child(labeled(cx.text("flows.schedule.expired"), choice, cx));
        let (coming, first) = match is_cron {
            true => self.upcoming(&zone, &dst, cx),
            false => (None, None),
        };
        form.children(self.next_active(first.as_ref(), cx))
            .children(coming)
    }

    /// The time of the day, and the day where one is chosen.
    fn clock_time(&mut self, timing: &Timing, cx: &mut Context<Self>) -> Div {
        let time = civil::time(timing.hour as i8, timing.minute as i8, 0, 0);
        let editor = cx.entity().downgrade();
        let before = timing.clone();
        let chosen = move |time: civil::Time, cx: &mut App| {
            let next = Timing {
                hour: time.hour() as u8,
                minute: time.minute() as u8,
                ..before.clone()
            };
            editor
                .update(cx, |this, cx| {
                    this.change("", |definition| next.write(definition), cx);
                })
                .ok();
        };
        let label = SharedString::from(time.strftime("%H:%M").to_string());
        let shown = if self.is_editable() {
            let half_hours = (0..48).map(|half| civil::time(half / 2, half % 2 * 30, 0, 0));
            let times: Vec<_> = half_hours.collect();
            let offers = times.iter().map(|one| {
                let label = one.strftime("%H:%M").to_string();
                (*one == time, label.into())
            });
            offered("time", label, offers.collect(), cx, move |at, _, cx| {
                chosen(times[at], cx);
            })
        } else {
            div().child(label)
        };
        let line = row().items_start().gap(px(12.)).child(labeled(
            cx.text("flows.schedule.time"),
            shown,
            cx,
        ));
        let before = timing.clone();
        let day = match timing.repeat {
            Repeat::Weekly => {
                let days = [1, 2, 3, 4, 5, 6, 0];
                let options = days.map(|day: u8| {
                    let label = cx.text(&format!("flows.schedule.day.{day}"));
                    (day.to_string(), label)
                });
                let current = timing.weekday.to_string();
                let choice = self.select(
                    "weekday",
                    options.to_vec(),
                    &current,
                    cx,
                    move |this, chosen, _, cx| {
                        let next = Timing {
                            weekday: chosen.parse().unwrap_or(1),
                            ..before.clone()
                        };
                        this.change("", |definition| next.write(definition), cx);
                    },
                );
                labeled(cx.text("flows.schedule.weekday"), choice, cx)
            }
            Repeat::Monthly => {
                let options = (1..=28).map(|day| (day.to_string(), day.to_string().into()));
                let current = timing.day.to_string();
                let choice = self.select(
                    "month-day",
                    options.collect(),
                    &current,
                    cx,
                    move |this, chosen, _, cx| {
                        let next = Timing {
                            day: chosen.parse().unwrap_or(1),
                            ..before.clone()
                        };
                        this.change("", |definition| next.write(definition), cx);
                    },
                );
                labeled(cx.text("flows.schedule.dayOfMonth"), choice, cx)
            }
            _ => return line,
        };
        line.child(day)
    }

    fn zones(&mut self, zone: &str, cx: &mut Context<Self>) -> Div {
        let known = self
            .fact(ows_api::calendar::TimezoneList::ID, json!({}), cx)
            .ready();
        let known = known.as_ref().and_then(|known| known["zones"].as_array());
        let mut names: Vec<String> = known
            .into_iter()
            .flatten()
            .filter_map(|name| name.as_str().map(str::to_owned))
            .collect();
        names.push(cx.time_zone());
        names.extend((!zone.is_empty()).then(|| zone.to_owned()));
        names.sort();
        names.dedup();
        let mut options = vec![(String::new(), cx.text("flows.starter.scheduleOwnZone"))];
        options.extend(names.into_iter().map(|name| {
            let label = format!("{name} \u{b7} {}", cx.text(part(&name)));
            (name, label.into())
        }));
        self.select("time-zone", options, zone, cx, |this, zone, _, cx| {
            let zone = (!zone.is_empty()).then(|| zone.into());
            this.set_timing("timeZone", zone, cx);
        })
    }

    /// When the version that is on runs next, unless what is drawn below begins with the same time.
    fn next_active(&self, first: Option<&Value>, cx: &App) -> Option<Div> {
        let flow = self.flow.ready().filter(|flow| flow.enabled)?;
        let schedule = flow.schedule.as_ref()?;
        let next = &schedule.next.as_ref()?.occurrence;
        if first.is_some_and(|first| first["occurrence"] == next.as_str()) {
            return None;
        }
        let when = read_as(next, cx)?;
        let zone = schedule.time_zone.clone();
        let words = [("local", when.into()), ("zone", zone.into())];
        Some(hint(cx.text_with("flows.schedule.nextActive", &words), cx))
    }

    /// The next times of the expression, as the server counts them, and the first of them.
    fn upcoming(
        &mut self,
        zone: &str,
        dst: &Value,
        cx: &mut Context<Self>,
    ) -> (Option<Div>, Option<Value>) {
        let mut ask = json!({ "cron": self.at("/schedule/cron"), "dst": dst, "count": 3 });
        if !zone.is_empty() {
            ask["timeZone"] = zone.into();
        }
        let answer = match self.fact(ows_api::automation::SchedulePreview::ID, ask, cx) {
            Fact::Waiting => return (None, None),
            Fact::Failed => {
                let why = wrong(cx.text("flows.schedule.cronHint"), cx);
                return (Some(why), None);
            }
            Fact::Ready(answer) => answer,
        };
        let paint = cx.paint();
        let clock = cx.clock();
        let zone = answer["timeZone"].as_str().unwrap_or_default();
        let elsewhere = clock.zone.iana_name() != Some(zone);
        let title = format!("{} ({zone})", cx.text("flows.schedule.previewTitle"));
        let next: Vec<_> = answer["occurrences"]
            .as_array()
            .into_iter()
            .flatten()
            .take(3)
            .collect();
        let first = next.first().map(|one| (*one).clone());
        let lines = next.into_iter().map(|one| {
            let shown = one["shownAs"].as_str().or(one["occurrence"].as_str());
            let shown = shown.and_then(|time| read_as(time, cx));
            // On the clock of the flow, and on the person's own where that is another.
            let own = one["at"]
                .as_str()
                .filter(|_| elsewhere)
                .and_then(|at| at.parse::<jiff::Timestamp>().ok())
                .map(|at| {
                    let time = clock.long(at.as_millisecond());
                    format!("{time} {}", offset(&clock.zone, at))
                });
            let applied = one["applied"]
                .as_str()
                .filter(|applied| *applied != "exact");
            let when = row()
                .flex_wrap()
                .gap_x(px(8.))
                .children(shown)
                .children(own.map(|own| quiet(own, cx)));
            // Beside the times there is no room for it in the panel.
            let mark = applied.map(|applied| {
                let label = cx.text(&format!("flows.schedule.applied.{applied}"));
                row().child(chip(
                    label,
                    paint.surface_container_high,
                    paint.on_surface_variant,
                ))
            });
            column()
                .gap(px(4.))
                .text_size(px(13.))
                .child(when)
                .children(mark)
        });
        let shown = column()
            .gap(px(6.))
            .p(px(12.))
            .rounded(px(8.))
            .bg(paint.surface_container_low)
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .child(title),
            )
            .children(lines);
        (Some(shown), first)
    }

    /// A length of time: a count and its unit.
    pub(super) fn length(
        &mut self,
        at: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        write: impl Fn(&mut Self, String, &mut Context<Self>) + Clone + 'static,
    ) -> Div {
        let value = self.at(at);
        let length = Length::of(&value).unwrap_or(Length {
            days: 0,
            seconds: 3600.,
        });
        let (count, unit) = Unit::of(length);
        let count = count.max(1);
        let place = |unit: Unit| {
            let at = Unit::ALL.iter().position(|one| *one == unit);
            at.unwrap_or_default().to_string()
        };
        let set = write.clone();
        let line = Line::new(at, Kind::Number, count.into());
        let number = self.typed(
            line,
            move |this, value, cx| {
                // An emptied field waits for its number.
                if let Some(count) = value.as_ref().and_then(Value::as_f64) {
                    set(this, unit.written(count.round().max(1.) as u32), cx);
                }
            },
            window,
            cx,
        );
        let units = Unit::ALL.map(|unit| (place(unit), cx.text(unit.label())));
        let choice = self.select(
            format!("unit {at}"),
            units.to_vec(),
            &place(unit),
            cx,
            move |this, chosen, _, cx| {
                let at: usize = chosen.parse().unwrap_or_default();
                let unit = Unit::ALL.get(at).copied().unwrap_or(Unit::Hours);
                write(this, unit.written(count), cx);
            },
        );
        column()
            .gap(px(4.))
            .child(
                row()
                    .gap(px(6.))
                    .child(number.flex_1())
                    .child(choice.flex_1()),
            )
            .child(hint(words::length(&value, cx), cx))
    }
}
