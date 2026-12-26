import { useRef } from "react";
import { isStale } from "@/components/shared/failure-text";
import { isUnconfirmed } from "@/components/shared/form-sheet";

// Whether the record has what was sent. What cannot be compared, such as a document that comes masked, is not as sent.
export function isAsSent(sent: object, now: object) {
  return Object.entries(sent).every(([name, value]) => {
    if (value === undefined) return true;
    const saved: unknown = (now as Record<string, unknown>)[name];
    if (Array.isArray(value)) {
      return Array.isArray(saved) && saved.length === value.length && value.every((one) => saved.includes(one));
    }
    return (saved ?? null) === value;
  });
}

// The form still says "Salvando…": with a bad network, a doubt soon is worth more than a certainty minutes later. Also over
// the renewal of the session, which the signal does not stop.
export async function readSoon<Saved>(read: (signal: AbortSignal) => Promise<Saved>) {
  const limit = AbortSignal.timeout(10_000);
  const late = new Promise<never>((_, reject) => limit.addEventListener("abort", () => reject(limit.reason)));
  return Promise.race([read(limit), late]);
}

// When the answer of a change was lost, the record says whether it is as asked, and then it was a success. It never says by
// whom. A conflict right after a lost answer may come from that same request.
export function useAsAsked() {
  const wasLost = useRef(false);
  return async <Saved extends object>(request: Promise<Saved>, sent: object, read: (signal: AbortSignal) => Promise<Saved>) => {
    try {
      return await request;
    } catch (error) {
      if (!(error instanceof Error)) throw error;
      const isLost = isUnconfirmed(error);
      if (!isLost && !(wasLost.current && isStale(error))) throw error;
      wasLost.current ||= isLost;
      // Out of the cache: the open form decides by itself when it takes another version.
      const now = await readSoon(read).catch(() => undefined);
      if (now && isAsSent(sent, now)) return now;
      throw error;
    }
  };
}
