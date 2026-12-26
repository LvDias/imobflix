"use client";

import { notFound } from "next/navigation";
import { useCallback, useContext, useRef, useState } from "react";
import { TriangleAlert } from "lucide-react";
import { toast } from "sonner";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { formatDateTime } from "@/components/shared/date-time";
import { Delayed } from "@/components/shared/delayed";
import { ErrorState } from "@/components/shared/error-state";
import { failureText, focusOnMount, maybeDone } from "@/components/shared/failure-text";
import { isFocusAround, useLandingAfterRow } from "@/components/shared/focus-next";
import { Fold } from "@/components/shared/fold";
import { FormAlert } from "@/components/shared/form-alert";
import { PageHeader } from "@/components/shared/page-header";
import { SaveFailure } from "@/components/shared/save-failure";
import { SettingsBackLink } from "@/components/shared/settings-back-link";
import { saidDoubt } from "@/components/shared/lasting-notice";
import { answered } from "@/components/shared/lost-write";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { useCurrentUser } from "@/lib/session";
import {
  choosesPersonalBooks,
  useAssistant,
  useChooseAssistant,
  useChoosePersonalBooks,
  type Assistant,
} from "../api/use-assistant";
import { assistantTextVersion } from "../text-version";
import { AccountText, TextToReload } from "./acceptance-text";
import { OpenerContext } from "./assistant-entry";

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
  const textRef = useRef<HTMLHeadingElement>(null);
  const turnedOnRef = useRef(false);
  const landing = useCallback((heading: HTMLElement | null) => {
    if (!turnedOnRef.current || !isFocusAround(heading)) return;
    turnedOnRef.current = false;
    heading?.focus();
  }, []);
  const isOn = assistant.status === "on";
  const outdated = assistant.text_version !== assistantTextVersion;
  const [isReading, setReading] = useState(false);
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
      {isOn && (
        <Card className="gap-3 p-4">
          <h2 ref={landing} tabIndex={-1} className="text-base font-semibold">
            Situação
          </h2>
          <p className="text-sm">{sinceText(assistant)}</p>
          {assistant.can_manage && <TurnOff textRef={textRef} />}
        </Card>
      )}
      {isOn && assistant.accepted && !outdated ? (
        <Fold
          title="O que você precisa saber"
          summary={acceptedText(assistant)}
          isOpen={isReading}
          onToggle={() => setReading(!isReading)}
        >
          <AccountText />
        </Fold>
      ) : (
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
      )}
      {choosesPersonalBooks(assistant) && <PersonalBooks enabled={Boolean(assistant.personal_books?.enabled)} />}
      {!isOn && assistant.has_conversations && <OwnConversations textRef={textRef} />}
    </div>
  );
}

function sinceText({ enabled_at, enabled_by_name }: Assistant) {
  if (!enabled_at) return "Ligada.";
  return `Ligada em ${formatDateTime(enabled_at)}${enabled_by_name ? ` por ${enabled_by_name}` : ""}.`;
}

// Turning it on is what accepts the text for the account. Only who manages it is told when.
function acceptedText({ enabled_at }: Assistant) {
  const when = enabled_at ? `Aceito para a conta em ${formatDateTime(enabled_at)}` : "Aceito para a conta pelo titular";
  return `${when} · Versão ${assistantTextVersion}`;
}

function PersonalBooks({ enabled }: { enabled: boolean }) {
  const { isPending, mutateAsync, variables } = useChoosePersonalBooks();
  const save = async (isOn: boolean) => {
    const key = "assistant-books";
    try {
      await answered(key, mutateAsync(isOn));
    } catch (failure) {
      const what = `a Ajuda com IA ${isOn ? "passou a ler" : "deixou de ler"} o seu financeiro pessoal`;
      if (saidDoubt(failure, key, what, "confira em Ajuda com IA antes de repetir")) return;
      if (failure instanceof Error) toast.error(failureText(failure));
    }
  };
  return (
    <Card className="gap-3 p-4">
      <h2 className="text-base font-semibold">Seu financeiro pessoal</h2>
      <CheckboxRow
        label="Deixar a Ajuda com IA ler o meu financeiro pessoal"
        hint="Vale só para você. O que ela ler do seu financeiro pessoal vai para a Anthropic."
        checked={isPending ? variables : enabled}
        aria-disabled={isPending}
        onCheckedChange={(checked) => {
          if (!isPending) void save(checked === true);
        }}
      />
      <p className="text-sm text-muted-foreground">
        Ao desligar, as conversas que usaram esse livro ficam só para leitura.
      </p>
    </Card>
  );
}

function OwnConversations({ textRef }: { textRef: React.RefObject<HTMLHeadingElement | null> }) {
  const opener = useContext(OpenerContext);
  const rowRef = useRef<HTMLDivElement>(null);
  useLandingAfterRow(rowRef, textRef);
  return (
    <div ref={rowRef}>
      <Button
        variant="outline"
        className="h-11 w-full md:h-9 md:w-auto"
        aria-haspopup="dialog"
        onClick={(event) => opener?.openFrom(event.currentTarget)}
      >
        Ver as minhas conversas
      </Button>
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
      {choose.error && (
        <SaveFailure
          key={choose.submittedAt}
          error={choose.error}
          unconfirmed={maybeDone(choose.error, "a Ajuda com IA foi ligada", "toque de novo em Ligar para a conta")}
        />
      )}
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
    const key = "assistant-off";
    try {
      await answered(key, mutateAsync(false));
    } catch (failure) {
      if (saidDoubt(failure, key, "a Ajuda com IA foi desligada", "confira em Ajuda com IA antes de repetir")) return;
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
