import { useEffect, useEffectEvent, useInsertionEffect, useRef } from "react";

// Next also cleans the effects of a page that it only hides. This runs when the component really goes away.
export function useOnUnmount(end: () => void) {
  const isGoing = useRef(false);
  const onGone = useEffectEvent(end);
  // Hiding a page does not undo this one, and it goes before the others.
  useInsertionEffect(() => {
    isGoing.current = false;
    return () => {
      isGoing.current = true;
    };
  }, []);
  useEffect(
    () => () => {
      if (isGoing.current) onGone();
    },
    [],
  );
}
