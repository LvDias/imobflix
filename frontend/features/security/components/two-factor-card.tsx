"use client";

import { ShieldCheck, TriangleAlert } from "lucide-react";
import { useEffect, useEffectEvent, useState } from "react";
import { flushSync } from "react-dom";
import { readSoon } from "@/components/shared/as-asked";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { SupportContact } from "@/components/shared/support-contact";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useConfirmTwoFactor, useTwoFactor, type TwoFactor } from "../api/use-two-factor";
import { buttonClass } from "./inline-form";
import { OpenFormButton } from "./open-form-button";
import { RecoveryCodes } from "./recovery-codes";
import type { Forms } from "./security-page";
import { SecurityRow } from "./security-row";
import { unsureText, type Asked } from "./two-factor-doubt";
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
  const { data: status, dataUpdatedAt, isError, isFetchedAfterMount, isFetching, refetch } = useTwoFactor();
  const { triggerRef, headingRef, close, focusHeading } = useFormFocus(forms);
  const confirm = useConfirmTwoFactor(onCodes);
  const [codesMissed, setCodesMissed] = useState(false);
  const open = forms.open === "two-factor";

  // The last thing asked without an answer. `readAt`: of the data of that moment, so that any later reading ends the doubt.
  const [lost, setLost] = useState<{ asked: Asked; readAt: number; isKnown: boolean }>();
  const doubt = lost && !lost.isKnown && lost.readAt === dataUpdatedAt ? lost.asked : undefined;
  const [checking, setChecking] = useState(false);
  const missesCodes = Boolean(status?.enabled) && (codesMissed || lost?.asked === "on");

  // Only what was read now says how it is: a failed reading still gives the old data. Undefined when nobody knows.
  const isOnNow = async (asked: Asked) => {
    const read = await readSoon(() => refetch()).catch(() => undefined);
    const now = read?.isSuccess ? read.data.enabled : undefined;
    setLost({ asked, readAt: read?.dataUpdatedAt ?? dataUpdatedAt, isKnown: now !== undefined });
    return now;
  };
  const finish = (missed = false) => {
    flushSync(() => {
      confirm.reset();
      onCodes(null);
      setCodesMissed(missed);
      setLost(undefined);
      forms.show(null);
    });
    focusHeading();
  };

  const cancel = () => {
    close();
    if (doubt) void isOnNow(doubt);
  };

  // The page is also read when the person comes back to it, from the authenticator app for instance: then the form that is
  // open would be the one of the other state.
  // Only when it changed under the form: one opened after the doubt was answered is for something else, and has what was typed.
  const isOn = status?.enabled;
  const [openedOn, setOpenedOn] = useState<boolean>();
  if (!open && openedOn !== undefined) setOpenedOn(undefined);
  if (open && openedOn === undefined && isOn !== undefined) setOpenedOn(isOn);
  const hasChanged = open && openedOn !== undefined && isOn !== openedOn;
  const isDoneMeanwhile = hasChanged && !codes && lost !== undefined && isOn === (lost.asked === "on");
  const endOpen = useEffectEvent(() => {
    if (lost) finish(lost.asked === "on");
  });
  useEffect(() => {
    if (!isDoneMeanwhile) return;
    const timer = setTimeout(endOpen);
    return () => clearTimeout(timer);
  }, [isDoneMeanwhile]);

  const failure = (
    <ErrorState
      description="Não foi possível carregar a verificação em duas etapas."
      retrying={isFetching}
      onRetry={() => {
        void refetch();
        headingRef.current?.focus();
      }}
    />
  );

  function content() {
    if (codes) return <RecoveryCodes codes={codes} onDone={() => finish()} />;
    if (!status) return isFetching ? <TwoFactorSkeleton /> : failure;
    if (open && status.enabled) return <TwoFactorDisable isOnNow={isOnNow} onOff={() => finish()} onCancel={cancel} />;
    if (open) {
      return (
        <TwoFactorSetup
          forms={forms}
          confirm={confirm}
          isOnNow={isOnNow}
          // After a doubt, it may be the one of this page, whose codes nobody saw.
          onAlreadyOn={() => finish(lost?.asked === "on")}
          onCodesMissed={() => finish(true)}
          onCancel={cancel}
        />
      );
    }
    if (doubt) {
      return (
        <>
          <Alert role="status">
            <TriangleAlert aria-hidden />
            <AlertDescription>{unsureText[doubt]}</AlertDescription>
          </Alert>
          <Button
            variant="outline"
            className={`${buttonClass} md:self-start`}
            aria-disabled={checking}
            onClick={async () => {
              if (checking) return;
              setChecking(true);
              const now = await isOnNow(doubt);
              setChecking(false);
              if (now !== undefined) focusHeading();
            }}
          >
            {checking ? "Conferindo…" : "Conferir de novo"}
          </Button>
        </>
      );
    }
    return (
      <>
        {/* What was read before does not say how it is now. */}
        {isError ? failure : <Status status={status} />}
        {missesCodes && (
          <Alert role="status">
            <TriangleAlert aria-hidden />
            <AlertDescription>
              Não apague o Imobflix do aplicativo autenticador: você precisa dele para entrar. A verificação está ativada, mas
              os códigos de recuperação não apareceram aqui. Se você não os guardou, espere o aplicativo mostrar um código
              novo, desative a verificação e ative de novo: outros códigos vão aparecer.
            </AlertDescription>
          </Alert>
        )}
        {!isError && (
          <OpenFormButton ref={triggerRef} forms={forms} form="two-factor">
            {status.enabled ? "Desativar" : "Ativar"}
          </OpenFormButton>
        )}
      </>
    );
  }

  return (
    <SecurityRow
      ref={headingRef}
      title="Verificação em duas etapas"
      summary={status && (isFetchedAfterMount || !isFetching) ? <ClosedStatus status={status} /> : "Carregando…"}
      isHeld={open || codes !== null || doubt !== undefined || missesCodes || isError}
    >
      {content()}
    </SecurityRow>
  );
}

function ClosedStatus({ status: { enabled, recovery_codes_left: left } }: { status: TwoFactor }) {
  if (!enabled) return "Desativada";
  return (
    <>
      Ativada
      {left <= 3 && (
        <>
          {" · "}
          <span className="text-warning">
            <TriangleAlert className="mr-1 inline size-4 align-text-bottom" aria-hidden />
            {left > 0 ? "Restam poucos códigos" : "Nenhum código de recuperação"}
          </span>
        </>
      )}
    </>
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
          <span>
            <FewCodes left={left} />
          </span>
        </p>
      )}
    </div>
  );
}

// Turning it off also takes a code: of the app, or one of these.
function FewCodes({ left }: { left: number }) {
  if (left > 1) return "Restam poucos códigos. Para gerar outros, desative e ative de novo.";
  const withApp = "Se ainda tem o aplicativo, desative e ative de novo para gerar outros.";
  if (left === 1) {
    return `${withApp} Se perdeu o celular, use este último código agora para desativar: sem ele, não dá para desativar nem entrar de novo.`;
  }
  return (
    <>
      {withApp} Se não tem, não saia desta conta e <SupportContact inSentence />
    </>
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
