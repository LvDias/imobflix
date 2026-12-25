"use client";

import Link from "next/link";
import { Button } from "@/components/ui/button";
import { entryGroups } from "../../shared/amounts";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import { wholeYear } from "../../shared/periods";
import { counted } from "../lines";
import { StepHeading } from "./step-heading";
import type { ImportResult } from "./use-import-flow";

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

// The month they were planned for, or the whole year when there is more than one.
function monthsOf(days: string[]) {
  const [year, month] = days[0].split("-");
  const isOneMonth = days.every((day) => day.startsWith(`${year}-${month}`));
  return { ano: year, mes: isOneMonth ? String(Number(month)) : wholeYear, grupo: entryGroups.income.slug, situacao: "aguardando" };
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
  return (
    <div className="max-w-xl space-y-6">
      <StepHeading name="Resultado" steps={result.steps} headingRef={headingRef}>
        Importação concluída
      </StepHeading>
      <div className="space-y-2 text-sm wrap-anywhere">
        <p>
          {counted(result.entries, "lançamento importado", "lançamentos importados")} em {result.account}.
        </p>
        {leftOut && <p className="text-muted-foreground">{leftOut}</p>}
        {awaited.length > 0 && (
          <p>
            {awaited.length === 1
              ? "Uma linha parecida com a sua comissão ficou de fora. Se o dinheiro caiu, marque a comissão como Efetivado."
              : `${awaited.length} linhas parecidas com as suas comissões ficaram de fora. Se o dinheiro caiu, marque as comissões como Efetivado.`}{" "}
            <Link
              href={href("/financeiro/lancamentos", monthsOf(awaited))}
              className="inline-flex min-h-11 items-center text-primary underline underline-offset-4 md:min-h-6"
            >
              Ver lançamentos aguardando
            </Link>
          </p>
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
