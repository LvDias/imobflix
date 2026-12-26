import { ApiError } from "@/lib/api/client";
import { readSoon } from "./as-asked";
import { maybeDone } from "./failure-text";
import { isUnconfirmed } from "./form-sheet";
import { dropDoubt, sayDoubt } from "./lasting-notice";

// When the answer was lost, `isDone` reads now, out of the cache, whether it worked. A reading that fails, or takes long,
// answers nothing.
export async function doneOrThrow(write: Promise<unknown>, isDone: (signal: AbortSignal) => Promise<unknown>) {
  try {
    await write;
  } catch (error) {
    if (!(error instanceof Error && isUnconfirmed(error))) throw error;
    if (!(await readSoon(isDone).catch(() => false))) throw error;
  }
}

// `read` gives the whole list: a removal worked when the item is not in it.
export const removedOrGone = (
  write: Promise<unknown>,
  id: string,
  read: (signal: AbortSignal) => Promise<{ id: string }[]>,
) => doneOrThrow(write, async (signal) => !(await read(signal)).some((item) => item.id === id));

// An answer to the same action on the same item takes its doubt away, also when it says that the item is gone or changed.
export async function answered<Saved>(key: string, write: Promise<Saved>) {
  try {
    const saved = await write;
    dropDoubt(key);
    return saved;
  } catch (error) {
    if (error instanceof ApiError && [404, 409].includes(error.status)) dropDoubt(key);
    throw error;
  }
}

// Returns whether the answer was lost, and then says so in a notice that stays. `next` says which list to check.
export function saidDoubt(error: unknown, key: string, what: string, next: string) {
  if (!(error instanceof Error && isUnconfirmed(error))) return false;
  sayDoubt(key, maybeDone(error, what, next));
  return true;
}
