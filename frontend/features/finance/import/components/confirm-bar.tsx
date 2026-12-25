"use client";

import { Fragment, useEffect, useState } from "react";
import { CircleAlert } from "lucide-react";
import { Money } from "@/components/shared/money-text";
import { formatMoney } from "@/components/shared/money";
import { Button } from "@/components/ui/button";
import { counted, settledCount, type summaryOf } from "../lines";

const linkClass = "h-11 px-0 underline md:h-9";

function actionText(entries: number, settled: number, ofCommissions: boolean) {
  if (settled === 0) return entries === 0 ? "Importar lançamentos" : `Importar ${counted(entries, "lançamento", "lançamentos")}`;
  if (entries === 0) return `Efetivar ${settledCount(settled, ofCommissions)}`;
  return `Importar ${counted(entries, "lançamento", "lançamentos")} e efetivar ${settledCount(settled, ofCommissions)}`;
}

export function ConfirmBar({
  buttonId,
  summary: { imported, settled, twice, missing, similar, incoming, outgoing, areCommissions, settledIn, settledOut },
  asked,
  failure,
  pending,
  onConfirm,
  onShowMissing,
  onShowTwice,
  onShowSimilar,
}: {
  buttonId: string;
  summary: ReturnType<typeof summaryOf>;
  asked: boolean;
  failure?: string;
  pending: boolean;
  onConfirm: () => void;
  onShowMissing: () => void;
  onShowTwice: () => void;
  onShowSimilar: () => void;
}) {
  const { length } = imported;
  const toSettle = settled.length > 0 && `${settledCount(settled.length, areCommissions)} a efetivar`;
  // A commission is always money in. Of the others, what comes in and what goes out are never added together.
  const awaited = areCommissions
    ? [{ label: "", cents: settledIn }]
    : [
        { label: "entradas ", cents: settledIn },
        { label: "saídas ", cents: settledOut },
      ].filter(({ cents }) => cents > 0);
  const selected = counted(length, "selecionada", "selecionadas");
  const problem = failure ?? (asked && length + settled.length === 0 ? "Selecione ao menos uma linha." : undefined);
  return (
    <section
      aria-label="Resumo da importação"
      className="bottom-[calc(4rem+env(safe-area-inset-bottom))] z-20 [@media(min-height:600px)]:sticky -mx-4 space-y-2 border-t bg-background px-4 py-3 md:-mx-6 md:px-6 lg:bottom-0 lg:-mx-8 lg:px-8"
    >
      <div role="alert" className="text-sm empty:hidden">
        {problem && <Problem>{problem}</Problem>}
        {asked && missing.length > 0 && (
          <div className="flex flex-wrap items-center gap-x-2">
            <Problem>Falta a categoria de {counted(missing.length, "linha", "linhas")}.</Problem>
            <Button type="button" variant="link" className={linkClass} onClick={onShowMissing}>
              Mostrar essas linhas
            </Button>
          </div>
        )}
        {asked && twice.length > 0 && (
          <div className="flex flex-wrap items-center gap-x-2">
            <Problem>{areCommissions ? "A mesma comissão" : "O mesmo lançamento"} está em mais de uma linha. Deixe em uma só.</Problem>
            <Button type="button" variant="link" className={linkClass} onClick={onShowTwice}>
              Mostrar essas linhas
            </Button>
          </div>
        )}
      </div>
      <div className="flex flex-col gap-2 md:flex-row md:items-center md:justify-between md:gap-4">
        <div className="min-w-0 text-sm">
          <p className="flex flex-wrap gap-x-3 tabular-nums">
            <span className="font-semibold">{selected}</span>
            <span>
              entradas <Money cents={incoming} />
            </span>
            <span>
              saídas <Money cents={outgoing} />
            </span>
          </p>
          {toSettle && (
            <p className="tabular-nums">
              {toSettle}:{" "}
              {awaited.map(({ label, cents }, index) => (
                <Fragment key={label}>
                  {index > 0 && ", "}
                  {label}
                  <Money cents={cents} />
                </Fragment>
              ))}
            </p>
          )}
          {similar > 0 && (
            <p className="flex flex-wrap items-center gap-x-2">
              {counted(similar, "parece repetida.", "parecem repetidas.")}
              <Button type="button" variant="link" className={linkClass} onClick={onShowSimilar}>
                Conferir
              </Button>
            </p>
          )}
        </div>
        <Button
          id={buttonId}
          type="button"
          className="h-auto min-h-11 whitespace-normal aria-disabled:opacity-50 md:max-w-1/2"
          aria-disabled={pending}
          onClick={() => !pending && onConfirm()}
        >
          {pending ? (length === 0 ? "Efetivando…" : "Importando…") : actionText(length, settled.length, areCommissions)}
        </Button>
      </div>
      <Announced text={`${selected}, entradas R$ ${formatMoney(incoming)}, saídas R$ ${formatMoney(outgoing)}${toSettle ? `, ${toSettle}, ${awaited.map(({ label, cents }) => `${label}R$ ${formatMoney(cents)}`).join(", ")}` : ""}`} />
    </section>
  );
}

function Problem({ children }: { children: React.ReactNode }) {
  return (
    <div className="flex items-start gap-1.5 text-destructive">
      <CircleAlert className="mt-0.5 size-4 shrink-0" aria-hidden />
      <p>{children}</p>
    </div>
  );
}

function Announced({ text }: { text: string }) {
  const [announced, setAnnounced] = useState(text);
  useEffect(() => {
    const id = setTimeout(() => setAnnounced(text), 500);
    return () => clearTimeout(id);
  }, [text]);
  return (
    <p role="status" className="sr-only">
      {announced}
    </p>
  );
}
