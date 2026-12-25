import { useEffectEvent, useLayoutEffect, useRef, useState } from "react";

export type ChangeOnReturn = { text: string; takesFocus: boolean };

// The page that comes back shows what was read before, and nothing is sent until it is read again. `changeOf` gets the first
// reading after coming back, and the one from before leaving. What it answers is said until the page is left again.
// While the form is on its way the comparison waits: it counts only if the sending fails, and the failure keeps the focus.
export function useReadOnReturn<Data>(
  data: Data | undefined,
  readAt: number,
  isSending = false,
  changeOf?: (now: Data, before: Data, isAfterSending: boolean) => ChangeOnReturn | undefined,
) {
  const [returnedAt, setReturnedAt] = useState(0);
  const [change, setChange] = useState<ChangeOnReturn>();
  const hasLeft = useRef(false);
  // The effects of the page that came back run before it is drawn with the new time.
  const returned = useRef(0);
  const before = useRef<Data>(undefined);
  const hasWaited = useRef(false);
  const isFresh = readAt > returnedAt;

  const leave = useEffectEvent(() => {
    hasLeft.current = true;
    setChange(undefined);
    // Hidden again before any reading: what counts is still what was there the first time.
    before.current ??= data;
  });
  useLayoutEffect(() => {
    if (hasLeft.current) {
      returned.current = Date.now();
      setReturnedAt(returned.current);
    }
    return () => leave();
  }, []);

  const compare = useEffectEvent(() => {
    const last = before.current;
    if (readAt <= returned.current || last === undefined || data === undefined) return;
    if (isSending) {
      hasWaited.current = true;
      return;
    }
    const isAfterSending = hasWaited.current;
    hasWaited.current = false;
    before.current = undefined;
    const change = changeOf?.(data, last, isAfterSending);
    setChange(change && { ...change, takesFocus: change.takesFocus && !isAfterSending });
  });
  // Before the screen is painted, as on opening: `changeOf` may bring the new values to the form.
  useLayoutEffect(() => compare(), [data, readAt, isSending]);

  return { isFresh, change };
}
