import { expect, it } from "vitest";
import { countLate, firstDueAfter, firstDueFrom, noticeFor } from "./schedule";

const schedule = (month: number | null, due_day: number, notice_day = 1) => ({ month, due_day, notice_day });

it.each([
  [schedule(null, 31), "2025-12-31", "2026-01-31"],
  [schedule(null, 31), "2026-01-31", "2026-02-28"],
  [schedule(null, 31), "2026-02-28", "2026-03-31"],
  [schedule(null, 10), "2025-11-09", "2025-11-10"],
  [schedule(null, 10), "2025-12-31", "2026-01-10"],
  [schedule(2, 29), "2027-02-27", "2027-02-28"],
  [schedule(2, 29), "2027-02-28", "2028-02-29"],
])("the first due date of %o after %s is %s", (rule, paidUntil, due) => {
  expect(firstDueAfter(rule, paidUntil)).toBe(due);
});

it("today still counts for a charge that starts today", () => {
  expect(firstDueFrom(schedule(null, 10), "2025-11-10")).toBe("2025-11-10");
});

it.each([
  [10, 5, "2026-01-10", "2026-01-05"],
  [10, 10, "2026-01-10", "2026-01-10"],
  [3, 28, "2026-01-03", "2025-12-28"],
  [5, 31, "2026-03-05", "2026-02-28"],
  [31, 30, "2026-02-28", "2026-02-28"],
])("due on day %i with notice on day %i: %s is announced on %s", (due, notice, dueDate, noticeDate) => {
  expect(noticeFor(schedule(null, due, notice), dueDate)).toBe(noticeDate);
});

it("counts the due dates before today, not today's", () => {
  expect(countLate(schedule(null, 22), "2026-09-22", "2026-12-22")).toBe(2);
  expect(countLate(schedule(null, 10), "2026-12-10", "2026-12-22")).toBe(0);
});
