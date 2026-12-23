import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { failureText } from "@/components/shared/failure-text";
import { replaceDocument } from "@/lib/session";
import { announceErasure, forgetContacts } from "../api/erasure";

type Refusal = { text: string; show: () => void };
type Written = { erased: string[]; path: string; notice: string };

export function useFinalWrite(busyRef: React.RefObject<boolean>) {
  const queryClient = useQueryClient();
  const here = useRef(false);
  const [pending, setPending] = useState(false);

  useEffect(() => {
    here.current = true;
    return () => {
      here.current = false;
    };
  }, []);

  function release() {
    busyRef.current = false;
    setPending(false);
  }

  async function run(write: () => Promise<Written | Refusal>, onFailure: (error: Error) => Promise<void> | void) {
    if (busyRef.current) return;
    busyRef.current = true;
    setPending(true);
    try {
      const result = await write();
      if ("text" in result) {
        if (here.current) result.show();
        else toast.error(result.text);
      } else {
        announceErasure(result.erased);
        if (here.current) {
          replaceDocument(result.path, result.notice);
          return;
        }
        forgetContacts(queryClient, result.erased);
        toast.success(result.notice);
      }
    } catch (error) {
      if (!(error instanceof Error)) return;
      if (here.current) await onFailure(error);
      else toast.error(failureText(error));
    }
    release();
  }

  return { pending, run };
}
