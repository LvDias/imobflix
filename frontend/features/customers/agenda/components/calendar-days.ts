import type { components } from "@/lib/api/schema";
import type { Birthday } from "../api/use-agenda";

export type CalendarView = "mes" | "semana" | "dia";
export type CalendarEvent = { id: string; time: string | null } & (
  | { kind: "birthday"; birthday: Birthday }
  | { kind: "follow-up"; followUp: components["schemas"]["FollowUpDto"] }
);

const dayMinutes = 24 * 60;
// Of the hours that show also without any event.
const [firstHour, lastHour] = [7, 20];
export const hourRem = 4;
export const eventRem = 2.75;
// A follow-up has no end: this is only what its height takes in the grid.
const drawnMinutes = Math.ceil((eventRem / hourRem) * 60);

const inWords = (options: Intl.DateTimeFormatOptions) => {
  const format = new Intl.DateTimeFormat("pt-BR", { timeZone: "UTC", ...options });
  return (day: string) => format.format(new Date(day));
};
export const dayText = inWords({ weekday: "long", day: "numeric", month: "long", year: "numeric" });
export const weekdayText = inWords({ weekday: "short" });
export const weekdayLetter = inWords({ weekday: "narrow" });
const monthName = inWords({ month: "long" });

const toDay = (date: Date) => date.toISOString().slice(0, 10);

function addDays(day: string, days: number) {
  const date = new Date(day);
  date.setUTCDate(date.getUTCDate() + days);
  return toDay(date);
}

function monthOf(day: string, months = 0) {
  const date = new Date(day);
  const [year, month] = [date.getUTCFullYear(), date.getUTCMonth() + months];
  return { first: toDay(new Date(Date.UTC(year, month, 1))), last: toDay(new Date(Date.UTC(year, month + 1, 0))) };
}

const sundayOf = (day: string) => addDays(day, -new Date(day).getUTCDay());

export function daysOf(view: CalendarView, day: string) {
  if (view === "dia") return [day];
  const { first, last } = view === "mes" ? monthOf(day) : { first: day, last: day };
  const days: string[] = [];
  for (let next = sundayOf(first); next <= last || days.length % 7 !== 0; next = addDays(next, 1)) days.push(next);
  return days;
}

export function moveBy(view: CalendarView, day: string, step: 1 | -1) {
  if (view !== "mes") return addDays(day, view === "dia" ? step : step * 7);
  const { first, last } = monthOf(day, step);
  const same = `${first.slice(0, 8)}${day.slice(8)}`;
  return same < last ? same : last;
}

export function titleOf(view: CalendarView, day: string) {
  if (view === "dia") return dayText(day);
  if (view === "mes") return `${monthName(day)} de ${day.slice(0, 4)}`;
  const [from, to] = [sundayOf(day), addDays(sundayOf(day), 6)];
  const [year, lastYear] = [from.slice(0, 4), to.slice(0, 4)];
  const isSameMonth = from.slice(0, 7) === to.slice(0, 7);
  const start = `${Number(from.slice(8))}${isSameMonth ? "" : ` de ${monthName(from)}`}${year === lastYear ? "" : ` de ${year}`}`;
  return `${start} a ${Number(to.slice(8))} de ${monthName(to)} de ${lastYear}`;
}

// The birthdays first, and then as the API orders the rest, with what has no time before the hours.
export function eventsByDay(followUps: components["schemas"]["FollowUpDto"][], birthdays: Birthday[]) {
  const days = new Map<string, CalendarEvent[]>();
  const add = (day: string, event: CalendarEvent) => days.set(day, [...(days.get(day) ?? []), event]);
  for (const birthday of birthdays) add(birthday.birthday_on, { id: birthday.id, time: null, kind: "birthday", birthday });
  const all = followUps.map((followUp): [string, CalendarEvent] => [
    followUp.due_on,
    { id: followUp.id, time: followUp.due_time?.slice(0, 5) ?? null, kind: "follow-up", followUp },
  ]);
  for (const [day, event] of all) if (!event.time) add(day, event);
  for (const [day, event] of all) if (event.time) add(day, event);
  return days;
}

export function minutesOf(time: string) {
  const [hours = 0, minutes = 0] = time.split(":").map(Number);
  return hours * 60 + minutes;
}

// The last ones of the day go up a little, to fit in it.
const startOf = (time: string) => Math.min(minutesOf(time), dayMinutes - drawnMinutes);

export function hoursOf(times: string[], now?: string) {
  const starts = times.map(startOf);
  const ends = starts.map((start) => start + drawnMinutes - 1);
  const minutes = [...starts, ...ends, ...(now ? [minutesOf(now)] : [])];
  const hours = minutes.map((minute) => Math.floor(minute / 60));
  return { first: Math.min(firstHour, ...hours), last: Math.max(lastHour, ...hours) };
}

// Side by side, in lanes, what would cover each other. Past `maxLanes`, the last lane has only how many are left.
export function place<Event extends { time: string | null }>(events: Event[], maxLanes = Infinity) {
  const groups: { event: Event; start: number; lane: number }[][] = [];
  let ends: number[] = [];
  let group: (typeof groups)[number] = [];
  const timed = events.flatMap((event) => (event.time ? [{ event, start: startOf(event.time) }] : []));
  for (const { event, start } of timed.sort((a, b) => a.start - b.start)) {
    if (ends.every((end) => end <= start)) {
      ends = [];
      group = [];
      groups.push(group);
    }
    const free = ends.findIndex((end) => end <= start);
    const lane = free === -1 ? ends.length : free;
    ends[lane] = start + drawnMinutes;
    group.push({ event, start, lane });
  }
  return groups.map((all) => {
    const needed = Math.max(...all.map(({ lane }) => lane)) + 1;
    const isWhole = needed <= maxLanes;
    const shown = all.filter(({ lane }) => isWhole || lane < maxLanes - 1);
    const left = all.filter(({ lane }) => !isWhole && lane >= maxLanes - 1);
    return { lanes: Math.min(needed, maxLanes), shown, more: left[0] && { start: left[0].start, count: left.length } };
  });
}
