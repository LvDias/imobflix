import { useRef } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { focusNext, rowAfter, useRemovalLanding } from "@/components/shared/focus-next";
import { dropDoubt } from "@/components/shared/lasting-notice";
import { ApiError } from "@/lib/api/client";
import { sayActionFailure } from "../../shared/action-doubt";
import { failureMessage, isStale } from "../../shared/components/record-form";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { nothingSaved, recordGone } from "../../shared/messages";

function failureOf(error: Error) {
  if (error instanceof ApiError && error.status === 404) return recordGone;
  return isStale(error) ? nothingSaved : failureMessage(error);
}

// `key` is of the action on one commission, which outlives its row. `what` says which, without its amount or customer: the doubt goes
// with the person to other pages.
export type ReviewStep = { run: () => Promise<unknown>; done: string; key: string; what: string };

export function useReviewStep<Row extends HTMLElement>(headingRef: HeadingRef, place = "Comissões") {
  const client = useQueryClient();
  const rowRef = useRef<Row>(null);
  const landingRef = useRemovalLanding();
  const sending = useRef(false);
  const step = useMutation({
    mutationFn: ({ run }: ReviewStep) => run(),
    onSuccess: (_, { done, key }) => {
      dropDoubt(key);
      toast.success(done);
    },
    onError: (error, { key, what }) => {
      sayActionFailure(key, error, failureOf(error), what, `confira em ${place} antes de repetir`);
    },
    onSettled: () => client.invalidateQueries({ queryKey: ["finance"] }),
  });

  const take = async (asked: ReviewStep) => {
    if (sending.current) return;
    sending.current = true;
    landingRef.current = (rowRef.current && rowAfter(rowRef.current)) ?? headingRef.current;
    await step.mutateAsync(asked).catch(() => {});
    sending.current = false;
    // The row stayed, and the button that was pressed left it.
    setTimeout(() => focusNext(null, rowRef.current));
  };
  return { rowRef, take, pending: step.isPending };
}
