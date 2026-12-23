import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { failureText } from "@/components/shared/failure-text";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { ApiError } from "@/lib/api/client";
import { replaceDocument } from "@/lib/session";
import { announceErasure, forgetHere, type Erasure } from "../api/erasure";

type Refusal = { text: string; show: () => void };
type Written = { path: string; notice: string };

const goneText = "Não encontramos este cliente. Ele pode ter sido removido ou unido a outro cadastro.";

const isUnconfirmed = (failure: string | Error) =>
  failure instanceof Error && !(failure instanceof ApiError && failure.status < 500);

function sayLate(action: string, failure: string | Error) {
  if (isUnconfirmed(failure)) {
    toast.error("Não deu para confirmar se foi feito. Confira em Clientes.", {
      ...lastingNotice,
      description: `“${action}” ficou sem resposta depois que você saiu da página.`,
    });
    return;
  }
  const isConflict = failure instanceof ApiError && failure.status === 409;
  const reason =
    typeof failure === "string" ? failure : (isConflict && failure.detail?.message) || failureText(failure);
  toast.error(reason, {
    ...lastingNotice,
    description: `“${action}” não foi feito. A resposta chegou depois que você saiu da página.`,
  });
}

export function useFinalWrite(action: string, busyRef: React.RefObject<boolean>) {
  const queryClient = useQueryClient();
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
      else sayLate(action, result.text);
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
        else {
          if (isUnconfirmed(error)) void queryClient.invalidateQueries({ queryKey: ["customers"] });
          sayLate(action, error);
        }
      }
    }
    busyRef.current = false;
    setPending(false);
  }

  return { pending, run };
}
