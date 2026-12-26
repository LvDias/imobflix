"use client";

import Link from "next/link";
import { useEffect, useLayoutEffect, useRef } from "react";
import { ArrowLeft, Info, Trash2 } from "lucide-react";
import { toast } from "sonner";
import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { formatDateTime } from "@/components/shared/date-time";
import { Delayed } from "@/components/shared/delayed";
import { failureText, focusOnMount } from "@/components/shared/failure-text";
import { isFocusAround, useAfterRedraw, useKeptFocus } from "@/components/shared/focus-next";
import { FormAlert } from "@/components/shared/form-alert";
import { saidDoubt } from "@/components/shared/lasting-notice";
import { answered } from "@/components/shared/lost-write";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import type { Assistant } from "../api/use-assistant";
import { useConversation, useConversations, useEraseConversation, type Conversation } from "../api/use-conversations";
import { settingsPath } from "../settings-path";
import { joinTurns, Messages } from "./messages";

type HeadingRef = React.RefObject<HTMLHeadingElement | null>;

const nameOf = ({ created_at }: Conversation) =>
  created_at ? `Conversa de ${formatDateTime(created_at)}` : "Conversa indisponível";

export const closedTexts = {
  anonymized: "Os dados de um cliente citado aqui foram apagados. Você pode ler ou apagar esta conversa, mas não continuar.",
  personal_book:
    "Esta conversa usou o seu financeiro pessoal, que está desligado na Ajuda com IA. Você pode ler ou apagar, mas não continuar.",
};

export function BackButton({ onClick }: { onClick: () => void }) {
  return (
    <button
      type="button"
      className="inline-flex min-h-11 items-center gap-1 rounded-md text-sm text-primary underline"
      onClick={onClick}
    >
      <ArrowLeft className="size-4" aria-hidden />
      Voltar
    </button>
  );
}

export function Notice({ children }: { children: React.ReactNode }) {
  return (
    <Alert role={undefined}>
      <Info aria-hidden />
      <AlertDescription className="text-foreground">{children}</AlertDescription>
    </Alert>
  );
}

type NoticeProps = { assistant: Assistant; onSamePage: () => void; onReadText: () => void };
// Without it nothing says whether the chat is on: the page of the new terms cannot ask.
type ReadingProps = { notice?: NoticeProps };

export function ReadOnlyNotice({ assistant: { status, accepted, can_manage }, onSamePage, onReadText }: NoticeProps) {
  if (status === "on") {
    if (accepted) return null;
    return (
      <Notice>
        <p>
          Para perguntar, leia antes as informações da Ajuda com IA. Você já pode ler e apagar as suas conversas.
        </p>
        <Button type="button" variant="outline" className="mt-2 h-11 md:h-9" onClick={onReadText}>
          Ler as informações
        </Button>
      </Notice>
    );
  }
  if (status === "off") {
    return (
      <Notice>A Ajuda com IA está desligada nesta conta. Você ainda pode ler e apagar as suas conversas.</Notice>
    );
  }
  return (
    <Notice>
      <p>
        A Ajuda com IA está parada até {can_manage ? "você" : "o titular"} aceitar o texto novo. Você ainda pode ler e
        apagar as suas conversas.
      </p>
      {can_manage && (
        <Link href={settingsPath} onClick={onSamePage} className="inline-flex min-h-11 items-center text-primary underline">
          Ler e aceitar
        </Link>
      )}
    </Notice>
  );
}

export function Failure({
  children,
  retrying,
  onRetry,
  buttonRef,
}: {
  children: string;
  retrying: boolean;
  onRetry: () => void;
  buttonRef?: React.Ref<HTMLButtonElement>;
}) {
  return (
    <FormAlert>
      <p>{children}</p>
      <Button
        ref={buttonRef}
        type="button"
        variant="outline"
        className="mt-2 h-11 text-foreground aria-disabled:opacity-50 md:h-9"
        aria-disabled={retrying}
        onClick={retrying ? undefined : onRetry}
      >
        {retrying ? "Tentando…" : "Tentar novamente"}
      </Button>
    </FormAlert>
  );
}

type ListProps = ReadingProps & {
  // The conversation in use in the chat.
  currentId?: string | null;
  onOpen: (id: string) => void;
  onErased?: (id: string) => void;
  onNew?: () => void;
};

export function ConversationList({ currentId, onOpen, onErased, onNew, notice }: ListProps) {
  const canAsk = notice?.assistant.status === "on" && notice.assistant.accepted;
  const headingRef = useRef<HTMLHeadingElement>(null);
  const listRef = useRef<HTMLUListElement>(null);
  const afterRedraw = useAfterRedraw();
  const { buttonRef: moreRef, moveOn } = useKeptFocus();
  const { data, isError, isFetching, refetch, ...more } = useConversations();
  useEffect(() => headingRef.current?.focus(), []);
  const loadMore = async () => {
    const shown = data?.length ?? 0;
    const { isError: failed } = await more.fetchNextPage();
    if (failed) return;
    afterRedraw(() => {
      const row = listRef.current?.children[shown];
      if (row instanceof HTMLElement) moveOn(row);
    });
  };
  return (
    <div className="space-y-4">
      <div className="space-y-1">
        <h3 ref={headingRef} tabIndex={-1} className="text-base font-semibold">
          Suas conversas
        </h3>
        <p className="text-sm text-muted-foreground">
          As conversas ficam guardadas até você apagar. Ninguém mais da conta lê as suas conversas.
        </p>
      </div>
      {notice && <ReadOnlyNotice {...notice} />}
      {data ? (
        <>
          {data.length === 0 && (
            <p className="py-6 text-center text-sm">
              {canAsk ? "Nenhuma conversa ainda" : "Nenhuma conversa guardada"}
            </p>
          )}
          {data.length === 0 && canAsk && onNew && (
            <Button type="button" variant="outline" className="h-11 w-full" onClick={onNew}>
              Nova conversa
            </Button>
          )}
          <ul ref={listRef} className="divide-y empty:hidden">
            {data.map((conversation) => (
              <Row
                key={conversation.id}
                conversation={conversation}
                isCurrent={conversation.id === currentId}
                headingRef={headingRef}
                onOpen={onOpen}
                onErased={onErased}
              />
            ))}
          </ul>
          {more.isFetchNextPageError && !more.isFetchingNextPage && (
            <Failure buttonRef={moreRef} retrying={false} onRetry={() => void loadMore()}>
              Não foi possível carregar mais.
            </Failure>
          )}
          {more.hasNextPage && (more.isFetchingNextPage || !more.isFetchNextPageError) && (
            <Button
              ref={moreRef}
              variant="outline"
              className="h-11 w-full aria-disabled:opacity-50"
              aria-disabled={more.isFetchingNextPage}
              onClick={more.isFetchingNextPage ? undefined : () => void loadMore()}
            >
              {more.isFetchingNextPage ? "Carregando…" : "Carregar mais"}
            </Button>
          )}
        </>
      ) : isError ? (
        <Failure
          retrying={isFetching}
          onRetry={() => {
            void refetch();
            headingRef.current?.focus();
          }}
        >
          Não foi possível carregar as conversas.
        </Failure>
      ) : (
        <Loading>Carregando as conversas…</Loading>
      )}
    </div>
  );
}

export function Loading({ children }: { children: string }) {
  return (
    <Delayed>
      <div aria-busy="true" className="space-y-3">
        <span className="sr-only">{children}</span>
        {Array.from({ length: 5 }, (_, index) => (
          <Skeleton key={index} className="h-12 w-full" />
        ))}
      </div>
    </Delayed>
  );
}

// The sheet takes the focus of a row that leaves, so it moves on from there.
function landOnHeading(row: HTMLElement | null, { current: heading }: HeadingRef) {
  if (!row?.isConnected && heading && isFocusAround(heading)) heading.focus();
}

function Row({
  conversation,
  isCurrent,
  headingRef,
  onOpen,
  onErased,
}: {
  conversation: Conversation;
  isCurrent: boolean;
  headingRef: HeadingRef;
  onOpen: (id: string) => void;
  onErased?: (id: string) => void;
}) {
  const rowRef = useRef<HTMLLIElement>(null);
  const { isPending, mutateAsync } = useEraseConversation();
  useLayoutEffect(() => {
    const row = rowRef.current;
    return () => {
      setTimeout(landOnHeading, 0, row, headingRef);
    };
  }, [headingRef]);
  const { id, status } = conversation;
  const name = nameOf(conversation);
  const erase = async () => {
    const key = `erase-${id}`;
    try {
      await answered(key, mutateAsync(id));
      onErased?.(id);
      toast.success("Conversa apagada.");
    } catch (failure) {
      const what = `a ${name.replace("Conversa", "conversa")} foi apagada`;
      // Repeating is safe: an erased one counts as done.
      if (saidDoubt(failure, key, what, "confira em Ajuda com IA: se ela ainda estiver lá, apague de novo")) return;
      if (failure instanceof Error) toast.error(failureText(failure));
    }
  };
  return (
    <li ref={rowRef} tabIndex={-1} className="flex min-h-12 items-center gap-2">
      {status === "unavailable" ? (
        <span className="flex-1 text-sm text-muted-foreground">{name}</span>
      ) : (
        <button
          type="button"
          className="flex min-h-12 flex-1 flex-wrap items-center gap-x-2 rounded-md text-left text-sm hover:bg-accent"
          onClick={() => onOpen(id)}
        >
          <span className="underline">{name}</span>{" "}
          {isCurrent && <span className="text-muted-foreground">Atual</span>}{" "}
          {status === "read_only" && <span className="text-muted-foreground">Só leitura</span>}
        </button>
      )}
      <ConfirmDialog
        trigger={
          <Button
            variant="ghost"
            className="size-11 aria-disabled:opacity-50"
            aria-label={`${isPending ? "Apagando" : "Apagar"} ${name.replace("Conversa", "conversa")}`}
            aria-disabled={isPending}
            onClick={(event) => {
              if (isPending) event.preventDefault();
            }}
          >
            <Trash2 aria-hidden />
          </Button>
        }
        title="Apagar esta conversa?"
        description="As mensagens e os arquivos são apagados de vez. Uma cópia fica nos backups até o backup ser apagado, e a da Anthropic segue o prazo dela."
        cancelLabel="Voltar"
        confirmLabel="Apagar conversa"
        onConfirm={() => void erase()}
        headingRef={headingRef}
      />
    </li>
  );
}

export function ConversationView({ id, notice }: ReadingProps & { id: string }) {
  const { data: conversation, isError, isFetching, refetch } = useConversation(id);
  if (conversation === undefined) {
    if (!isError) return <Loading>Carregando a conversa…</Loading>;
    return (
      <Failure retrying={isFetching} onRetry={() => void refetch()}>
        Não foi possível carregar a conversa.
      </Failure>
    );
  }
  if (!conversation || conversation.status === "unavailable") {
    return (
      <p ref={focusOnMount} tabIndex={-1} role="alert" className="text-sm">
        Esta conversa não está mais disponível.
      </p>
    );
  }
  const { messages, read_only_reason } = conversation;
  return (
    <div className="space-y-4">
      <h3 ref={focusOnMount} tabIndex={-1} className="text-base font-semibold">
        {nameOf(conversation)}
      </h3>
      <Messages turns={joinTurns(messages, [])} onSamePage={notice?.onSamePage} />
      {read_only_reason ? (
        <Notice>{closedTexts[read_only_reason]}</Notice>
      ) : (
        notice && <ReadOnlyNotice {...notice} />
      )}
      <p className="text-xs text-muted-foreground">A IA pode errar. Confira antes de usar.</p>
    </div>
  );
}
