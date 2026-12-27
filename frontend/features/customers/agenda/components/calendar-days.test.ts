import { describe, expect, it } from "vitest";
import { daysOf, eventsByDay, hoursOf, moveBy, place, titleOf } from "./calendar-days";
import { birthday, followUp } from "./test-support";

const at = (...times: string[]) => times.map((time) => ({ time }));
const lanesOf = (times: string[], maxLanes?: number) =>
  place(at(...times), maxLanes).map(({ lanes, shown, more }) => ({
    lanes,
    shown: shown.map(({ event, lane }) => `${event.time} ${lane}`),
    more: more?.count,
  }));

describe("the days of a period", () => {
  it.each([
    ["dia", "2026-12-22", "2026-12-22", "2026-12-22", 1],
    ["semana", "2026-12-22", "2026-12-20", "2026-12-26", 7],
    ["semana", "2026-12-27", "2026-12-27", "2027-01-02", 7],
    ["semana", "2027-01-02", "2026-12-27", "2027-01-02", 7],
    ["mes", "2026-12-22", "2026-11-29", "2027-01-02", 35],
    ["mes", "2027-01-31", "2026-12-27", "2027-02-06", 42],
    ["mes", "2026-02-10", "2026-02-01", "2026-02-28", 28],
  ] as const)("%s of %s goes from %s to %s, by whole weeks from Sunday", (view, day, from, to, length) => {
    const days = daysOf(view, day);
    expect([days[0], days.at(-1), days.length]).toEqual([from, to, length]);
    expect(new Set(days).size).toBe(length);
  });

  it.each([
    ["dia", "2026-12-31", 1, "2027-01-01"],
    ["semana", "2027-01-02", -1, "2026-12-26"],
    ["mes", "2026-12-31", 1, "2027-01-31"],
    ["mes", "2027-01-31", 1, "2027-02-28"],
    ["mes", "2027-01-15", -1, "2026-12-15"],
  ] as const)("%s of %s, %i away, is %s", (view, day, step, expected) => {
    expect(moveBy(view, day, step)).toBe(expected);
  });

  it.each([
    ["dia", "2026-12-22", "terça-feira, 22 de dezembro de 2026"],
    ["semana", "2026-12-22", "20 a 26 de dezembro de 2026"],
    ["semana", "2026-12-01", "29 de novembro a 5 de dezembro de 2026"],
    ["semana", "2027-01-01", "27 de dezembro de 2026 a 2 de janeiro de 2027"],
    ["mes", "2026-12-22", "dezembro de 2026"],
  ] as const)("%s of %s is called %s", (view, day, title) => {
    expect(titleOf(view, day)).toBe(title);
  });
});

describe("the events of a day", () => {
  it("has the birthdays, then what has no time, then the hours", () => {
    const day = "2026-12-22";
    const rows = [
      followUp("dez", 0, { due_on: day, due_time: "10:00" }),
      followUp("sem", 0, { due_on: day }),
      followUp("outro", 0, { due_on: "2026-12-23" }),
    ];
    const days = eventsByDay(rows, [birthday("bia", 0, { birthday_on: day })]);
    expect(days.get(day)?.map(({ id, time }) => [id, time])).toEqual([["bia", null], ["sem", null], ["dez", "10:00"]]);
    expect(days.get("2026-12-23")).toHaveLength(1);
  });

  it("puts side by side only what would cover each other", () => {
    expect(lanesOf(["11:00", "09:00", "09:30", "10:00"])).toEqual([
      { lanes: 2, shown: ["09:00 0", "09:30 1", "10:00 0"], more: undefined },
      { lanes: 1, shown: ["11:00 0"], more: undefined },
    ]);
    expect(place([{ time: null }])).toEqual([]);
  });

  it("says how many do not fit in the lanes, once for each group", () => {
    const nine = ["09:00", "09:00", "09:00"];
    expect(lanesOf(nine, 3)).toEqual([{ lanes: 3, shown: ["09:00 0", "09:00 1", "09:00 2"], more: undefined }]);
    expect(lanesOf([...nine, "09:10", "15:00"], 3)).toEqual([
      { lanes: 3, shown: ["09:00 0", "09:00 1"], more: 2 },
      { lanes: 1, shown: ["15:00 0"], more: undefined },
    ]);
  });

  it("keeps the last minutes of the day in the day, one beside the other", () => {
    const [group] = place(at("23:20", "23:59"));
    expect(group.lanes).toBe(2);
    expect(group.shown.every(({ start }) => start <= 24 * 60 - 41)).toBe(true);
  });

  it("shows more hours only for what is out of the usual ones", () => {
    expect(hoursOf(["09:00", "20:10"])).toEqual({ first: 7, last: 20 });
    expect(hoursOf(["05:30", "20:30"])).toEqual({ first: 5, last: 21 });
    expect(hoursOf(["23:59"], "00:10")).toEqual({ first: 0, last: 23 });
  });
});
