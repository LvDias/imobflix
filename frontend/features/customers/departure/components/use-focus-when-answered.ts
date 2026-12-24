import { useLayoutEffect, useRef } from "react";

// The buttons leave the page when the answer is drawn, and the closing question gives the focus back to one of them
// before that. So the focus only moves once the answer is there.
export function useFocusWhenAnswered(isAnswered: boolean, itemRef: React.RefObject<HTMLElement | null>) {
  const isWaiting = useRef(false);
  useLayoutEffect(() => {
    if (!isWaiting.current || !isAnswered) return;
    isWaiting.current = false;
    itemRef.current?.focus();
  });
  return (waits: boolean) => {
    isWaiting.current = waits;
  };
}
