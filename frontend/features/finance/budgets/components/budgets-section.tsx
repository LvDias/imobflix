"use client";

import { useRef } from "react";
import Link from "next/link";
import { ChevronDown, Target } from "lucide-react";
import { EmptyState } from "@/components/shared/empty-state";
import { Meter } from "@/components/shared/meter";
import { Money } from "@/components/shared/money-text";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import type { Book } from "../../shared/api/use-books";
import { FinanceBlock, showsOnlyError } from "../../shared/components/finance-block";
import type { HeadingRef } from "../../shared/components/record-sheet";
import { useFinanceAddress } from "../../shared/components/use-finance-address";
import type { Period } from "../../shared/periods";
import { budgetStatuses } from "../../shared/statuses";
import { useBudgets, type BudgetUse, type CategorySpending, type Month } from "../api/budgets";
import { EditBudgetSheet, NewBudgetSheet } from "./budget-sheet";
import { percentageText } from "./texts";

type SheetProps = { book: Book; month: Month; headingRef: HeadingRef };

const tones = { within_limit: "primary", attention: "warning", exceeded: "destructive" } as const;

export function BudgetsSection({ book, period }: { book: Book; period: Period }) {
  const headingRef = useRef<HTMLHeadingElement>(null);
  const query = useBudgets(book.id, period.year, period.month);
  const shown = showsOnlyError(query) ? undefined : query.data;
  return (
    <section aria-labelledby="metas-do-mes" className="space-y-4">
      <div className="flex min-h-11 flex-wrap items-center justify-between gap-2 md:min-h-9">
        <h2 ref={headingRef} id="metas-do-mes" tabIndex={-1} className="text-base font-semibold">
          Metas do mês
        </h2>
        {shown && shown.budgets.length > 0 && (
          <NewBudgetSheet
            book={book}
            month={shown.shown}
            headingRef={headingRef}
            budgets={shown.budgets}
            trigger={<Button className="h-11 md:h-9">Definir meta</Button>}
          />
        )}
      </div>
      <FinanceBlock query={query} errorText="Não foi possível carregar as metas." skeleton={<BudgetsSkeleton />}>
        {({ budgets, without_budget, amount, counted, shown: month }) => {
          const sheet = { book, month, headingRef };
          return (
            <div className="space-y-6">
              {budgets.length === 0 ? (
                <EmptyState
                  icon={Target}
                  title="Nenhuma meta definida"
                  description="Escolha uma categoria de gasto e um limite por mês."
                  action={
                    <NewBudgetSheet
                      {...sheet}
                      budgets={budgets}
                      trigger={<Button className="h-11 md:h-9">Definir meta</Button>}
                    />
                  }
                />
              ) : (
                <>
                  <div className="space-y-1 text-sm">
                    <p>
                      Gasto nas categorias com meta: <Money cents={counted} /> de <Money cents={amount} />.
                    </p>
                    <p className="text-muted-foreground">O que está aguardando já conta.</p>
                  </div>
                  <ul className="divide-y rounded-xl border bg-card">
                    {budgets.map((use) => (
                      <BudgetRow key={use.budget.id} {...sheet} use={use} />
                    ))}
                  </ul>
                </>
              )}
              {without_budget.length > 0 && (
                <WithoutBudget {...sheet} budgets={budgets} categories={without_budget} />
              )}
            </div>
          );
        }}
      </FinanceBlock>
    </section>
  );
}

function BudgetRow({ use, ...sheet }: SheetProps & { use: BudgetUse }) {
  const { spending, amount, remaining, percentage, status } = use;
  return (
    <li className="space-y-2 px-4 py-3 text-sm">
      <div className="flex items-start justify-between gap-3 large-text:flex-wrap">
        <CategoryName category={spending} month={sheet.month} />
        <EditBudgetSheet
          {...sheet}
          use={use}
          trigger={
            <Button variant="outline" className="h-11 md:h-9" aria-label={`Editar meta de ${spending.name}`}>
              Editar
            </Button>
          }
        />
      </div>
      <Meter value={spending.counted} max={amount} tone={tones[status]} />
      <div className="flex flex-wrap items-center justify-between gap-x-3 gap-y-1">
        <span className="flex items-center gap-2">
          <span className="font-semibold tabular-nums">{percentageText(percentage)}</span>
          <StatusBadge status={budgetStatuses[status]} />
        </span>
        <span>
          <Money cents={spending.counted} /> de <Money cents={amount} />
        </span>
      </div>
      <div className="flex flex-wrap justify-between gap-x-3 gap-y-1">
        <span className="text-muted-foreground">
          Efetivado: <Money cents={spending.settled} />
        </span>
        {remaining < 0 ? (
          <span>
            <Money cents={-remaining} /> acima da meta
          </span>
        ) : (
          <span>
            Restam <Money cents={remaining} />
          </span>
        )}
      </div>
    </li>
  );
}

function CategoryName({ category, month }: { category: CategorySpending; month: Month }) {
  const { href } = useFinanceAddress();
  const { category_id, name, is_category_removed } = category;
  return (
    <div className="min-w-0">
      <Link
        href={href("/financeiro/lancamentos", {
          ano: String(month.year),
          mes: String(month.month),
          categoria: category_id,
          situacao: "contados",
        })}
        className="inline-flex min-h-11 items-center text-base font-semibold text-primary underline underline-offset-4 md:min-h-9 md:text-sm"
      >
        <span className="wrap-anywhere">
          {name}
          <span className="sr-only">, ver lançamentos</span>
        </span>
      </Link>
      {is_category_removed && <p className="text-muted-foreground">Categoria excluída</p>}
    </div>
  );
}

function WithoutBudget({
  categories,
  ...sheet
}: SheetProps & { budgets: BudgetUse[]; categories: CategorySpending[] }) {
  return (
    <details className="group">
      <summary className="flex min-h-11 w-fit cursor-pointer list-none items-center gap-1 rounded-md text-sm font-semibold focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring [&::-webkit-details-marker]:hidden">
        Ver gastos sem meta ({categories.length})
        <ChevronDown aria-hidden className="size-4 group-open:rotate-180" />
      </summary>
      <ul className="mt-2 divide-y rounded-xl border bg-card">
        {categories.map((category) => (
          <li
            key={category.category_id}
            className="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 px-4 py-3 text-sm"
          >
            <div className="min-w-0">
              <CategoryName category={category} month={sheet.month} />
              <p>
                <Money cents={category.counted} />
              </p>
              <p className="text-muted-foreground">
                Efetivado: <Money cents={category.settled} />
              </p>
            </div>
            {!category.is_category_removed && (
              <NewBudgetSheet
                {...sheet}
                category={category.category_id}
                trigger={
                  <Button
                    variant="outline"
                    className="h-11 md:h-9"
                    aria-label={`Definir meta para ${category.name}`}
                  >
                    Definir meta
                  </Button>
                }
              />
            )}
          </li>
        ))}
      </ul>
    </details>
  );
}

export function BudgetsSkeleton() {
  return (
    <div className="space-y-2">
      {Array.from({ length: 5 }, (_, index) => (
        <Skeleton key={index} className="h-28 w-full" />
      ))}
    </div>
  );
}
