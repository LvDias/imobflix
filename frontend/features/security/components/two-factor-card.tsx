"use client";

import { ShieldCheck, TriangleAlert } from "lucide-react";
import { useState } from "react";
import { flushSync } from "react-dom";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { useConfirmTwoFactor, useTwoFactor, type TwoFactor } from "../api/use-two-factor";
import { buttonClass } from "./inline-form";
import { RecoveryCodes } from "./recovery-codes";
import type { Forms } from "./security-page";
import { TwoFactorDisable } from "./two-factor-disable";
import { TwoFactorSetup } from "./two-factor-setup";
import { useFormFocus } from "./use-form-focus";

export function TwoFactorCard({
  forms,
  codes,
  onCodes,
}: {
  forms: Forms;
  codes: string[] | null;
  onCodes: (codes: string[] | null) => void;
}) {
  const { data: status, isFetching, refetch } = useTwoFactor();
  const { triggerRef, headingRef, close, focusHeading } = useFormFocus(forms);
  const confirm = useConfirmTwoFactor(onCodes);
  const [codesMissed, setCodesMissed] = useState(false);
  const open = forms.open === "two-factor";

  const isOnNow = async () => (await refetch()).data?.enabled === true;
  const finish = (missed = false) => {
    flushSync(() => {
      confirm.reset();
      onCodes(null);
      setCodesMissed(missed);
      forms.show(null);
    });
    focusHeading();
  };

  function content() {
    if (codes) return <RecoveryCodes codes={codes} onDone={() => finish()} />;
    if (!status) {
      if (isFetching) return <TwoFactorSkeleton />;
      return (
        <ErrorState
          description="Não foi possível carregar a verificação em duas etapas."
          onRetry={() => {
            void refetch();
            headingRef.current?.focus();
          }}
        />
      );
    }
    if (open && status.enabled) return <TwoFactorDisable isOnNow={isOnNow} onOff={() => finish()} onCancel={close} />;
    if (open) {
      return (
        <TwoFactorSetup
          confirm={confirm}
          isOnNow={isOnNow}
          onAlreadyOn={() => finish()}
          onCodesMissed={() => finish(true)}
          onCancel={close}
        />
      );
    }
    return (
      <>
        <Status status={status} />
        {status.enabled && codesMissed && (
          <Alert role="status">
            <TriangleAlert aria-hidden />
            <AlertDescription>
              A verificação está ativada, mas os códigos de recuperação não chegaram a esta página. Se você não os
              guardou, desative e ative de novo para gerar outros.
            </AlertDescription>
          </Alert>
        )}
        <div>
          <Button
            ref={triggerRef}
            variant="outline"
            className={buttonClass}
            disabled={forms.locked}
            onClick={() => forms.show("two-factor")}
          >
            {status.enabled ? "Desativar" : "Ativar"}
          </Button>
        </div>
      </>
    );
  }

  return (
    <Card className="gap-4 p-4">
      <h2 ref={headingRef} tabIndex={-1} className="text-base font-semibold">
        Verificação em duas etapas
      </h2>
      {content()}
    </Card>
  );
}

function Status({ status: { enabled, recovery_codes_left: left } }: { status: TwoFactor }) {
  if (!enabled) {
    return (
      <div className="space-y-2">
        <p className="font-semibold">Desativada</p>
        <p className="text-sm text-muted-foreground">
          Além da senha, pediremos um código do seu celular. Assim, uma senha vazada não basta para entrar.
        </p>
      </div>
    );
  }
  const few = left <= 3;
  return (
    <div className="space-y-2">
      <p className="flex flex-wrap items-center gap-x-1.5">
        <ShieldCheck className="size-5 text-success" aria-hidden />
        <span className="font-semibold">Ativada</span>
        <span>
          · {left === 1 ? "Resta 1" : `Restam ${left}`} de 10 códigos de recuperação
        </span>
      </p>
      {few && (
        <p className="flex items-start gap-1.5 text-sm text-warning">
          <TriangleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
          Restam poucos códigos. Para gerar outros, desative e ative de novo.
        </p>
      )}
    </div>
  );
}

function TwoFactorSkeleton() {
  return (
    <Delayed>
      <div aria-busy="true" className="space-y-3">
        <span className="sr-only">Carregando verificação em duas etapas…</span>
        <Skeleton className="h-16 w-full" />
        <Skeleton className="h-11 w-full md:h-9 md:w-24" />
      </div>
    </Delayed>
  );
}
