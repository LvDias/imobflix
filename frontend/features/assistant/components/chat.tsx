"use client";

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { ArrowDown, ArrowUp, LoaderCircle, Sparkles, Square } from "lucide-react";
import { EmptyState } from "@/components/shared/empty-state";
import { FormAlert } from "@/components/shared/form-alert";
import { FormField } from "@/components/shared/form-field";
import { TermsChanged, TermsRefusal } from "@/components/shared/terms-watch";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/textarea";
import { useCurrentUser } from "@/lib/session";
import { useMediaQuery } from "@/lib/use-media-query";
import type { Assistant } from "../api/use-assistant";
import { useConversation } from "../api/use-conversations";
import { progressText, type ChatState } from "../use-chat";
import { closedTexts, Failure, Loading, Notice, ReadOnlyNotice } from "./conversations";
import { joinTurns, Messages } from "./messages";

const longest = 4_000;
const mistakesText = "A IA pode errar. Confira antes de usar.";
const scrollToEnd = (...areas: (HTMLElement | null)[]) => {
  for (const area of areas) if (area) area.scrollTop = area.scrollHeight;
};
const isAtEnd = ({ scrollHeight, scrollTop, clientHeight }: HTMLElement) => scrollHeight - scrollTop - clientHeight < 40;

export function ChatView({
  chat,
  assistant,
  height,
  isLow,
  onSamePage,
  onNew,
}: {
  chat: ChatState;
  assistant: Assistant;
  // Of what the keyboard leaves visible.
  height: number;
  isLow: boolean;
  onSamePage: () => void;
  onNew: () => void;
}) {
  const { conversationId, turns, isAnswering, failure } = chat;
  const { data: conversation, isError, isFetching, refetch } = useConversation(conversationId);
  const { data: user } = useCurrentUser();
  const listRef = useRef<HTMLDivElement>(null);
  const pageRef = useRef<HTMLDivElement>(null);
  const fieldRef = useRef<HTMLTextAreaElement>(null);
  const follows = useRef(true);
  // Where who is reading further up was, for when the area that scrolls changes.
  const place = useRef({ top: 0, height: 1, width: 0 });
  const keepPlace = (list: HTMLElement, area: HTMLElement) => {
    place.current = { top: area.scrollTop, height: list.scrollHeight, width: list.clientWidth };
  };
  const [isAway, setIsAway] = useState(false);
  const isLost = conversation === null || conversation?.status === "unavailable";
  const shown = isLost ? [] : joinTurns(conversation?.messages ?? [], turns);
  const last = shown[shown.length - 1];
  const arrived = typeof last?.answer === "string" ? last.answer : last?.answer?.text;

  // On a low screen the page of the sheet scrolls, and not only the messages. What changes size with it has
  // `transition-none`: with reduced motion any change would come a frame late, after the scroll.
  const toEnd = () => {
    follows.current = true;
    setIsAway(false);
    scrollToEnd(listRef.current, pageRef.current);
  };
  useLayoutEffect(() => {
    const list = listRef.current;
    const area = isLow ? pageRef.current : list;
    if (follows.current || !list || !area) return;
    const { top, height, width } = place.current;
    const hasTurned = list.clientWidth !== width;
    // The keyboard opened: the field is now at the end of the page that scrolls.
    if (isLow && !hasTurned && document.activeElement === fieldRef.current) follows.current = true;
    else area.scrollTop = hasTurned ? (top * list.scrollHeight) / height : top;
  }, [isLow]);
  useLayoutEffect(() => {
    const list = listRef.current;
    const area = isLow ? pageRef.current : list;
    if (follows.current) scrollToEnd(list, pageRef.current);
    // The conversation grows without a scroll of who is reading further up.
    else if (list && area) keepPlace(list, area);
  }, [arrived, shown.length, isAnswering, failure, height, isLow]);
  useEffect(() => {
    // What is around the list may take its new size only after the effect above.
    const observer = new ResizeObserver(() => {
      if (follows.current) scrollToEnd(listRef.current, pageRef.current);
    });
    observer.observe(listRef.current!);
    return () => observer.disconnect();
  }, []);
  const onScroll = (event: React.UIEvent<HTMLElement>) => {
    const list = listRef.current;
    const area = isLow ? pageRef.current : list;
    if (!list || !area || event.target !== area) return;
    keepPlace(list, area);
    follows.current = isAtEnd(area);
    setIsAway(!follows.current);
  };

  const closed = isLost
    ? "Esta conversa não está mais disponível."
    : conversation?.read_only_reason
      ? closedTexts[conversation.read_only_reason]
      : failure?.kind === "closed" || failure?.kind === "too_long"
        ? failure.text
        : undefined;
  const canAsk = assistant.status === "on" && assistant.accepted;
  const asksForNew = canAsk && failure?.kind !== "closed";
  const isEmpty = shown.length === 0 && !conversationId;
  const send = (question: string) => {
    toEnd();
    chat.send(question);
  };
  return (
    <div ref={pageRef} onScroll={onScroll} className={`flex min-h-0 flex-1 flex-col group-data-low/chat:overflow-y-auto ${isAway ? "scroll-pb-27" : "scroll-pb-18"}`}>
      <div
        ref={listRef}
        onScroll={onScroll}
        role="region"
        aria-label="Conversa"
        tabIndex={0}
        className="min-h-0 flex-1 space-y-4 overflow-y-auto transition-none px-4 pt-1 pb-4 group-data-low/chat:flex-none group-data-low/chat:overflow-visible focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-ring"
      >
        {isEmpty ? (
          <EmptyState
            icon={Sparkles}
            title="Como posso ajudar?"
            description={`Pergunte sobre o Imobflix ou sobre os seus ${
              user?.workspace?.permissions.includes("finance:access") ? "clientes, negócios e finanças" : "clientes e negócios"
            }. Por exemplo: “Quais follow-ups vencem hoje?”`}
          />
        ) : (
          <Messages turns={shown} onSamePage={onSamePage}>
            {isAnswering && arrived === undefined && (
              <li aria-hidden data-not-copied className="flex items-center gap-2 text-muted-foreground">
                <LoaderCircle className="size-4 animate-spin motion-reduce:animate-none" />
                {progressText(chat.subject)}
              </li>
            )}
          </Messages>
        )}
        {conversationId && conversation === undefined && shown.length === 0 && !isError && (
          <Loading>Carregando a conversa…</Loading>
        )}
        {isError && conversation === undefined && !isAnswering && (
          <Failure retrying={isFetching} onRetry={() => void refetch()}>
            Não foi possível carregar a conversa.
          </Failure>
        )}
        {failure?.kind === "terms" && <TermsRefusal isQuestion />}
        {failure && !closed && canAsk && failure.kind !== "terms" && (
          <FormAlert>
            <p>{failure.text}</p>
            {failure.kind === "retry" && (
              <Button
                type="button"
                variant="outline"
                className="mt-2 h-11 text-foreground md:h-9"
                onClick={() => {
                  send(failure.question);
                  fieldRef.current?.focus();
                }}
              >
                Tentar novamente
              </Button>
            )}
          </FormAlert>
        )}
      </div>
      <p role="status" data-not-copied className="sr-only whitespace-pre-wrap">
        {isLost ? "" : chat.said}
      </p>
      {isAway && (
        <Button
          type="button"
          variant="outline"
          // On a low screen it stays over the fixed bar of "Enviar".
          className={`mx-auto mb-2 h-11 group-data-low/chat:sticky group-data-low/chat:z-10 md:h-9 dark:bg-background ${
            closed || !canAsk ? "group-data-low/chat:bottom-2" : "group-data-low/chat:bottom-16"
          }`}
          onClick={() => {
            toEnd();
            // This button goes away.
            listRef.current?.focus({ preventScroll: true });
          }}
        >
          <ArrowDown aria-hidden />
          Ir para o fim
        </Button>
      )}
      {closed || !canAsk ? (
        <div data-dirty={chat.draft ? true : undefined} className="space-y-3 border-t px-4 py-4">
          <ClosedNotice key={closed}>
            {closed ? <Notice>{closed}</Notice> : <ReadOnlyNotice assistant={assistant} onSamePage={onSamePage} onReadText={onNew} />}
          </ClosedNotice>
          {chat.draft && (
            <FormField label="Sua pergunta">
              {(control) => <Textarea {...control} readOnly value={chat.draft} className="max-h-40" />}
            </FormField>
          )}
          {closed && asksForNew && (
            <Button type="button" variant="outline" className="h-11 w-full" onClick={onNew}>
              Nova conversa
            </Button>
          )}
          <p className="text-xs text-muted-foreground">{mistakesText}</p>
        </div>
      ) : (
        <Composer chat={chat} fieldRef={fieldRef} onSend={send} />
      )}
    </div>
  );
}

// The field that had the focus gave its place to this.
function ClosedNotice({ children }: { children: React.ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => ref.current?.focus(), []);
  return (
    <div ref={ref} tabIndex={-1} role="alert">
      {children}
    </div>
  );
}

function Composer({
  chat,
  fieldRef,
  onSend,
}: {
  chat: ChatState;
  fieldRef: React.RefObject<HTMLTextAreaElement | null>;
  onSend: (question: string) => void;
}) {
  const { draft, isAnswering } = chat;
  const isPhone = useMediaQuery("(pointer: coarse)");
  const [error, setError] = useState<string>();
  const question = draft.trim();
  useEffect(() => fieldRef.current?.focus(), [fieldRef]);
  const submit = () => {
    if (isAnswering) return;
    const problem = !question
      ? "Escreva a sua pergunta."
      : [...question].length > longest
        ? "Use no máximo 4.000 caracteres."
        : undefined;
    setError(problem);
    if (problem) fieldRef.current?.focus();
    else onSend(question);
  };
  return (
    <form
      noValidate
      method="post"
      data-dirty={question ? true : undefined}
      className="space-y-3 border-t px-4 pt-3 pb-4 group-data-low/chat:contents"
      onSubmit={(event) => {
        event.preventDefault();
        submit();
      }}
    >
      <div className="space-y-3 group-data-low/chat:px-4">
        <TermsChanged dirty={question !== ""} purpose="perguntar" />
        <FormField label="Sua pergunta" error={error}>
          {(control) => (
            <Textarea
              {...control}
              ref={fieldRef}
              value={draft}
              rows={1}
              className="max-h-40 min-h-11"
              onChange={(event) => {
                chat.type(event.target.value);
                setError(undefined);
              }}
              onKeyDown={(event) => {
                if (event.key !== "Enter" || event.shiftKey || isPhone || event.nativeEvent.isComposing) return;
                event.preventDefault();
                submit();
              }}
            />
          )}
        </FormField>
      </div>
      <div className="flex items-center justify-between gap-3 bg-background transition-none group-data-low/chat:sticky group-data-low/chat:bottom-0 group-data-low/chat:border-t group-data-low/chat:px-4 group-data-low/chat:py-2">
        <p className="text-xs text-muted-foreground">{mistakesText}</p>
        {/* One button, so the focus stays in it when it changes. */}
        <Button
          type={isAnswering ? "button" : "submit"}
          variant={isAnswering ? "outline" : "default"}
          className="h-11 shrink-0"
          onClick={(event) => {
            // The second click of a double click does not undo what the first one did.
            if (event.detail > 1) return event.preventDefault();
            if (!isAnswering) return;
            event.preventDefault();
            chat.stop();
          }}
        >
          {isAnswering ? <Square aria-hidden /> : <ArrowUp aria-hidden />}
          {isAnswering ? "Parar" : "Enviar"}
        </Button>
      </div>
    </form>
  );
}
