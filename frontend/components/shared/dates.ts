import { businessDate, formatDay } from "@/components/shared/business-date";

const saoPaulo = new Intl.DateTimeFormat("sv-SE", {
  timeZone: "America/Sao_Paulo",
  dateStyle: "short",
  timeStyle: "short",
});

export function localDateTime(instant: string | Date = new Date()) {
  const [date = "", time = ""] = saoPaulo.format(new Date(instant)).split(" ");
  return { date, time };
}

export function toInstant(date: string, time: string) {
  const standard = new Date(`${date}T${time}:00-03:00`);
  const summer = new Date(`${date}T${time}:00-02:00`);
  const local = localDateTime(standard);
  return (local.date === date && local.time === time ? standard : summer).toISOString();
}

export { formatDay };

export function nearDay(date: string) {
  if (date === businessDate()) return "Hoje";
  if (date === businessDate(1)) return "Amanhã";
  if (date === businessDate(-1)) return "Ontem";
  return formatDay(date);
}

export type DueDate = { due_on: string; due_time?: string | null };

export function dueText({ due_on, due_time }: DueDate) {
  return due_time ? `${nearDay(due_on)} às ${due_time.slice(0, 5)}` : nearDay(due_on);
}

export function isLate({ due_on }: DueDate) {
  return due_on < businessDate();
}

export function hasPassedToday({ due_on, due_time }: DueDate) {
  const now = localDateTime();
  return due_on === now.date && Boolean(due_time) && String(due_time).slice(0, 5) < now.time;
}
