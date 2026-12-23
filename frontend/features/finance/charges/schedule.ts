export type Schedule = { month: number | null; due_day: number; notice_day: number };

export const shownDate = (date: string) => date.split("-").reverse().join("/");

function dateIn(year: number, monthIndex: number, day: number) {
  const lastDay = new Date(Date.UTC(year, monthIndex + 1, 0)).getUTCDate();
  return new Date(Date.UTC(year, monthIndex, Math.min(day, lastDay))).toISOString().slice(0, 10);
}

function dayAfter(date: string) {
  const [year, month, day] = date.split("-").map(Number);
  return new Date(Date.UTC(year, month - 1, day + 1)).toISOString().slice(0, 10);
}

export function firstDueFrom({ month, due_day }: Schedule, date: string) {
  const [year, dateMonth] = date.split("-").map(Number);
  const monthIndex = (month ?? dateMonth) - 1;
  const due = dateIn(year, monthIndex, due_day);
  return due >= date ? due : dateIn(year, monthIndex + (month ? 12 : 1), due_day);
}

export const firstDueAfter = (schedule: Schedule, date: string) => firstDueFrom(schedule, dayAfter(date));

export function noticeFor({ due_day, notice_day }: Schedule, dueDate: string) {
  const [year, month] = dueDate.split("-").map(Number);
  return dateIn(year, month - (notice_day > due_day ? 2 : 1), notice_day);
}

export function countLate(schedule: Schedule, paidUntil: string, today: string) {
  let count = 0;
  for (let due = firstDueAfter(schedule, paidUntil); due < today; due = firstDueAfter(schedule, due)) count += 1;
  return count;
}
