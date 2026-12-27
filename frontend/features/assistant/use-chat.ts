import { useCallback, useEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { failureText, isTermsOutdated } from "@/components/shared/failure-text";
import { ApiError } from "@/lib/api/client";
import { AccountChangedError } from "@/lib/api/send";
import { ask, type AnswerEvent } from "./api/ask";
import { assistantKey } from "./api/use-assistant";
import { conversationKey, conversationsKey, type Message } from "./api/use-conversations";
import { plainText } from "./components/answer-text";
import { outsideContactText } from "./components/messages";

type Subject = Extract<AnswerEvent, { type: "consulting" }>["subject"];
// `question` is only a text until the server says that it was stored. `answer` is the one of the server when it ends.
export type Turn = { question: string | Message; answer?: string | Message; isInterrupted?: boolean };
export type Failure = {
  // "closed": the person can ask nothing here now. "state": what changed says it better than the error.
  // "arrived": the server has the question, and not its answer yet.
  kind: "retry" | "arrived" | "refused" | "told" | "terms" | "closed" | "too_long" | "state";
  text: string;
  question: string;
};
type Chat = {
  // Grows at each change of conversation, and not when a new one gets its id.
  turn: number;
  conversationId: string | null;
  turns: Turn[];
  draft: string;
  isAnswering: boolean;
  subject?: Subject;
  failure?: Failure;
  // What a screen reader hears.
  said: string;
};

export const noAnswer = "A ajuda com IA não respondeu. Tente de novo em instantes.";
const lost = "A resposta não chegou. Verifique sua conexão e toque em Tentar novamente: isso não conta outra pergunta.";
const cut = "A resposta parou no meio. Tente de novo.";
const empty: Chat = { turn: 0, conversationId: null, turns: [], draft: "", isAnswering: false, said: "" };

const subjects: Record<Subject, string> = {
  contacts: "clientes",
  deals: "negócios",
  follow_ups: "follow-ups",
  finance: "o financeiro",
  charges: "cobranças",
  budgets: "metas",
};
export const progressText = (subject?: Subject) => (subject ? `Consultando ${subjects[subject]}…` : "Pensando…");

function failureOf(code: string | undefined, text: string): Omit<Failure, "question"> {
  if (code === "conversation_too_long") return { kind: "too_long", text };
  if (code === "daily_limit_reached" || code === "monthly_limit_reached") return { kind: "closed", text };
  if (code === "answer_refused") return { kind: "refused", text };
  if (code === "answer_in_progress") return { kind: "arrived", text };
  if (code === "conflict" || code === "not_found") return { kind: "state", text: noAnswer };
  return { kind: "retry", text };
}

// Before the question was stored the error is an ordinary one of the API.
function failureOfRequest(error: unknown): Omit<Failure, "question"> {
  if (isTermsOutdated(error)) return { kind: "terms", text: "" };
  if (!(error instanceof ApiError)) return { kind: "retry", text: error instanceof Error ? lost : noAnswer };
  const { code, message } = error.detail ?? {};
  if (error.status === 429 && code !== "daily_limit_reached" && code !== "monthly_limit_reached") {
    return { kind: "retry", text: noAnswer };
  }
  if (error.status >= 500) return { kind: "retry", text: noAnswer };
  if (error.status === 422 || error.status === 403) return { kind: "told", text: failureText(error) };
  return failureOf(code, message ?? noAnswer);
}

// The question that the server did not store yet is only here.
function withPending({ turns, draft }: Chat) {
  const question = turns[turns.length - 1]?.question;
  return typeof question === "string" ? joinText(question, draft) : draft;
}
const joinText = (question: string, draft: string) => (draft ? `${question}\n\n${draft}` : question);

// The conversation in use. It lives above the sheet: closing it does not stop the answer.
export function useChat() {
  const client = useQueryClient();
  const [chat, setChat] = useState<Chat>(empty);
  const running = useRef<AbortController>(null);
  // Of a question that nobody knows whether it arrived. Asking the same again repeats its id.
  const unsure = useRef<{ id: string; question: string; conversationId: string | null }>(null);
  useEffect(() => () => running.current?.abort(), []);

  const readAgain = useCallback(
    (conversationId: string | null) =>
      Promise.all([
        client.invalidateQueries({ queryKey: assistantKey }),
        client.invalidateQueries({ queryKey: conversationsKey }),
        conversationId && client.invalidateQueries({ queryKey: conversationKey(conversationId) }),
      ]),
    [client],
  );

  const send = async (question: string) => {
    if (running.current) return;
    const controller = new AbortController();
    running.current = controller;
    const isLive = () => running.current === controller;
    let conversationId = chat.conversationId;
    let isStarted = false;
    const before = unsure.current;
    const isSame = before?.question === question && before.conversationId === conversationId;
    const asked = isSame ? before : { id: crypto.randomUUID(), question, conversationId };
    unsure.current = asked;
    const change = (next: (chat: Chat) => Partial<Chat>) => setChat((now) => ({ ...now, ...next(now) }));
    const changeTurn = (next: (turn: Turn) => Turn, rest: Partial<Chat> = {}) =>
      change(({ turns }) => ({ turns: [...turns.slice(0, -1), next(turns[turns.length - 1])], ...rest }));

    change(({ turns, draft }) => ({
      turns: [...turns, { question }],
      draft: draft.trim() === question ? "" : draft,
      isAnswering: true,
      subject: undefined,
      failure: undefined,
      said: progressText(),
    }));

    let failure: Omit<Failure, "question"> | undefined = { kind: "retry", text: cut };
    try {
      for await (const event of ask(asked.id, question, conversationId, controller.signal)) {
        if (!isLive()) return;
        if (event.type === "started") {
          isStarted = true;
          unsure.current = null;
          conversationId = event.conversation_id;
          changeTurn((turn) => ({ ...turn, question: event.question }), { conversationId });
        } else if (event.type === "consulting") {
          // The lines shown so far were only a step.
          changeTurn(({ question }) => ({ question }), { subject: event.subject, said: progressText(event.subject) });
        } else if (event.type === "lines") {
          changeTurn((turn) => ({ ...turn, answer: `${turn.answer ?? ""}${event.text}` }));
        } else if (event.type === "done") {
          const { text, has_outside_contact } = event.answer;
          failure = undefined;
          changeTurn(({ question }) => ({ question, answer: event.answer }), {
            said: [plainText(text), has_outside_contact && outsideContactText].filter(Boolean).join("\n"),
          });
          break;
        } else if (event.type === "error") {
          unsure.current = null;
          failure = failureOf(event.code, event.message);
          if (event.code === "answer_refused") changeTurn(({ question }) => ({ question }));
          break;
        }
      }
    } catch (error) {
      if (!isLive()) return;
      // The page stopped: its copy keeps the question, which the list still shows.
      if (error instanceof AccountChangedError) failure = { kind: "state", text: noAnswer };
      else if (!isStarted) failure = failureOfRequest(error);
    }
    // Only these say what became of this id. Too many attempts, for one, is answered without looking for it.
    const isKnown = failure?.kind === "state" || failure?.kind === "arrived";
    if (isKnown) await readAgain(conversationId).catch(() => {});
    else void readAgain(conversationId);
    if (!isLive()) return;
    if (isKnown) unsure.current = null;
    running.current = null;
    change(({ turns, draft, said }) => ({
      isAnswering: false,
      subject: undefined,
      // A question that was not stored leaves the list: it is back in the field. One that arrived is in its conversation.
      turns: failure && !isStarted ? turns.slice(0, -1) : turns,
      // "Tentar novamente" has the question too, and a stored one is in the list.
      draft: failure && failure.kind !== "arrived" && (!draft || (!isStarted && failure.kind !== "retry")) ? joinText(question, draft) : draft,
      failure: failure && { ...failure, question },
      said: failure ? "" : said,
    }));
  };

  const stop = () => {
    if (!running.current) return;
    running.current.abort();
    running.current = null;
    // Asking again after stopping is another question.
    unsure.current = null;
    setChat((now) => {
      const last = now.turns[now.turns.length - 1];
      const isStored = typeof last.question !== "string";
      return {
        ...now,
        isAnswering: false,
        subject: undefined,
        turns: isStored ? [...now.turns.slice(0, -1), { ...last, isInterrupted: true }] : now.turns.slice(0, -1),
        draft: withPending(now),
        said: "Resposta interrompida.",
      };
    });
    void readAgain(null);
  };

  // Leaves the conversation, and what was typed stays.
  const open = (conversationId: string | null) => {
    if (conversationId !== null && conversationId === chat.conversationId) return;
    running.current?.abort();
    running.current = null;
    unsure.current = null;
    setChat((now) => ({ ...empty, turn: now.turn + 1, conversationId, draft: withPending(now) }));
  };

  // What was read is not kept with the sheet closed: it is asked again on opening.
  const forget = useCallback(() => {
    if (!running.current) setChat((now) => ({ ...now, turns: [], failure: undefined, said: "" }));
  }, []);

  return {
    ...chat,
    send: (question: string) => void send(question),
    stop,
    open,
    forget,
    type: (draft: string) => setChat((now) => ({ ...now, draft })),
  };
}

export type ChatState = ReturnType<typeof useChat>;
