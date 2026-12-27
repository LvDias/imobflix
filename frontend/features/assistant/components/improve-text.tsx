"use client";

import { useMutation } from "@tanstack/react-query";
import { Sparkles } from "lucide-react";
import { useId, useLayoutEffect, useRef, useState } from "react";
import { failureText } from "@/components/shared/failure-text";
import { useAfterRedraw } from "@/components/shared/focus-next";
import { FormAlert } from "@/components/shared/form-alert";
import { Button } from "@/components/ui/button";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { useAssistant } from "../api/use-assistant";
import { noAnswer } from "../use-chat";

type Body = components["schemas"]["ImproveTextBody"];

const labels: Record<Body["field"], string> = { presentation: "Apresentação", experience: "Experiência" };
const saysWhy = ["daily_limit_reached", "monthly_limit_reached", "answer_refused", "validation_error"];

function problemOf(error: Error) {
  if (!(error instanceof ApiError) || error.status === 403) return failureText(error);
  return (saysWhy.includes(error.detail?.code ?? "") && error.detail?.message) || noAnswer;
}

export function ImproveText({
  field,
  text,
  onChange,
}: {
  field: Body["field"];
  text: string;
  onChange: (text: string) => void;
}) {
  const noteId = useId();
  const { data: assistant } = useAssistant();
  const [before, setBefore] = useState<{ text: string; improved: string }>();
  const [said, setSaid] = useState("");
  const buttonRef = useRef<HTMLButtonElement>(null);
  const afterRedraw = useAfterRedraw();
  const latest = useRef(text);
  useLayoutEffect(() => {
    latest.current = text;
  }, [text]);
  const { mutate, isPending, error } = useMutation({
    networkMode: "always",
    mutationFn: async (body: Body) => {
      const { data, error, response } = await api.POST("/api/assistant/text-improvements", { body });
      if (!data) throw new ApiError(response, error);
      return data.data.text;
    },
  });
  // null: the server has no AI for this account.
  if (!assistant) return null;

  function improve() {
    if (isPending) return;
    setSaid("");
    mutate(
      { field, text },
      {
        onSuccess: (improved) => {
          if (latest.current !== text) return setSaid("Você mudou o texto enquanto a IA escrevia. Nada foi trocado.");
          // Asked again over an answer: what comes back is still what the person wrote.
          setBefore((last) => ({ text: last?.improved === text ? last.text : text, improved }));
          onChange(improved);
          setSaid("Texto melhorado. Confira antes de salvar.");
        },
      },
    );
  }

  function undo() {
    if (!before) return;
    onChange(before.text);
    setBefore(undefined);
    setSaid("O texto de antes voltou.");
    afterRedraw(() => buttonRef.current?.focus());
  }

  const label = isPending ? "Melhorando…" : "Melhorar com IA";
  return (
    <div className="space-y-2 pt-1">
      <div className="flex flex-wrap gap-2">
        <Button
          ref={buttonRef}
          variant="outline"
          className="h-11 aria-disabled:opacity-50 md:h-9"
          disabled={!text.trim() && !isPending}
          aria-disabled={isPending}
          aria-label={`${label}: ${labels[field]}`}
          aria-describedby={noteId}
          onClick={improve}
        >
          <Sparkles aria-hidden />
          {label}
        </Button>
        {before && !isPending && (
          <Button variant="ghost" className="h-11 md:h-9" aria-label={`Desfazer: ${labels[field]}`} onClick={undo}>
            Desfazer
          </Button>
        )}
      </div>
      <p id={noteId} className="text-sm text-muted-foreground">
        O texto vai para a IA da Anthropic, fora do Brasil. Não inclua documentos nem dados de clientes. Confira antes de
        salvar.
      </p>
      <p role="status" className={isPending ? "sr-only" : "text-sm empty:sr-only"}>
        {isPending ? label : said}
      </p>
      {error && !isPending && <FormAlert>{problemOf(error)}</FormAlert>}
    </div>
  );
}
