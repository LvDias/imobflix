"use client";

import { useId } from "react";
import { ChevronDown } from "lucide-react";
import { Money } from "@/components/shared/money-text";
import { formatShare } from "@/features/finance/shared/amounts";
import { useFinanceAddress } from "@/features/finance/shared/components/use-finance-address";
import type { CategoryTotal, Totals } from "../api/use-reports";
import { AmountLink } from "./amount-link";

const shownFirst = 8;

type Period = { year: number; month: number };

export function ExpenseCategories({
  categories,
  whole,
  period,
}: {
  categories: CategoryTotal[];
  whole: number;
  period: Period;
}) {
  const id = useId();
  const expenses = categories.filter(({ group, totals }) => group === "expense" && totals.counted > 0);
  const others = expenses.slice(shownFirst);
  const sum = (part: keyof Totals) => others.reduce((total, { totals }) => total + totals[part], 0);
  const othersTotal = sum("counted");

  return (
    <section aria-labelledby={id} className="space-y-4">
      <h2 id={id} className="text-base font-semibold">
        Gastos por categoria
      </h2>
      {expenses.length === 0 ? (
        <p className="text-sm text-muted-foreground">Nenhum gasto neste mês.</p>
      ) : (
        <ol className="space-y-4">
          {expenses.slice(0, shownFirst).map((category) => (
            <CategoryRow key={category.category_id} category={category} whole={whole} period={period} />
          ))}
          {others.length > 0 && (
            <li>
              <details className="group space-y-4">
                <summary className="cursor-pointer list-none space-y-1 text-sm [&::-webkit-details-marker]:hidden">
                  <span className="flex min-h-6 justify-between gap-4 large-text:flex-wrap">
                    <span className="flex items-center gap-1">
                      Outras ({others.length})
                      <ChevronDown aria-hidden className="size-4 group-open:rotate-180" />
                    </span>
                    <span className="text-right">
                      <Money cents={othersTotal} /> <Share part={othersTotal} whole={whole} />
                    </span>
                  </span>
                  <span className="block text-right text-xs text-muted-foreground">
                    Efetivado: <Money cents={sum("settled")} />
                  </span>
                  <ShareBar part={othersTotal} whole={whole} />
                </summary>
                <ol start={shownFirst + 1} className="space-y-4 pl-4">
                  {others.map((category) => (
                    <CategoryRow key={category.category_id} category={category} whole={whole} period={period} />
                  ))}
                </ol>
              </details>
            </li>
          )}
        </ol>
      )}
    </section>
  );
}

function CategoryRow({
  category: { category_id, name, totals },
  whole,
  period: { year, month },
}: {
  category: CategoryTotal;
  whole: number;
  period: Period;
}) {
  const { href } = useFinanceAddress();
  const entries = (situacao: string) =>
    href("/financeiro/lancamentos", { ano: String(year), mes: String(month), categoria: category_id, situacao });
  return (
    <li className="space-y-1 text-sm">
      <div className="flex justify-between gap-4 large-text:flex-wrap">
        <span className="min-w-0 leading-6 wrap-anywhere">{name}</span>
        <span className="shrink-0 text-right large-text:shrink">
          <AmountLink label={name} part="total" cents={totals.counted} href={entries("contados")} />{" "}
          <Share part={totals.counted} whole={whole} />
        </span>
      </div>
      <p className="text-right text-xs text-muted-foreground">
        Efetivado: <AmountLink label={name} part="efetivado" cents={totals.settled} href={entries("efetivado")} />
      </p>
      <ShareBar part={totals.counted} whole={whole} />
    </li>
  );
}

function Share({ part, whole }: { part: number; whole: number }) {
  return (
    <span className="inline-block min-w-14 text-right text-muted-foreground tabular-nums">
      {formatShare(part, whole)}
      <span className="sr-only"> dos gastos do mês</span>
    </span>
  );
}

function ShareBar({ part, whole }: { part: number; whole: number }) {
  return (
    <span aria-hidden className="block h-2 overflow-hidden rounded-full bg-muted">
      <span className="block h-full rounded-full bg-chart-2" style={{ width: `${(part / whole) * 100}%` }} />
    </span>
  );
}
