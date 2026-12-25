import { useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { failureText } from "@/components/shared/failure-text";
import { lastingNotice } from "@/components/shared/lasting-notice";
import { ApiError } from "@/lib/api/client";
import { replaceDocument } from "@/lib/session";
import { announceErasure, forgetHere, sayingSheetsAreLost, type Erasure } from "@/features/customers/shared/api/erasure";

type Refusal = { text: string; show: () => void };
type Written = { path: string; notice: string };

export type CustomerList = { path: string; name: string; gone: string };
export const customers: CustomerList = {
  path: "/clientes",
  name: "Clientes",
  gone: "Ele pode ter sido removido ou unido a outro cadastro.",
};
export const removedCustomers: CustomerList = {
  path: "/clientes/removidos",
  name: "Clientes removidos",
  gone: "Os dados dele podem já ter sido apagados.",
};
export const goneText = ({ gone }: CustomerList) => `Não encontramos este cliente. ${gone}`;

const isUnconfirmed = (failure: string | Error) =>
  failure instanceof Error && !(failure instanceof ApiError && failure.status < 500);

function sayLate(action: string, failure: string | Error, list: CustomerList, alsoDone: string) {
  if (isUnconfirmed(failure)) {
    toast.error(`Não deu para confirmar se foi feito. Confira em ${list.name}.`, {
      ...lastingNotice,
      description: `“${action}” ficou sem resposta depois que você saiu da página.${alsoDone}`,
    });
    return;
  }
  const isConflict = failure instanceof ApiError && failure.status === 409;
  const reason =
    typeof failure === "string" ? failure : (isConflict && failure.detail?.message) || failureText(failure);
  toast.error(reason, {
    ...lastingNotice,
    description: `“${action}” não foi feito. A resposta chegou depois que você saiu da página.${alsoDone}`,
  });
}

export function useFinalWrite(action: string, busyRef: React.RefObject<boolean>, list = customers) {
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
    // What was already done before the failure, for who no longer sees the form.
    whatWasDone?: () => string | undefined,
  ) {
    if (busyRef.current) return;
    busyRef.current = true;
    setPending(true);
    try {
      const result = await write();
      if (!("text" in result)) {
        announceErasure(erasure);
        if (here.current) {
          // The sheet that did this is not typed in any more: these are of other pages.
          replaceDocument(result.path, sayingSheetsAreLost(result.notice));
          return;
        }
        forgetHere(erasure, result.notice);
      } else if (here.current) result.show();
      else sayLate(action, result.text, list, "");
    } catch (error) {
      const done = whatWasDone?.();
      const alsoDone = done ? ` ${done}` : "";
      if (error instanceof ApiError && error.status === 404) {
        announceErasure(erasure);
        if (here.current) {
          replaceDocument(list.path, sayingSheetsAreLost({ warning: goneText(list) + alsoDone }));
          return;
        }
        forgetHere(erasure, { warning: `${action}: ${goneText(list)}${alsoDone}` });
      } else if (error instanceof Error) {
        if (here.current) await onFailure(error);
        else {
          if (isUnconfirmed(error)) void queryClient.invalidateQueries({ queryKey: ["customers"] });
          sayLate(action, error, list, alsoDone);
        }
      }
    }
    busyRef.current = false;
    setPending(false);
  }

  return { pending, run };
}
