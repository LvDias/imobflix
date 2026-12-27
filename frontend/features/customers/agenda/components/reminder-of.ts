import { toInstant, type DueDate } from "@/features/customers/shared/components/dates";

const before = 10 * 60_000;
const lateUntil = 30 * 60_000;

// The one that counts now, if any: ten minutes before, or at the hour and while it is not too late.
export function reminderOf({ id, due_on, due_time }: DueDate & { id: string }, now: number) {
  if (!due_time) return undefined;
  const hour = due_time.slice(0, 5);
  const dueAt = Date.parse(toInstant(due_on, hour));
  if (now < dueAt - before || now >= dueAt + lateUntil) return undefined;
  const isBefore = now < dueAt;
  return {
    key: `${id} ${due_on} ${hour} ${isBefore ? "before" : "at"}`,
    since: isBefore ? dueAt - before : dueAt,
    title: isBefore ? `Daqui a pouco, às ${hour}` : `Marcado para ${hour}`,
  };
}
