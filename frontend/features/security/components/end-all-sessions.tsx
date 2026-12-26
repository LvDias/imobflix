"use client";

import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { failureText } from "@/components/shared/failure-text";
import { saidDoubt } from "@/components/shared/lasting-notice";
import { Button } from "@/components/ui/button";
import { replaceDocument, signInPath } from "@/lib/session";
import { useEndAllSessions, useReloadSessions } from "../api/use-sessions";
import { buttonClass } from "./inline-form";

export function EndAllSessions({
  locked,
  headingRef,
}: {
  locked: boolean;
  headingRef: React.RefObject<HTMLElement | null>;
}) {
  const { mutate, isPending, isSuccess } = useEndAllSessions();
  const reload = useReloadSessions();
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
          onError: (error) => {
            const next = "confira em Aparelhos conectados: se ainda houver outras, encerre de novo";
            if (!saidDoubt(error, "all-sessions", "as sessões foram encerradas", next)) return toast.error(failureText(error));
            // With all of them ended this reading is refused, and that alone leads to the sign-in.
            void reload();
          },
        });
      }}
    />
  );
}
