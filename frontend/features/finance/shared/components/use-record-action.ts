import { useLayoutEffect, useRef, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { useAfterSuccess, useLateDescription, useSheetPlace } from "@/components/shared/form-sheet";
import { ApiError } from "@/lib/api/client";
import { failureMessage, isStale } from "./record-form";
import { recordGone } from "../messages";

// Without the usual “Recarregue”: that would throw away what was typed.
const changedElsewhere = "Estes dados foram alterados em outro lugar.";

type RecordAction = { name?: string; run: () => Promise<unknown>; done: string };

// `held`: there is text not saved around the actions. Then nothing here closes the sheet, nor offers to reload it.
export function useRecordAction<Action extends RecordAction>(onClose: () => void, held = false) {
  const client = useQueryClient();
  const element = useRef<HTMLDivElement>(null);
  const sending = useRef(false);
  const reload = () => client.invalidateQueries({ queryKey: ["finance"] });
  const heldNow = useRef(held);
  useLayoutEffect(() => {
    heldNow.current = held;
  }, [held]);
  // The record changed or is gone, and the sheet stayed because of the text.
  const [stayed, setStayed] = useState(false);
  const { mutateAsync, variables, error, isPending, isSuccess } = useMutation({
    mutationFn: ({ run }: Action) => run(),
    onSuccess: reload,
  });
  const placeOf = useSheetPlace();
  const describe = useLateDescription();
  const afterSuccess = useAfterSuccess();

  // Once the person types over a failure it does not come back: it would take the focus from the field.
  const [passed, setPassed] = useState<Error | null>(null);
  if (held && error && passed !== error) setPassed(error);

  const close = () => {
    if (heldNow.current) setStayed(true);
    else onClose();
  };

  const act = async (action: Action) => {
    if (sending.current) return;
    sending.current = true;
    try {
      await mutateAsync(action);
    } catch (failure) {
      sending.current = false;
      const gone = failure instanceof ApiError && failure.status === 404;
      const place = placeOf();
      const late = place === "shown" ? undefined : { description: describe(place) };
      if (gone) toast.error(recordGone, late);
      else if (late && failure instanceof Error) toast.error(failureMessage(failure), late);
      else if (heldNow.current && failure instanceof Error) {
        toast.error(isStale(failure) ? changedElsewhere : failureMessage(failure), {
          ...lastingNotice,
          description: `“${action.name}” falhou. O que você digitou continua na tela.`,
        });
      }
      if (failure instanceof ApiError && !isStale(failure)) await reload();
      if (gone) afterSuccess(close, close);
      return;
    }
    toast.success(action.done);
    afterSuccess(close, close);
  };

  const reloadAndClose = () => {
    void reload();
    onClose();
  };
  return {
    element,
    act,
    error: error === passed ? null : error,
    last: variables,
    pending: isPending || isSuccess,
    reloadAndClose,
    isOutdated: stayed || (passed !== null && isStale(passed)),
  };
}
