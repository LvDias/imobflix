import { useRef } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { useAfterSuccess, useLateDescription, useSheetPlace } from "@/components/shared/form-sheet";
import { ApiError } from "@/lib/api/client";
import { failureMessage, isStale } from "./record-form";
import { recordGone } from "../messages";

type RecordAction = { run: () => Promise<unknown>; done: string };

export function useRecordAction<Action extends RecordAction>(onClose: () => void) {
  const client = useQueryClient();
  const element = useRef<HTMLDivElement>(null);
  const sending = useRef(false);
  const reload = () => client.invalidateQueries({ queryKey: ["finance"] });
  const { mutateAsync, variables, error, isPending, isSuccess } = useMutation({
    mutationFn: ({ run }: Action) => run(),
    onSuccess: reload,
  });
  const placeOf = useSheetPlace();
  const describe = useLateDescription();
  const afterSuccess = useAfterSuccess();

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
      if (failure instanceof ApiError && !isStale(failure)) await reload();
      if (gone) afterSuccess(onClose, onClose);
      return;
    }
    toast.success(action.done);
    afterSuccess(onClose, onClose);
  };

  const reloadAndClose = () => {
    void reload();
    onClose();
  };
  return { element, act, error, last: variables, pending: isPending || isSuccess, reloadAndClose };
}
