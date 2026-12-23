import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { failureText } from "@/components/shared/failure-text";
import { ApiError } from "@/lib/api/client";
import { replaceDocument } from "@/lib/session";
import { announceErasure, forgetHere, type Erasure } from "../api/erasure";

type Refusal = { text: string; show: () => void };
type Written = { path: string; notice: string };

const goneText = "Não encontramos este cliente. Ele pode ter sido removido ou unido a outro cadastro.";

function lateFailure(error: Error) {
  const isConflict = error instanceof ApiError && error.status === 409;
  return (isConflict && error.detail?.message) || failureText(error);
}

export function useFinalWrite(action: string, busyRef: React.RefObject<boolean>) {
  const here = useRef(false);
  const [pending, setPending] = useState(false);

  useEffect(() => {
    here.current = true;
    return () => {
      here.current = false;
    };
  }, []);

  async function run(
    erasure: Erasure,
    write: () => Promise<Written | Refusal>,
    onFailure: (error: Error) => Promise<void> | void,
  ) {
    if (busyRef.current) return;
    busyRef.current = true;
    setPending(true);
    try {
      const result = await write();
      if (!("text" in result)) {
        announceErasure(erasure);
        if (here.current) {
          replaceDocument(result.path, result.notice);
          return;
        }
        forgetHere(erasure, result.notice);
      } else if (here.current) result.show();
      else toast.error(`${action}: ${result.text}`);
    } catch (error) {
      if (error instanceof ApiError && error.status === 404) {
        announceErasure(erasure);
        if (here.current) {
          replaceDocument("/clientes", { warning: goneText });
          return;
        }
        forgetHere(erasure, { warning: `${action}: ${goneText}` });
      } else if (error instanceof Error) {
        if (here.current) await onFailure(error);
        else toast.error(`${action}: ${lateFailure(error)}`);
      }
    }
    busyRef.current = false;
    setPending(false);
  }

  return { pending, run };
}
