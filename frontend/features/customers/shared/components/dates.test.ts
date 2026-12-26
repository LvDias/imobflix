import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { dueText, hasPassedToday, isLate, localDateTime, nearDay, toInstant } from "./dates";

describe("dates in America/Sao_Paulo", () => {
  beforeEach(() => vi.useFakeTimers({ now: new Date("2026-12-23T01:30:00Z") }));
  afterEach(() => vi.useRealTimers());

  it("names the near days by the business date, not the UTC one", () => {
    expect(["2026-12-21", "2026-12-22", "2026-12-23", "2026-12-20"].map(nearDay)).toEqual([
      "Ontem",
      "Hoje",
      "Amanhã",
      "20/12/2026",
    ]);
    expect(dueText({ due_on: "2026-12-22", due_time: "14:00:00" })).toBe("Hoje às 14:00");
    expect(dueText({ due_on: "2026-12-23", due_time: null })).toBe("Amanhã");
  });

  it.each([
    ["2026-12-21", null, true, false],
    ["2026-12-21", "23:59:00", true, false],
    ["2026-12-22", null, false, false],
    ["2026-12-22", "22:29:00", false, true],
    ["2026-12-22", "22:30:00", false, false],
    ["2026-12-23", "08:00:00", false, false],
  ])("%s %s late: %s, passed today: %s", (due_on, due_time, late, passed) => {
    expect(isLate({ due_on, due_time })).toBe(late);
    expect(hasPassedToday({ due_on, due_time })).toBe(passed);
  });

  it("calls the one of today late only when the day turns in São Paulo", () => {
    const due = { due_on: "2026-12-22", due_time: "22:00:00" };
    vi.setSystemTime(new Date("2026-12-23T02:59:59Z"));
    expect([isLate(due), hasPassedToday(due)]).toEqual([false, true]);
    vi.setSystemTime(new Date("2026-12-23T03:00:00Z"));
    expect([isLate(due), hasPassedToday(due)]).toEqual([true, false]);
  });

  it("turns a local time into an instant, also in a past summer time", () => {
    expect(toInstant("2026-12-22", "14:05")).toBe("2026-12-22T17:05:00.000Z");
    expect(toInstant("2018-12-22", "14:05")).toBe("2018-12-22T16:05:00.000Z");
    expect(localDateTime("2018-12-22T16:05:00Z")).toEqual({ date: "2018-12-22", time: "14:05" });
  });
});
