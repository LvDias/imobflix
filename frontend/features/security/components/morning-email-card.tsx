"use client";

import { useId, useRef } from "react";
import { toast } from "sonner";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { failureText, maybeDone } from "@/components/shared/failure-text";
import { FormAlert } from "@/components/shared/form-alert";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { Card } from "@/components/ui/card";
import { Checkbox } from "@/components/ui/checkbox";
import { Skeleton } from "@/components/ui/skeleton";
import { useMorningEmail, useSaveMorningEmail } from "../api/use-morning-email";
import { focusOnPage } from "./use-form-focus";

export function MorningEmailCard() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { data: saved, error, isFetching, refetch } = useMorningEmail();
  return (
    <Card className="gap-4 p-4">
      <h2 ref={headingRef} tabIndex={-1} className="text-base font-semibold">
        E-mail da manhã
      </h2>
      {saved && <Choice enabled={saved.enabled} />}
      {!saved && error && (
        <ErrorState
          description="Não foi possível carregar sua escolha do e-mail da manhã."
          retrying={isFetching}
          onRetry={() => {
            void refetch();
            headingRef.current?.focus();
          }}
        />
      )}
      {!saved && !error && (
        <Delayed>
          <div aria-busy="true">
            <span className="sr-only">Carregando o e-mail da manhã…</span>
            <Skeleton className="h-16 w-full" />
          </div>
        </Delayed>
      )}
    </Card>
  );
}

function Choice({ enabled }: { enabled: boolean }) {
  const id = useId();
  const { mutate, isPending, variables, error } = useSaveMorningEmail();

  function save(next: boolean) {
    if (isPending) return;
    mutate(next, {
      onSuccess: () =>
        toast.success(
          next
            ? "Pronto. O primeiro chega amanhã de manhã, se houver algo na agenda."
            : "E-mail da manhã desligado.",
        ),
    });
  }

  return (
    <div className="space-y-2">
      {error && (
        <div ref={focusOnPage} tabIndex={-1}>
          <FormAlert>
            {isUnconfirmed(error)
              ? maybeDone(
                  error,
                  "sua escolha foi salva",
                  "veja se a caixa abaixo está como você quer antes de repetir",
                )
              : failureText(error)}
          </FormAlert>
        </div>
      )}
      <label htmlFor={id} className="flex min-h-11 items-center gap-3 text-sm">
        <Checkbox
          id={id}
          checked={isPending ? variables : enabled}
          aria-disabled={isPending}
          aria-describedby={`${id}-help`}
          onCheckedChange={(checked) => save(checked === true)}
        />
        Quero receber o e-mail da manhã
      </label>
      <p id={`${id}-help`} className="text-sm text-muted-foreground">
        Um e-mail por dia, de manhã, com quantos follow-ups e visitas você tem e os horários. Sem nomes de clientes. Em
        dia sem nada, não enviamos.
      </p>
    </div>
  );
}
