import { useSession } from "@open-workspace/client-core/account";
import type { WidgetProps } from "@open-workspace/client-core/apps";
import { callCapability } from "@open-workspace/client-core/capabilities";
import { useMinute, useWidgetData, WidgetWaiting } from "@open-workspace/client-core/desk";
import { useLocale, useT } from "@open-workspace/client-core/i18n";
import { displayNumber, displayTimeZone, useFormatLocale } from "@open-workspace/client-core/localization";
import { displayDate } from "@open-workspace/client-core/model";
import { Video } from "@open-workspace/client-core/ui/icons";
import { MEETING_CODE } from "@open-workspace/core/meeting-code";
import { addDays, calendarDays, instant } from "@open-workspace/intl/time";
import { useCallback, useEffect, useMemo, useState, type CSSProperties } from "react";
import { agendaDays, agendaEvents, nextOf, ribbon, type AgendaDay, type AgendaEvent } from "./agenda";
import { calendarApi } from "./api";
import { dayNumber } from "./format";
import "./agenda-widget.css";

const MINUTE = 60000;
const DAYS = 7;

/** How far off something is, as people say it: in 25 min, tomorrow, on Tuesday. */
function until({ start }: AgendaEvent, now: number, zone: string, locale: string) {
  const say = (value: number, unit: Intl.RelativeTimeFormatUnit) => new Intl.RelativeTimeFormat(locale, { numeric: "auto", style: "short" }).format(value, unit);
  if (start <= now) return say(0, "second");
  const minutes = Math.ceil((start - now) / MINUTE);
  if (minutes < 60) return say(minutes, "minute");
  const calendar = calendarDays(zone, now);
  const date = calendar.day(start);
  if (date === calendar.today) return say(Math.round(minutes / 60), "hour");
  return date === addDays(calendar.today, 1) ? say(1, "day") : displayDate(start, locale, { weekday: "long" });
}

const time = (at: number, locale: string) => displayDate(at, locale, { hour: "numeric", minute: "2-digit" });
const tint = (color: string) => ({ "--event": color }) as CSSProperties;

function Today({ day, now }: { day: AgendaDay; now: number }) {
  const t = useT();
  const locale = useLocale();
  const format = useFormatLocale();
  const left = day.events.filter(({ end, allDay }) => allDay || end > now);
  return <a className="aw aw-icon" href="#/calendar" aria-label={t("calendar.desk.left", { date: displayDate(day.start, locale, { weekday: "long", month: "long", day: "numeric" }), count: left.length })}>
    <span className="aw-weekday">{displayDate(day.start, locale, { weekday: "short" })}</span>
    <strong>{dayNumber(day.date, format)}</strong>
    <span className="aw-dots">{left.slice(0, 4).map(({ id, color }) => <i key={id} style={tint(color)}/>)}</span>
  </a>;
}

/** The way into the meeting of an event that is about to begin or under way, once it is known. */
function useRoom(next: AgendaEvent | undefined, now: number) {
  const near = !!next && next.start - now < 15 * MINUTE;
  const asked = near && next.meeting ? next.event : undefined;
  const [room, setRoom] = useState<{ event: string; href: string }>();
  useEffect(() => {
    if (!asked) return;
    let active = true;
    void (async () => {
      const { attachments } = await calendarApi.event(asked);
      const meeting = attachments.find(({ type }) => type === "meet.meeting")?.id;
      if (!meeting) return;
      const { meeting: { code } } = await callCapability<{ meeting: { code: string } }>("meet.meeting.get", { meeting });
      if (active && MEETING_CODE.test(code)) setRoom({ event: asked, href: "#/meet/" + code });
    })().catch(() => { /* A meeting this person cannot open has no button; the event says the rest. */ });
    return () => { active = false; };
  }, [asked]);
  if (!near) return undefined;
  return next.join ? { href: next.join, target: "_blank", rel: "noopener noreferrer" } : room && room.event === asked ? { href: room.href } : undefined;
}

function Next({ events, days, now, zone, compact }: { events: AgendaEvent[]; days: AgendaDay[]; now: number; zone: string; compact: boolean }) {
  const t = useT();
  const locale = useLocale();
  const next = nextOf(events, now);
  const room = useRoom(next, now);
  if (!next) return <div className="aw aw-next" data-compact={compact || undefined}>
    <span className="aw-when">{displayDate(days[0].start, locale, { weekday: "long" })}</span>
    <a className="aw-title" href="#/calendar">{t("calendar.desk.none")}</a>
  </div>;
  const day = days.find(({ start, end }) => next.start < end && next.end > start) ?? days[0];
  const { from, to, blocks, now: mark } = ribbon(day, now);
  return <div className="aw aw-next" data-compact={compact || undefined}>
    <span className="aw-when">{until(next, now, zone, locale)}</span>
    <a className="aw-title" href={next.href}>{next.title}</a>
    <span className="aw-time"><bdi>{time(next.start, locale)} – {time(next.end, locale)}</bdi>{next.location && <> · <bdi>{next.location}</bdi></>}</span>
    {room
      ? <a className="aw-join" {...room}><Video size={18} aria-hidden/>{t("calendar.feed.join")}</a>
      : <span className="aw-ribbon" aria-hidden>
          <span className="aw-track">
            {blocks.map(block => <i key={block.id} data-past={block.past || undefined} style={{ ...tint(block.color), insetInlineStart: block.start * 100 + "%", width: `max(6px, ${block.length * 100}%)` }}/>)}
            {mark !== undefined && <b style={{ insetInlineStart: mark * 100 + "%" }}/>}
          </span>
          <small><bdi>{time(from, locale)}</bdi><bdi>{time(to, locale)}</bdi></small>
        </span>}
  </div>;
}

function Ahead({ days, now }: { days: AgendaDay[]; now: number }) {
  const t = useT();
  const locale = useLocale();
  const format = useFormatLocale();
  return <div className="aw aw-days" style={{ "--days": days.length } as CSSProperties}>
    {days.map((day, index) => {
      const events = index ? day.events : day.events.filter(({ end, allDay }) => allDay || end > now);
      const room = events.length > 3 ? 2 : 3;
      return <section key={day.date} data-today={!index || undefined}>
        <a href={"#/calendar/day/" + day.date} aria-label={displayDate(day.start, locale, { weekday: "long", month: "long", day: "numeric" })}>
          <span>{displayDate(day.start, locale, { weekday: "short" })}</span><b>{dayNumber(day.date, format)}</b>
        </a>
        {events.slice(0, room).map(event => <a key={event.id} className="aw-event" href={event.href} style={tint(event.color)} title={event.title}>
          <span>{event.title}</span><small><bdi>{event.allDay ? t("calendar.allDay") : time(event.start, locale)}</bdi></small>
        </a>)}
        {events.length > room && <a className="aw-more" href={"#/calendar/day/" + day.date}>{t("calendar.desk.more", { count: displayNumber(events.length - room) })}</a>}
        {!events.length && <p>{t("calendar.desk.free")}</p>}
      </section>;
    })}
  </div>;
}

/** Calendar on the Workbench desk: the date, the next event, or the days ahead. */
export default function AgendaWidget({ size, compact, preview }: WidgetProps) {
  const t = useT();
  const zone = displayTimeZone();
  const me = useSession()?.principal?.user.id;
  const now = useMinute();
  const { today } = calendarDays(zone, now);
  const untitled = t("calendar.noTitle");
  const load = useCallback(async () => {
    const { start } = calendarDays(zone, Date.now());
    const [calendars, occurrences] = await Promise.all([
      calendarApi.calendars(),
      calendarApi.events({ from: instant(start(today)), to: instant(start(addDays(today, DAYS))), timeZone: zone }),
    ]);
    return agendaEvents(occurrences, calendars, me, untitled);
  }, [zone, me, untitled, today]);
  const sample = useMemo(() => {
    if (!preview) return undefined;
    const hour = Math.ceil(Date.now() / 3600000) * 3600000;
    const event = (id: string, title: string, start: number, length: number, color: string) =>
      ({ id, event: id, title, href: "#/calendar", start, end: start + length * MINUTE, allDay: false, color });
    const { start } = calendarDays(zone, Date.now());
    const on = (day: number, at: number) => start(addDays(today, day)) + at * 60 * MINUTE;
    return [
      event("a", t("calendar.desk.sample.review"), hour, 45, "#1967d2"), event("b", t("calendar.desk.sample.lunch"), on(1, 12), 60, "#0b8043"),
      event("c", t("calendar.desk.sample.call"), on(1, 15), 30, "#f4511e"), event("d", t("calendar.desk.sample.review"), on(2, 10), 60, "#1967d2"),
      event("e", t("calendar.desk.sample.call"), on(4, 14), 30, "#f4511e"),
    ];
  }, [preview, zone, today, t]);
  const { data, failed, retry } = useWidgetData(load, { events: ["calendar.*"], sample });
  if (!data) return <WidgetWaiting failed={failed} retry={retry}/>;
  const days = agendaDays(data, zone, now, DAYS);
  if (size === "icon") return <Today day={days[0]} now={now}/>;
  if (size === "small") return <Next events={data} days={days} now={now} zone={zone} compact={compact}/>;
  return <Ahead days={days.slice(0, compact ? 3 : 5)} now={now}/>;
}
