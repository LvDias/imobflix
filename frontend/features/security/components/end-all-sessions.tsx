"use client";

import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText } from "@/components/shared/failure-text";
import { Button } from "@/components/ui/button";
import { replaceDocument, signInPath } from "@/lib/session";
import { useEndAllSessions } from "../api/use-sessions";
import { buttonClass } from "./inline-form";

export function EndAllSessions({
  locked,
  headingRef,
}: {
  locked: boolean;
  headingRef: React.RefObject<HTMLElement | null>;
}) {
  const { mutate, isPending, isSuccess } = useEndAllSessions();
  const ending = isPending || isSuccess;
  return (
    <ConfirmDialog
      trigger={
        <Button variant="outline" className={`text-destructive ${buttonClass}`} disabled={locked} aria-disabled={ending}>
          {ending ? "Encerrando…" : "Encerrar todas as sessões"}
        </Button>
      }
      title="Encerrar todas as sessões?"
      description="Você sairá de todos os aparelhos, inclusive deste, e precisará entrar de novo."
      confirmLabel="Encerrar todas"
      headingRef={headingRef}
      onConfirm={() => {
        if (ending) return;
        mutate(undefined, {
          onSuccess: () => replaceDocument(signInPath({ notice: "sessoes-encerradas" })),
          onError: (error) => toast.error(failureText(error)),
        });
      }}
    />
  );
}
