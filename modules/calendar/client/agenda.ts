import type { PlainDate } from "@open-workspace/core/localization";
import { addDays, calendarDays, epochMilliseconds } from "@open-workspace/intl/time";
import type { CalendarView, Occurrence } from "./api";

/* What Calendar shows on the Workbench desk: the person's own events and the ones they are invited to. */

export interface AgendaEvent {
  id: string;
  event: string;
  title: string;
  href: string;
  start: number;
  end: number;
  allDay: boolean;
  color: string;
  location?: string;
  /** A meeting held elsewhere. One of the workspace's own is `meeting`, and its room is asked for when it is near. */
  join?: string;
  meeting?: boolean;
}
type Shown = Pick<Occurrence, "id" | "event" | "calendar" | "recurrenceId" | "title" | "start" | "end" | "time" | "color" | "location" | "conferenceUrl" | "meeting" | "invited" | "hidden" | "response" | "visibility">;

export function agendaEvents(occurrences: readonly Shown[], calendars: readonly Pick<CalendarView, "id" | "owner" | "access">[], me: string | undefined, untitled: string): AgendaEvent[] {
  const own = new Set(calendars.filter(({ owner, access }) => me ? owner.id === me : access === "manage").map(({ id }) => id));
  const seen = new Set<string>();
  return occurrences.filter(item => {
    if (item.hidden || !item.event || item.response === "declined" || !own.has(item.calendar) && !item.invited) return false;
    const key = item.event + "/" + item.recurrenceId;
    return !seen.has(key) && seen.add(key);
  }).map(item => ({
    id: item.id, event: item.event, title: item.title || untitled, start: epochMilliseconds(item.start), end: epochMilliseconds(item.end),
    allDay: item.time.kind === "allDay", color: item.color, location: item.location,
    join: item.conferenceUrl && /^https:\/\//i.test(item.conferenceUrl) ? item.conferenceUrl : undefined,
    meeting: item.meeting && !item.conferenceUrl,
    href: "#/calendar?" + new URLSearchParams({ calendar: item.calendar, event: item.event, anchor: "1", occurrence: item.recurrenceId }),
  })).sort((a, b) => Number(b.allDay) - Number(a.allDay) || a.start - b.start || a.end - b.end);
}

export interface AgendaDay { date: PlainDate; start: number; end: number; events: AgendaEvent[] }

/** The next days with their events, today first. An event over several days is on each of them. */
export function agendaDays(events: readonly AgendaEvent[], zone: string, now: number, count: number): AgendaDay[] {
  const calendar = calendarDays(zone, now);
  return Array.from({ length: count }, (_, index) => {
    const date = addDays(calendar.today, index);
    const start = calendar.start(date);
    const end = calendar.end(date);
    return { date, start, end, events: events.filter(event => event.start < end && event.end > start) };
  });
}

/** The one to be ready for: under way or next. An event of the whole day waits for nothing. */
export const nextOf = (events: readonly AgendaEvent[], now: number) =>
  events.filter(({ allDay, end }) => !allDay && end > now).sort((a, b) => a.start - b.start)[0] as AgendaEvent | undefined;

const HOUR = 3600000;

/** A day as a ribbon from 8 to 18, longer when something is earlier or later. Positions are shares of its length. */
export function ribbon({ start, end, events }: AgendaDay, now: number) {
  const timed = events.filter(({ allDay }) => !allDay);
  const from = Math.max(start, Math.min(start + 8 * HOUR, ...timed.map(event => Math.floor((event.start - start) / HOUR) * HOUR + start)));
  const to = Math.min(end, Math.max(start + 18 * HOUR, ...timed.map(event => Math.ceil((event.end - start) / HOUR) * HOUR + start)));
  const share = (at: number) => Math.max(0, Math.min(1, (at - from) / (to - from)));
  return {
    from, to, now: now > from && now < to ? share(now) : undefined,
    blocks: timed.map(event => ({ id: event.id, color: event.color, past: event.end <= now, start: share(event.start), length: share(event.end) - share(event.start) })),
  };
}
