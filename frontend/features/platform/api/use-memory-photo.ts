import { useCallback, useEffect, useRef, useState } from "react";

/**
 * A photo of somebody else, only in the memory of who shows it: never in the cache of the queries. It is dropped when the part of
 * the page that shows it closes, also when Next only hides the page.
 */
export function useMemoryPhoto() {
  const [address, setAddress] = useState<string>();
  const held = useRef<{ reading?: AbortController; address?: string }>({});

  const drop = useCallback(() => {
    const { reading, address: last } = held.current;
    held.current = {};
    reading?.abort();
    if (last) URL.revokeObjectURL(last);
    setAddress(undefined);
  }, []);

  // False when it was dropped before it came.
  const read = useCallback(
    async (ask: (signal: AbortSignal) => Promise<Blob>) => {
      drop();
      const reading = new AbortController();
      held.current = { reading };
      try {
        const photo = await ask(reading.signal);
        if (reading.signal.aborted) return false;
        const next = URL.createObjectURL(photo);
        held.current = { reading, address: next };
        setAddress(next);
        return true;
      } catch (error) {
        if (reading.signal.aborted) return false;
        throw error;
      }
    },
    [drop],
  );

  useEffect(() => drop, [drop]);
  return { address, read, drop };
}
