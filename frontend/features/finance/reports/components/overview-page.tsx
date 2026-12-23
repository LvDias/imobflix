"use client";

import { cn } from "cn";
import Link from "next/link";
import { Plus, ReceiptText } from "lucide-react";
import { EmptyState } from "@/components/shared/empty-state";
import { formatMoney } from "@/components/shared/money";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import type { Book } from "@/features/finance/shared/api/use-books";
import { FinanceBlock, showsOnlyError } from "@/features/finance/shared/components/finance-block";
import { FinancePage } from "@/features/finance/shared/components/finance-page";
import { floatingAction, underFloatingAction } from "@/features/finance/shared/components/floating-action";
import { HeaderImportLink, ImportLink } from "@/features/finance/shared/components/import-link";
import { MonthlyChart } from "@/features/finance/shared/components/monthly-chart";
import { useFinanceAddress } from "@/features/finance/shared/components/use-finance-address";
import { totalsHelp } from "@/features/finance/shared/messages";
import { capitalize, monthName, periodLabel, type Period } from "@/features/finance/shared/periods";
import { useCashFlow, useSummary, type CashFlow } from "../api/use-reports";
import { totalAndSettled } from "../statement-lines";
import { ExpenseCategories } from "./expense-categories";
import { StatementSection, StatementSkeleton } from "./statement-section";

const errorText = "Não foi possível carregar o resumo.";

export function OverviewPage() {
  return (
    <FinancePage title="Resumo" period="month" actions={<OverviewActions />} skeleton={<OverviewSkeleton />}>
      {({ book, period }) => <Overview book={book} period={period} />}
    </FinancePage>
  );
}

const entriesPath = "/financeiro/lancamentos";

function OverviewActions() {
  const { href } = useFinanceAddress();
  return (
    <div className="flex flex-wrap gap-2">
      <HeaderImportLink />
      <Button asChild variant="outline" className="h-11 max-md:flex-1 md:h-9">
        <Link href={href(entriesPath, { novo: "acoes" })}>Mais ações</Link>
      </Button>
      <Button asChild className={floatingAction}>
        <Link href={href(entriesPath, { novo: "1" })}>
          <Plus aria-hidden />
          Novo lançamento
        </Link>
      </Button>
    </div>
  );
}

function Overview({ book, period }: { book: Book; period: Period }) {
  const summary = useSummary(book.id, period.year, period.month);
  const cashFlow = useCashFlow(book.id, period.year);
  const neverUsed = summary.data?.has_entries === false;

  return (
    <div className={cn("space-y-8", underFloatingAction)}>
      <FinanceBlock query={summary} errorText={errorText} skeleton={<StatementsSkeleton />}>
        {({ has_entries, shown, month, year, opening_balance }) => (
          <div className="space-y-6">
            {!has_entries && <EmptyBook />}
            <div className="grid gap-8 xl:grid-cols-2">
              <div className="space-y-4">
                <StatementSection
                  title={capitalize(periodLabel({ ...shown, wholeYear: false }))}
                  year={shown.year}
                  month={shown.month}
                  statement={month.statement}
                />
                <p className="text-sm text-muted-foreground">{totalsHelp}</p>
              </div>
              <StatementSection
                title={`Ano de ${shown.year}`}
                year={shown.year}
                statement={year.statement}
                opening={opening_balance}
              />
            </div>
          </div>
        )}
      </FinanceBlock>
      <div className="grid gap-8 xl:grid-cols-2">
        {!neverUsed && (
          <FinanceBlock query={cashFlow} errorText="Não foi possível carregar o gráfico." skeleton={<ChartSkeleton />}>
            {(data) => <IncomeAndExpenseChart data={data} openMonth={period.month} />}
          </FinanceBlock>
        )}
        {!showsOnlyError(summary) && (
          <FinanceBlock query={summary} errorText={errorText} skeleton={<CategoriesSkeleton />}>
            {({ month, shown }) => (
              <ExpenseCategories categories={month.categories} whole={month.statement.expense.counted} period={shown} />
            )}
          </FinanceBlock>
        )}
      </div>
    </div>
  );
}

function EmptyBook() {
  const { href } = useFinanceAddress();
  return (
    <EmptyState
      icon={ReceiptText}
      title="Este livro ainda está vazio"
      description="Registre o primeiro lançamento ou importe o extrato do banco, em OFX ou CSV."
      action={
        <div className="flex flex-wrap justify-center gap-2">
          <Button asChild className="h-11 md:h-9">
            <Link href={href(entriesPath, { novo: "1" })}>Novo lançamento</Link>
          </Button>
          <ImportLink />
        </div>
      }
    />
  );
}

function IncomeAndExpenseChart({ data, openMonth }: { data: CashFlow; openMonth: number }) {
  const year = data.opening_balance.year;
  const rows = data.months.map(({ month, statement }) => ({
    month,
    income: totalAndSettled(statement.income),
    expense: totalAndSettled(statement.expense),
  }));
  const highest = (name: "income" | "expense", label: string) => {
    const top = rows.reduce((best, row) => (row[name].total > best[name].total ? row : best));
    return top[name].total > 0 ? ` ${label} foi em ${monthName(top.month)}, R$ ${formatMoney(top[name].total)}.` : "";
  };
  return (
    <MonthlyChart
      form="bars"
      title="Receitas e gastos por mês"
      fact={`Receitas e gastos por mês em ${year}.${highest("income", "A maior receita")}${highest("expense", "O maior gasto")}`}
      year={year}
      series={["income", "expense"]}
      rows={rows}
      openMonth={openMonth}
      emptyText={`Sem receitas nem gastos em ${year}.`}
    />
  );
}

function OverviewSkeleton() {
  return (
    <div className="space-y-8">
      <StatementsSkeleton />
      <div className="grid gap-8 xl:grid-cols-2">
        <ChartSkeleton />
        <CategoriesSkeleton />
      </div>
    </div>
  );
}

function StatementsSkeleton() {
  return (
    <div className="grid gap-8 xl:grid-cols-2">
      <StatementSkeleton />
      <StatementSkeleton />
    </div>
  );
}

function ChartSkeleton() {
  return <Skeleton className="h-[200px] w-full md:h-[260px]" />;
}

function CategoriesSkeleton() {
  return (
    <div className="space-y-4">
      {Array.from({ length: 5 }, (_, index) => (
        <Skeleton key={index} className="h-10 w-full" />
      ))}
    </div>
  );
}
