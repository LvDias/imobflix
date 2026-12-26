"use client";

import { useState } from "react";
import Link from "next/link";
import { Fold } from "@/components/shared/fold";
import { Button } from "@/components/ui/button";
import { entryGroups } from "../../shared/amounts";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { shownDate, wholeYear } from "../../shared/periods";
import { counted, differenceText, doneText } from "../lines";
import { StepHeading } from "./step-heading";
import type { ImportResult } from "./use-import-flow";

// More than these and the list is folded.
const mostPlanned = 5;

function leftOutText({ alreadyImported, notSelected, withError }: ImportResult) {
  const total = alreadyImported + notSelected + withError;
  if (total === 0) return undefined;
  const parts = [
    alreadyImported > 0 && counted(alreadyImported, "já importada", "já importadas"),
    notSelected > 0 && counted(notSelected, "não selecionada", "não selecionadas"),
    withError > 0 && `${withError.toLocaleString("pt-BR")} com erro`,
  ].filter(Boolean);
  return `${counted(total, "linha ficou", "linhas ficaram")} de fora: ${parts.join(", ")}.`;
}

// By year, because the list shows one at a time: the month they were planned for, or the whole year when there is more than one.
function awaitedByYear(days: string[], grupo: string | null) {
  return [...new Set(days.map((day) => day.slice(0, 4)))].sort().map((ano) => {
    const months = new Set(days.filter((day) => day.startsWith(ano)).map((day) => String(Number(day.slice(5, 7)))));
    const mes = months.size === 1 ? [...months][0] : wholeYear;
    return { ano, mes, grupo, situacao: "aguardando" };
  });
}

function leftAwaitingText(count: number, areCommissions: boolean) {
  if (areCommissions) {
    return count === 1
      ? "Uma linha parecida com a sua comissão ficou de fora. Se o dinheiro caiu, em Lançamentos, toque em Marcar como efetivado na comissão."
      : `${count} linhas parecidas com as suas comissões ficaram de fora. Se o dinheiro caiu, em Lançamentos, toque em Marcar como efetivado em cada uma.`;
  }
  return count === 1
    ? "Uma linha parecida com um lançamento em Aguardando ficou de fora. Se é o mesmo dinheiro, em Lançamentos, toque em Marcar como efetivado nele."
    : `${count} linhas parecidas com lançamentos em Aguardando ficaram de fora. Se é o mesmo dinheiro, em Lançamentos, toque em Marcar como efetivado em cada um.`;
}

export function ResultStep({
  result,
  onRestart,
  headingRef,
}: {
  result: ImportResult;
  onRestart: () => void;
  headingRef: HeadingRef;
}) {
  const { href } = useFinanceAddress();
  const [year, month] = result.newestOn.split("-");
  const newest = { ano: year, mes: String(Number(month)) };
  const leftOut = leftOutText(result);
  const { awaited } = result;
  const areCommissions = awaited.every(({ kind }) => kind === "awaited_commission");
  const years = awaitedByYear(awaited.map(({ date }) => date), areCommissions ? entryGroups.income.slug : null);
  const [isPlannedOpen, setPlannedOpen] = useState(false);
  const planned = (
    <ul className="list-disc pl-4">
      {result.planned.map(({ description, date }, index) => (
        <li key={index}>
          {description}: {shownDate(date)}
        </li>
      ))}
    </ul>
  );
  return (
    <div className="max-w-xl space-y-6">
      <StepHeading name="Resultado" steps={result.steps} headingRef={headingRef}>
        Importação concluída
      </StepHeading>
      <div className="space-y-2 text-sm wrap-anywhere">
        <p>
          {doneText(result.entries, result.settled, result.areCommissions)} em {result.account}.
        </p>
        {result.otherAmounts.length > 0 && (
          <div className="tabular-nums">
            <p>Entrou com outro valor:</p>
            <ul className="list-disc pl-4">
              {result.otherAmounts.map(({ entry_id, description, expected_amount, amount }) => (
                <li key={entry_id}>
                  {description}: {differenceText(expected_amount, amount)}
                </li>
              ))}
            </ul>
            <p className="text-muted-foreground">
              Anote o valor esperado: se voltar para Aguardando, ele não volta sozinho e você precisa digitar. Se corrigir o valor, a linha do extrato não volta: se ela era outro dinheiro, lance à mão.
            </p>
          </div>
        )}
        {result.planned.length > 0 && (
          <div className="tabular-nums">
            {result.planned.length > mostPlanned ? (
              <Fold
                title={`Datas previstas antes (${result.planned.length})`}
                summary="Esta lista só aparece aqui."
                isOpen={isPlannedOpen}
                onToggle={() => setPlannedOpen(!isPlannedOpen)}
              >
                {planned}
              </Fold>
            ) : (
              <>
                <p>Data prevista antes:</p>
                {planned}
              </>
            )}
            <p className="text-muted-foreground">
              Se efetivou por engano, abra {result.areCommissions ? "a comissão" : "cada um"} em Lançamentos, volte para Aguardando e use a data prevista.
            </p>
          </div>
        )}
        {leftOut && <p className="text-muted-foreground">{leftOut}</p>}
        {awaited.length > 0 && (
          <div>
            <p>
              {leftAwaitingText(awaited.length, areCommissions)}
            </p>
            {years.map((filters) => (
              <p key={filters.ano}>
                <Link
                  href={href("/financeiro/lancamentos", filters)}
                  className="inline-flex min-h-11 items-center text-primary underline underline-offset-4 md:min-h-6"
                >
                  Ver lançamentos aguardando{years.length > 1 && ` de ${filters.ano}`}
                </Link>
              </p>
            ))}
          </div>
        )}
        {result.betweenBooks && (
          <p>
            <Link
              href={href("/financeiro/conciliacao", newest)}
              className="inline-flex min-h-11 items-center text-primary underline underline-offset-4 md:min-h-6"
            >
              Conciliar com o livro pessoal
            </Link>
          </p>
        )}
      </div>
      <div className="flex flex-col gap-2 md:flex-row">
        <Button asChild className="h-11 md:h-9">
          <Link href={href("/financeiro/lancamentos", newest)}>Ver lançamentos</Link>
        </Button>
        <Button variant="outline" className="h-11 md:h-9" onClick={onRestart}>
          Importar outro arquivo
        </Button>
      </div>
    </div>
  );
}
