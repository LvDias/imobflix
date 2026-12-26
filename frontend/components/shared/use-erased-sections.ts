import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useEffectEvent, useLayoutEffect, useRef } from "react";
import { sayTextIsLost, typedSheetsOf } from "./lost-text";
import { shownTitle } from "./shown-element";

// For a record that stays on the page after part of its data was erased: the sections that leave take their sheets away.
export function useErasedSections([area, kind, id]: string[], isErased: boolean) {
  const queryClient = useQueryClient();
  const typed = useRef<Element[]>([]);
  const wasErased = useRef(isErased);

  const look = useEffectEvent(() => {
    if (!isErased) typed.current = typedSheetsOf(id);
  });
  useLayoutEffect(() => () => look(), []);
  // The answer is heard before the page draws it.
  useEffect(
    () =>
      queryClient.getQueryCache().subscribe(({ query: { queryKey }, type }) => {
        if (type === "updated" && queryKey[0] === area && queryKey[1] === kind && queryKey[2] === id) look();
      }),
    [area, id, kind, queryClient],
  );

  useEffect(() => {
    const isNews = isErased && !wasErased.current;
    wasErased.current = isErased;
    if (!isNews || !typed.current.some((sheet) => !sheet.isConnected)) return;
    sayTextIsLost();
    // After the sheets that closed say where they leave the focus.
    const timer = setTimeout(() => {
      if (document.activeElement === document.body) shownTitle()?.focus();
    });
    return () => clearTimeout(timer);
  }, [isErased]);
}
