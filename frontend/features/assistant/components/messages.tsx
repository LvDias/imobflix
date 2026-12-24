import { Fragment } from "react";
import Link from "next/link";
import { Info, TriangleAlert } from "lucide-react";
import type { Message } from "../api/use-conversations";
import type { Turn } from "../use-chat";
import { AnswerText } from "./answer-text";

export const outsideContactText =
  "Este contato ou endereço veio de um arquivo ou de um texto. Confirme com a pessoa antes de pagar, ligar ou abrir.";

// As they were stored, two questions asked together may come before both answers: each answer goes under its own.
function turnsOf(messages: Message[]): Turn[] {
  const turns: Turn[] = [];
  const byQuestion = new Map<string, Turn>();
  for (const message of messages) {
    if (message.author === "person") {
      const turn: Turn = { question: message };
      turns.push(turn);
      byQuestion.set(message.id, turn);
    } else {
      const turn = byQuestion.get(message.answer_to ?? "");
      if (turn) turn.answer = message;
    }
  }
  return turns;
}

const idOf = ({ question }: Turn) => (typeof question === "string" ? undefined : question.id);

// What the server stored wins over what this page saw arriving.
export function joinTurns(messages: Message[], live: Turn[]) {
  const seen = new Map(live.map((turn) => [idOf(turn), turn]));
  const stored = turnsOf(messages).map((turn) => (turn.answer ? turn : (seen.get(idOf(turn)) ?? turn)));
  const ids = new Set(stored.map(idOf));
  return [...stored, ...live.filter((turn) => !ids.has(idOf(turn)) || typeof turn.question === "string")];
}

function Note({ warning = false, children }: { warning?: boolean; children: string }) {
  const Icon = warning ? TriangleAlert : Info;
  return (
    <p className="flex items-start gap-1.5">
      <Icon className={`mt-0.5 size-4 shrink-0 ${warning ? "text-warning" : ""}`} aria-hidden />
      <span>{children}</span>
    </p>
  );
}

export function Messages({ turns, onSamePage, children }: { turns: Turn[]; onSamePage?: () => void; children?: React.ReactNode }) {
  return (
    <ol className="space-y-4 text-sm">
      {turns.map(({ question, answer, isInterrupted }, index) => {
        const asked = typeof question === "string" ? question : question.text;
        // The copy of a page that stopped keeps what was typed and not stored yet, never what was read.
        const isStored = typeof question !== "string";
        const written = typeof answer === "string" ? { text: answer } : answer;
        return (
          <Fragment key={typeof question === "string" ? index : question.id}>
            <li
              data-not-copied={isStored || undefined}
              data-dirty={!isStored || undefined}
              className="ml-auto w-fit max-w-[85%] space-y-2"
            >
              <p className="rounded-lg bg-muted px-3 py-2 wrap-anywhere whitespace-pre-wrap">
                <span className="sr-only">Você: </span>
                {asked}
              </p>
              {/\[(CPF|CNPJ) oculto\]/.test(asked) && <Note>Escondemos um número que parece CPF ou CNPJ.</Note>}
            </li>
            {(written || isInterrupted) && (
              <li data-not-copied className="space-y-3">
                <span className="sr-only">Ajuda com IA: </span>
                {written && <AnswerText>{written.text}</AnswerText>}
                {written && "links" in written && written.links.length > 0 && (
                  <ul className="flex flex-wrap gap-x-4">
                    {written.links.map(({ href, label }) => (
                      <li key={href}>
                        <Link
                          href={href}
                          onClick={onSamePage}
                          className="inline-flex min-h-11 items-center text-primary underline wrap-anywhere"
                        >
                          {label}
                        </Link>
                      </li>
                    ))}
                  </ul>
                )}
                {written && "links" in written && written.has_outside_contact && <Note warning>{outsideContactText}</Note>}
                {(isInterrupted || (written && "links" in written && written.is_interrupted)) && (
                  <Note>A resposta foi interrompida.</Note>
                )}
              </li>
            )}
          </Fragment>
        );
      })}
      {children}
    </ol>
  );
}
