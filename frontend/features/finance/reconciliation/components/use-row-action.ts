import { useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { toast } from "sonner";
import { ApiError } from "@/lib/api/client";
import { failureMessage, isStale } from "../../shared/components/record-form";
import { nothingSaved, recordGone } from "../../shared/messages";

function failureOf(failure: unknown) {
  const error = failure instanceof Error ? failure : new Error();
  if (error instanceof ApiError && error.status === 404) return recordGone;
  return isStale(error) ? nothingSaved : failureMessage(error);
}

export function useRowAction() {
  const client = useQueryClient();
  const sending = useRef(false);
  const [running, setRunning] = useState<string>();

  const run = async (name: string, action: () => Promise<void>, onSettled: () => void) => {
    if (sending.current) return;
    sending.current = true;
    setRunning(name);
    try {
      await action();
    } catch (failure) {
      toast.error(failureOf(failure));
    }
    await client.invalidateQueries({ queryKey: ["finance"] });
    sending.current = false;
    setRunning(undefined);
    onSettled();
  };
  return { run, running };
}
