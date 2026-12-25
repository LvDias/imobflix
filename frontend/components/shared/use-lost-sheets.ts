import { useQueryClient, type QueryKey } from "@tanstack/react-query";
import { useEffect, useEffectEvent, useLayoutEffect, useRef } from "react";
import { toast } from "sonner";
import { focusNext } from "./focus-next";
import { lastingNotice } from "./lasting-notice";
import { shownTitle } from "./shown-element";

// What is being sent says by itself what came of it, and a sheet on its way out was closed by the person.
const hasTyped = (page: string) =>
  document.querySelector(
    `[role=dialog][data-state=open] [data-slot=form-sheet-footer][data-page="${page}"][data-dirty]:not([data-pending])`,
  ) !== null;

// Longer than the page takes to draw an answer, or itself on the way back.
const drawn = 100;

// Says that what was typed is gone when the sheets of a page leave with the reading that they hang from, or are not there on
// the way back. `page` is the one that they say they are of (SheetPage), and `hears` tells the readings that may take them.
export function useLostSheets(page: string | undefined, isShown: boolean, hears: (queryKey: QueryKey) => boolean) {
  const queryClient = useQueryClient();
  const typedIn = useRef<string>(undefined);

  const look = useEffectEvent(() => {
    if (isShown && page) typedIn.current = hasTyped(page) ? page : undefined;
  });
  const say = useEffectEvent(() => {
    if (!typedIn.current || hasTyped(typedIn.current)) return;
    typedIn.current = undefined;
    toast.warning("O que você digitou não foi salvo.", lastingNotice);
    // After the sheets that left say where they leave the focus.
    setTimeout(() => focusNext(null, shownTitle()));
  });

  // An answer is heard before the page draws it, while the sheets are still there.
  const hear = useEffectEvent((queryKey: QueryKey) => {
    if (!hears(queryKey)) return false;
    look();
    return true;
  });
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout>;
    const later = () => {
      clearTimeout(timer);
      timer = setTimeout(() => say(), drawn);
    };
    // What a page left behind lost is said on the way back.
    later();
    const stop = queryClient.getQueryCache().subscribe((event) => {
      if (event.type !== "updated" || !["success", "error", "setState"].includes(event.action.type)) return;
      if (hear(event.query.queryKey)) later();
    });
    return () => {
      clearTimeout(timer);
      stop();
    };
  }, [queryClient]);

  // A page left behind may come back without its sheets: what they held is asked before it is hidden.
  useLayoutEffect(() => () => look(), []);

  useEffect(() => {
    if (!isShown) say();
  }, [isShown]);
}
