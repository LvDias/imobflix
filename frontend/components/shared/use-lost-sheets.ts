import { useQueryClient, type QueryKey } from "@tanstack/react-query";
import { useEffect, useEffectEvent, useLayoutEffect, useRef } from "react";
import { closeLostSheets, lossInSheets, onSheetRefused, sayTextIsLost } from "./text-loss";

// Longer than the page takes to draw an answer, or itself on the way back.
const drawn = 100;

// Says that what was typed is gone when the sheets of a page leave with the reading that they hang from, or are not there on
// the way back, or are there with the form made again: these close. `page` is the one that they say they are of (SheetPage),
// and `hears` tells the readings that may take them.
export function useLostSheets(page: string | undefined, isShown: boolean, hears: (queryKey: QueryKey) => boolean) {
  const queryClient = useQueryClient();
  const typedIn = useRef<{ page: string; loss: string }>(undefined);
  // Between leaving the page and looking at it again on the way back.
  const wasLeft = useRef(false);

  const look = useEffectEvent(() => {
    if (!isShown || !page) return;
    const loss = lossInSheets(page);
    // An answer that arrives on the way back finds the form already made again, without the text.
    if (!loss && wasLeft.current) return;
    typedIn.current = loss ? { page, loss } : undefined;
  });
  const say = useEffectEvent(() => {
    const isBack = wasLeft.current;
    wasLeft.current = false;
    if (!typedIn.current || lossInSheets(typedIn.current.page, { orSending: true })) return;
    const { page: left, loss } = typedIn.current;
    typedIn.current = undefined;
    if (isBack) closeLostSheets(left);
    sayTextIsLost(loss);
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

  // Sent between the answer and the drawing: the sheet may even be closed by then, with everything saved.
  useEffect(() => {
    const forget = () => {
      typedIn.current = undefined;
    };
    document.addEventListener("submit", forget, true);
    return () => document.removeEventListener("submit", forget, true);
  }, []);

  // The reading that takes the sheet away may have come first, with the page still to draw it.
  useEffect(() => onSheetRefused(() => look()), []);

  // A page left behind may come back without its sheets: what they held is asked before it is hidden.
  useLayoutEffect(
    () => () => {
      look();
      wasLeft.current = true;
    },
    [],
  );

  useEffect(() => {
    if (!isShown) say();
  }, [isShown]);
}
