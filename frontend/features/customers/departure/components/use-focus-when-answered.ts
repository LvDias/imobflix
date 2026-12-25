import { useLayoutEffect, useRef } from "react";
import { focusNext } from "@/components/shared/focus-next";

// The buttons leave the page when the answer is drawn, and the closing question gives the focus back to one of them
// before that. So the focus only moves once the answer is there,
// and only when the person did not go somewhere else.
export function useFocusWhenAnswered(isAnswered: boolean, itemRef: React.RefObject<HTMLElement | null>) {
  const isWaiting = useRef(false);
  useLayoutEffect(() => {
    if (!isWaiting.current || !isAnswered) return;
    isWaiting.current = false;
    const item = itemRef.current;
    focusNext(item?.closest("li") ?? null, item);
  });
  return (waits: boolean) => {
    isWaiting.current = waits;
  };
}
