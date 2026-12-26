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
import { marketingConsentText } from "@/lib/legal";
import { useMarketingConsent, useSaveMarketingConsent, type MarketingConsent } from "../api/use-marketing-consent";
import { formatDay } from "./last-use";
import { focusOnPage } from "./use-form-focus";

export function MarketingCard() {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const { data: consent, error, isFetching, refetch } = useMarketingConsent();
  return (
    <Card className="gap-4 p-4">
      <h2 ref={headingRef} tabIndex={-1} className="text-base font-semibold">
        Novidades e ofertas
      </h2>
      {consent && <ConsentField consent={consent} />}
      {!consent && error && (
        <ErrorState
          description="Não foi possível carregar sua escolha."
          retrying={isFetching}
          onRetry={() => {
            void refetch();
            headingRef.current?.focus();
          }}
        />
      )}
      {!consent && !error && (
        <Delayed>
          <div aria-busy="true">
            <span className="sr-only">Carregando sua escolha…</span>
            <Skeleton className="h-16 w-full" />
          </div>
        </Delayed>
      )}
    </Card>
  );
}

function ConsentField({ consent }: { consent: MarketingConsent }) {
  const id = useId();
  const { mutate, isPending, variables, error } = useSaveMarketingConsent();

  function save(granted: boolean) {
    if (isPending) return;
    mutate(granted, {
      onSuccess: () => toast.success(granted ? "Autorização registrada." : "Autorização retirada."),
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
                  variables ? "a autorização foi registrada" : "a autorização foi retirada",
                  "veja se a caixa abaixo está como você quer antes de repetir",
                )
              : failureText(error)}
          </FormAlert>
        </div>
      )}
      <label htmlFor={id} className="flex min-h-11 items-center gap-3 text-sm">
        <Checkbox
          id={id}
          checked={isPending ? variables : consent.granted}
          aria-disabled={isPending}
          aria-describedby={`${id}-help`}
          onCheckedChange={(checked) => save(checked === true)}
        />
        {marketingConsentText}
      </label>
      <p id={`${id}-help`} className="text-sm text-muted-foreground">
        {consent.granted && consent.granted_at && `Autorizado em ${formatDay(consent.granted_at)}. `}
        É opcional e você pode mudar quando quiser.
      </p>
    </div>
  );
}
