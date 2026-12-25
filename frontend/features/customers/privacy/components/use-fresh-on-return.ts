import { useEffectEvent, useLayoutEffect, useRef, useState } from "react";

// A key that changes when the person leaves the page: what confirms something that cannot be undone is never found there on
// coming back. While it is sending, only after the answer.
export function useFreshOnReturn(busyRef: React.RefObject<boolean>) {
  const [exits, setExits] = useState(0);
  const hasLeft = useRef(false);
  const startAgain = useEffectEvent(() => {
    if (!hasLeft.current || busyRef.current) return;
    hasLeft.current = false;
    setExits((count) => count + 1);
  });
  useLayoutEffect(() => {
    startAgain();
    return () => {
      hasLeft.current = true;
      startAgain();
    };
  }, []);
  return exits;
}
