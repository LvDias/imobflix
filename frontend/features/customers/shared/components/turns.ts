/** At most `limit` at the same time, in the order they were asked for. One that is given up while it waits leaves the line. */
export function turns(limit: number) {
  const waiting: (() => void)[] = [];
  let busy = 0;
  return async <Result>(signal: AbortSignal, work: () => Promise<Result>) => {
    signal.throwIfAborted();
    if (busy < limit) busy += 1;
    else {
      await new Promise<void>((resolve, reject) => {
        waiting.push(resolve);
        signal.addEventListener("abort", () => {
          const place = waiting.indexOf(resolve);
          if (place < 0) return;
          waiting.splice(place, 1);
          reject(signal.reason);
        });
      });
    }
    try {
      signal.throwIfAborted();
      return await work();
    } finally {
      const next = waiting.shift();
      if (next) next();
      else busy -= 1;
    }
  };
}
