import { useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { dropDoubt } from "@/components/shared/lasting-notice";
import { ApiError } from "@/lib/api/client";
import { sayActionFailure } from "../../shared/action-doubt";
import { failureMessage, isStale } from "../../shared/components/record-form";
import { nothingSaved, recordGone } from "../../shared/messages";

function failureOf(error: Error) {
  if (error instanceof ApiError && error.status === 404) return recordGone;
  return isStale(error) ? nothingSaved : failureMessage(error);
}

// `key` is of the action on one record, which outlives its row. `what` says which, without its amount or description: the doubt goes
// with the person to other pages.
export type RowAction = { name: string; key: string; what: string };

export function useRowAction() {
  const client = useQueryClient();
  const sending = useRef(false);
  const [running, setRunning] = useState<string>();

  const run = async ({ name, key, what }: RowAction, action: () => Promise<void>, onSettled: () => void) => {
    if (sending.current) return;
    sending.current = true;
    setRunning(name);
    try {
      await action();
      dropDoubt(key);
    } catch (failure) {
      const error = failure instanceof Error ? failure : new Error();
      sayActionFailure(key, error, failureOf(error), what, "confira na Conciliação antes de repetir");
    }
    await client.invalidateQueries({ queryKey: ["finance"] });
    sending.current = false;
    setRunning(undefined);
    onSettled();
  };
  return { run, running };
}
