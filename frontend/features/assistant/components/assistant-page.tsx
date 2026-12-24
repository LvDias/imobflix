"use client";

import { notFound } from "next/navigation";
import { useCallback, useRef, useState } from "react";
import { TriangleAlert } from "lucide-react";
import { toast } from "sonner";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { useLandingAfterRow } from "@/components/shared/focus-next";
import { FormAlert } from "@/components/shared/form-alert";
import { PageHeader } from "@/components/shared/page-header";
import { SaveFailure } from "@/components/shared/save-failure";
import { SettingsBackLink } from "@/components/shared/settings-back-link";
import { useTabTitle } from "@/components/shared/use-tab-title";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { useCurrentUser } from "@/lib/session";
import { useAssistant, useChooseAssistant, type Assistant } from "../api/use-assistant";
import { assistantTextVersion } from "../text-version";
import { AccountText, TextToReload } from "./acceptance-text";

export function AssistantPage() {
  const { data: assistant, isError, isFetching, refetch } = useAssistant();
  if (assistant) {
    if (assistant.status !== "on" && !assistant.can_manage) notFound();
    return <Content assistant={assistant} />;
  }
  if (assistant === null) notFound();
  // Nobody knows yet if this account has the chat, so its name does not appear.
  if (isError) {
    return (
      <div className="max-w-2xl space-y-6">
        <PageHeader title="Algo deu errado" before={<SettingsBackLink />} />
        <ErrorState
          description="Verifique sua conexão e tente de novo."
          retrying={isFetching}
          onRetry={() => void refetch()}
        />
      </div>
    );
  }
  return (
    <Delayed>
      <div aria-busy="true" className="max-w-2xl space-y-6">
        <span className="sr-only">Carregando…</span>
        <Skeleton className="h-16 w-full" />
        <Skeleton className="h-96 w-full" />
      </div>
    </Delayed>
  );
}

function Content({ assistant }: { assistant: Assistant }) {
  useTabTitle("Ajuda com IA");
  const textRef = useRef<HTMLHeadingElement>(null);
  const turnedOnRef = useRef(false);
  const landing = useCallback((heading: HTMLElement | null) => {
    if (!heading || !turnedOnRef.current || document.activeElement !== document.body) return;
    turnedOnRef.current = false;
    heading.focus();
  }, []);
  const isOn = assistant.status === "on";
  const outdated = assistant.text_version !== assistantTextVersion;
  return (
    <div className="max-w-2xl space-y-6">
      <PageHeader
        title="Ajuda com IA"
        description="Tire dúvidas sobre o Imobflix e sobre os dados da sua conta."
        before={<SettingsBackLink />}
      />
      {assistant.status === "new_text" && !outdated && (
        <Alert role={undefined}>
          <TriangleAlert className="text-warning!" aria-hidden />
          <AlertDescription className="text-foreground">
            O texto mudou. Leia e aceite para continuar usando.
          </AlertDescription>
        </Alert>
      )}
      <Card className="gap-4 p-4">
        <h2 ref={textRef} tabIndex={-1} className="text-base font-semibold">
          O que você precisa saber
        </h2>
        {outdated ? (
          <div ref={focusOnMount} tabIndex={-1}>
            <FormAlert>
              <TextToReload />
            </FormAlert>
          </div>
        ) : (
          <>
            <AccountText />
            {!isOn && <TurnOn turnedOnRef={turnedOnRef} />}
            <p className="text-sm text-muted-foreground">Versão {assistantTextVersion}</p>
          </>
        )}
      </Card>
      {isOn && (
        <Card className="gap-3 p-4">
          <h2 ref={landing} tabIndex={-1} className="text-base font-semibold">
            Situação
          </h2>
          <p className="text-sm">Ligada.</p>
          {assistant.can_manage && <TurnOff textRef={textRef} />}
        </Card>
      )}
    </div>
  );
}

// The form leaves the screen as soon as the chat is on: who moves the focus is the heading that arrives.
function TurnOn({ turnedOnRef }: { turnedOnRef: React.RefObject<boolean> }) {
  const { data: user } = useCurrentUser();
  const choose = useChooseAssistant();
  const boxRef = useRef<HTMLButtonElement>(null);
  const [ticked, setTicked] = useState(false);
  const [missing, setMissing] = useState(false);
  const account = user?.workspaces?.find(({ id }) => id === user.workspace?.id);

  const save = async (event: React.FormEvent) => {
    event.preventDefault();
    if (choose.isPending) return;
    if (!ticked) {
      setMissing(true);
      boxRef.current?.focus();
      return;
    }
    // Stays after a failure: the answer may be lost and the chat on, which a later read tells.
    turnedOnRef.current = true;
    try {
      await choose.mutateAsync(true);
    } catch {
      return;
    }
    toast.success("Ajuda com IA ligada.");
  };

  if (!account) return null;
  return (
    <form noValidate method="post" onSubmit={(event) => void save(event)} className="space-y-4 border-t pt-4">
      {choose.error && <SaveFailure key={choose.submittedAt} error={choose.error} />}
      <CheckboxRow
        ref={boxRef}
        label={`Li e aceito, em nome da conta ${account.name}.`}
        checked={ticked}
        onCheckedChange={(checked) => {
          setTicked(checked === true);
          setMissing(false);
        }}
        error={missing ? "Marque para ligar a Ajuda com IA." : undefined}
      />
      <Button type="submit" className="h-11 w-full md:h-9 md:w-auto" aria-disabled={choose.isPending}>
        {choose.isPending ? "Ligando…" : "Ligar para a conta"}
      </Button>
    </form>
  );
}

function TurnOff({ textRef }: { textRef: React.RefObject<HTMLHeadingElement | null> }) {
  const { isPending, mutateAsync } = useChooseAssistant();
  const rowRef = useRef<HTMLDivElement>(null);
  useLandingAfterRow(rowRef, textRef);
  const turnOff = async () => {
    try {
      await mutateAsync(false);
    } catch (failure) {
      if (failure instanceof Error) toast.error(failureText(failure));
      return;
    }
    toast.success("Ajuda com IA desligada.");
  };
  return (
    <div ref={rowRef}>
      <ConfirmDialog
        trigger={
          <Button
            variant="outline"
            className="h-11 w-full aria-disabled:opacity-50 md:h-9 md:w-auto"
            aria-disabled={isPending}
            onClick={(event) => {
              if (isPending) event.preventDefault();
            }}
          >
            {isPending ? "Desligando…" : "Desligar"}
          </Button>
        }
        title="Desligar a Ajuda com IA?"
        description="Ela fecha para todas as pessoas da conta. Desligar impede novos envios a partir da próxima mensagem. Não apaga o que já foi enviado nem as conversas guardadas. Cada pessoa ainda pode apagar as suas e ler as que continuam disponíveis."
        cancelLabel="Voltar"
        confirmLabel="Desligar"
        onConfirm={() => void turnOff()}
        headingRef={textRef}
      />
    </div>
  );
}
