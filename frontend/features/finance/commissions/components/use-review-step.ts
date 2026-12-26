import { useId, useRef } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { rowAfter, useRemovalLanding } from "@/components/shared/focus-next";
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

export function useReviewStep<Row extends HTMLElement>(headingRef: HeadingRef) {
  const client = useQueryClient();
  const row = useId();
  const rowRef = useRef<Row>(null);
  const landingRef = useRemovalLanding();
  const sending = useRef(false);
  const step = useMutation({
    mutationFn: ({ run }: { run: () => Promise<unknown>; done: string }) => run(),
    onSuccess: (_, { done }) => {
      dropDoubt(row);
      toast.success(done);
    },
    onError: (error) => {
      sayActionFailure(row, error, failureOf(error), "a mudança foi feita", "confira em Comissões antes de repetir");
    },
    onSettled: () => client.invalidateQueries({ queryKey: ["finance"] }),
  });

  const take = async (run: () => Promise<unknown>, done: string) => {
    if (sending.current) return;
    sending.current = true;
    landingRef.current = (rowRef.current && rowAfter(rowRef.current)) ?? headingRef.current;
    await step.mutateAsync({ run, done }).catch(() => {});
    sending.current = false;
  };
  return { rowRef, take, pending: step.isPending };
}
