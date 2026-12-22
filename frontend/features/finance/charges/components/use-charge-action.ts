import { useRef } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { ApiError } from "@/lib/api/client";
import { failureMessage, isConflict, isStale } from "../../shared/components/record-form";
import { recordGone } from "../../shared/messages";

type ChargeAction = { run: () => Promise<unknown>; done: string; onCard?: boolean };

export function useChargeAction(onClose: () => void) {
  const client = useQueryClient();
  const element = useRef<HTMLDivElement>(null);
  const sending = useRef(false);
  const reload = () => client.invalidateQueries({ queryKey: ["finance"] });
  const { mutateAsync, variables, error, isPending, isSuccess } = useMutation({
    mutationFn: ({ run }: ChargeAction) => run(),
    onSuccess: reload,
  });
  const isClosed = () => !element.current || element.current.closest("[data-state=closed]") !== null;

  const act = async (action: ChargeAction) => {
    if (sending.current) return;
    sending.current = true;
    try {
      await mutateAsync(action);
    } catch (failure) {
      sending.current = false;
      const gone = failure instanceof ApiError && failure.status === 404;
      if (gone) toast.error(recordGone);
      else if (isClosed() && failure instanceof Error) toast.error(failureMessage(failure));
      if (failure instanceof ApiError && !isStale(failure)) await reload();
      if (gone && !isClosed()) onClose();
      return;
    }
    toast.success(action.done);
    if (!isClosed()) onClose();
  };

  const reloadAndClose = () => {
    void reload();
    onClose();
  };
  const inInvoice = Boolean(error && isConflict(error) && !isStale(error) && variables?.onCard);
  return { element, act, error, inInvoice, pending: isPending || isSuccess, reloadAndClose };
}
