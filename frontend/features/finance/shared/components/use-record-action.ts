import { useLayoutEffect, useRef, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { maybeDone } from "@/components/shared/failure-text";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { isUnconfirmed, useAfterSuccess, useLateDescription, useSheetPlace } from "@/components/shared/form-sheet";
import { ApiError } from "@/lib/api/client";
import { failureMessage, isStale, useReloadAndClose } from "./record-form";
import { recordGone } from "../messages";

// Without the usual “Recarregue”: that would throw away what was typed.
const changedElsewhere = "Estes dados foram alterados em outro lugar.";

type RecordAction = { name: string; run: () => Promise<unknown>; done: string };

// `list`: where the person checks what came of an action whose answer was lost.
// `held`: there is text not saved around the actions. Then nothing here closes the sheet, nor offers to reload it.
export function useRecordAction<Action extends RecordAction>(onClose: () => void, list: string, held = false) {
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

  const unsureText = (failure: Error, name: string) =>
    isUnconfirmed(failure) ? maybeDone(failure, `“${name}” foi feito`, `confira em ${list} antes de repetir`) : undefined;

  const close = () => {
    if (heldNow.current) setStayed(true);
    else onClose();
  };

  const reloading = useReloadAndClose(close);

  const act = async (action: Action) => {
    if (sending.current || reloading.isPending) return;
    sending.current = true;
    reloading.reset();
    try {
      await mutateAsync(action);
    } catch (failure) {
      sending.current = false;
      const gone = failure instanceof ApiError && failure.status === 404;
      const place = placeOf();
      const text = failure instanceof Error ? (unsureText(failure, action.name) ?? failureMessage(failure)) : "";
      if (heldNow.current && (place === "shown" || place === "hidden") && failure instanceof Error) {
        const onScreen = "O que você digitou continua na tela.";
        toast.error(isStale(failure) ? changedElsewhere : gone ? recordGone : text, {
          ...lastingNotice,
          description: isUnconfirmed(failure) ? onScreen : `“${action.name}” falhou. ${onScreen}`,
        });
      } else {
        const late = place === "shown" ? undefined : { description: describe(place) };
        if (gone) toast.error(recordGone, late);
        else if (late && failure instanceof Error) toast.error(text, isUnconfirmed(failure) ? undefined : late);
      }
      if (failure instanceof Error && !isStale(failure)) await reload();
      if (gone) afterSuccess(close, close);
      return;
    }
    toast.success(action.done);
    afterSuccess(close, close);
  };

  return {
    element,
    act,
    error: error === passed ? null : error,
    unconfirmed: error && variables ? unsureText(error, variables.name) : undefined,
    last: variables,
    pending: isPending || isSuccess || reloading.isPending,
    reloading,
    isOutdated: stayed || (passed !== null && isStale(passed)),
  };
}
