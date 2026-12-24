import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useEffectEvent, useRef } from "react";
import { toast } from "sonner";
import { isTermsOutdated } from "@/components/shared/failure-text";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { shownElement, shownTitle } from "@/components/shared/shown-element";
import { useUnsavedText } from "@/components/shared/use-unsaved-text";
import { ApiError } from "@/lib/api/client";

// The API does not give this record to this person any more, so the page may not keep showing what it read before.
// New terms are only a question: after the answer the same page goes on.
export function refusalOf(error: unknown) {
  if (!(error instanceof ApiError) || isTermsOutdated(error)) return;
  if (error.status === 404) return "gone";
  if (error.status === 403) return "forbidden";
}

// For the page of a record: `isErased` when it stops showing it. The readings of the pages left behind go too.
export function useErasedRecord(queryKey: string[], isShown: boolean, isErased: boolean) {
  const queryClient = useQueryClient();
  const hasUnsavedText = useUnsavedText();
  const wasShown = useRef(false);
  const losesText = useRef(false);
  const [, area, id] = queryKey;

  const lookForText = useEffectEvent(() => {
    losesText.current = shownElement("[data-dirty]") !== null || hasUnsavedText();
  });

  // The answer is heard before the page draws it, while the sheets are still there.
  useEffect(
    () =>
      queryClient.getQueryCache().subscribe(({ query, type }) => {
        if (type === "updated" && query.queryKey[1] === area && query.queryKey[2] === id) lookForText();
      }),
    [area, id, queryClient],
  );

  useEffect(() => {
    if (isShown) wasShown.current = true;
    if (!isErased) return;
    queryClient.removeQueries({ queryKey: ["customers"], type: "inactive" });
    if (!wasShown.current) return;
    wasShown.current = false;
    if (losesText.current) toast.warning("O que você digitou não foi salvo.", lastingNotice);
    // After the sheets that closed say where they leave the focus.
    const timer = setTimeout(() => shownTitle()?.focus());
    return () => clearTimeout(timer);
  }, [isErased, isShown, queryClient]);
}
