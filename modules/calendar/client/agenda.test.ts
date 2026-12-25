import assert from "node:assert/strict";
import { test } from "node:test";
import { epochMilliseconds } from "@open-workspace/intl/time";
import { agendaDays, agendaEvents, nextOf, ribbon } from "./agenda.ts";

const zone = "Europe/Berlin";
const now = epochMilliseconds("2026-12-25T10:20:00Z");
const base = { calendar: "mine", color: "#1967d2", visibility: "default" as const, time: { kind: "instant" } as never };
const item = (event: string, start: string, end: string, more: object = {}) =>
  ({ ...base, id: event + start, event, recurrenceId: start, title: event, start: start as never, end: end as never, ...more });
const calendars = [{ id: "mine", owner: { id: "ada" }, access: "manage" as const }, { id: "team", owner: { id: "grace" }, access: "write" as const }];

test("the agenda is the person's own events and their invitations, each once", () => {
  const events = agendaEvents([
    item("review", "2026-12-25T13:00:00Z", "2026-12-25T14:00:00Z", { conferenceUrl: "https://meet.example.com/a" }),
    item("review", "2026-12-25T13:00:00Z", "2026-12-25T14:00:00Z", { calendar: "team", invited: true }),
    item("others", "2026-12-25T11:00:00Z", "2026-12-25T12:00:00Z", { calendar: "team" }),
    item("invited", "2026-12-25T09:00:00Z", "2026-12-25T09:30:00Z", { calendar: "team", invited: true, title: "", meeting: true }),
    item("declined", "2026-12-25T15:00:00Z", "2026-12-25T16:00:00Z", { response: "declined" }),
    item("hidden", "2026-12-25T15:00:00Z", "2026-12-25T16:00:00Z", { hidden: true }),
    item("unsafe", "2026-12-26T09:00:00Z", "2026-12-26T10:00:00Z", { conferenceUrl: "javascript:alert(1)" }),
    item("trip", "2026-12-24T23:00:00Z", "2026-12-26T23:00:00Z", { time: { kind: "allDay" } }),
  ], calendars, "ada", "Untitled");
  assert.deepEqual(events.map(({ title }) => title), ["trip", "Untitled", "review", "unsafe"]);
  assert.equal(events[2].join, "https://meet.example.com/a");
  assert.equal(events[3].join, undefined);
  assert.deepEqual(events.map(({ meeting }) => !!meeting), [false, true, false, false]);
  assert.equal(nextOf(events, now)?.title, "review");
  assert.equal(nextOf(events, epochMilliseconds("2026-12-25T09:10:00Z"))?.title, "Untitled");
  assert.equal(nextOf(events, epochMilliseconds("2026-12-27T09:10:00Z")), undefined);
  const days = agendaDays(events, zone, now, 3);
  assert.deepEqual(days.map(({ date, events }) => [date, events.map(({ title }) => title)]), [
    ["2026-12-25", ["trip", "Untitled", "review"]], ["2026-12-26", ["trip", "unsafe"]], ["2026-12-27", []],
  ]);
});

test("the ribbon covers the working day and stretches for what is outside it", () => {
  const events = agendaEvents([item("a", "2026-12-25T08:00:00Z", "2026-12-25T10:00:00Z"), item("b", "2026-12-25T19:30:00Z", "2026-12-25T20:30:00Z")], calendars, "ada", "");
  const [today, tomorrow] = agendaDays(events, zone, now, 2);
  const { from, to, blocks, now: mark } = ribbon(today, now);
  assert.equal((from - today.start) / 3600000, 8);
  assert.equal((to - today.start) / 3600000, 22);
  assert.deepEqual(blocks.map(({ start, length, past }) => [Math.round(start * 14 * 100) / 100, Math.round(length * 14 * 100) / 100, past]), [[1, 2, true], [12.5, 1, false]]);
  assert.ok(mark! > 0.2 && mark! < 0.3);
  assert.equal(ribbon(tomorrow, now).now, undefined);
});
