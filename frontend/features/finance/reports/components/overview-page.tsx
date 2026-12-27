"use client";

import { cn } from "cn";
import { useState } from "react";
import Link from "next/link";
import { Plus, ReceiptText } from "lucide-react";
import { EmptyState } from "@/components/shared/empty-state";
import { Delayed } from "@/components/shared/delayed";
import { formatMoney } from "@/components/shared/money";
import { RecordRow, RecordRows, RowGroup, useRows } from "@/components/shared/record-rows";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { Skeleton } from "@/components/ui/skeleton";
import { entryGroups } from "@/features/finance/shared/amounts";
import { useBooks, type Book } from "@/features/finance/shared/api/use-books";
import { useCommissionCounts } from "@/features/finance/shared/api/use-counts";
import { FinanceBlock, showsOnlyError } from "@/features/finance/shared/components/finance-block";
import { FinancePage } from "@/features/finance/shared/components/finance-page";
import { floatingAction, underFloatingAction } from "@/features/finance/shared/components/floating-action";
import { HeaderImportLink, ImportLink } from "@/features/finance/shared/components/import-link";
import { MonthlyChart } from "@/features/finance/shared/components/monthly-chart";
import { useFinanceAddress } from "@/features/finance/shared/components/use-finance-address";
import { totalsHelp } from "@/features/finance/shared/messages";
import { capitalize, currentPeriod, monthName, periodLabel, wholeYear, type Period } from "@/features/finance/shared/periods";
import { useCurrentUser } from "@/lib/session";
import { useCashFlow, useSummary, type CashFlow, type Statement, type Summary, type Totals } from "../api/use-reports";
import { detailLines, totalAndSettled } from "../statement-lines";
import { AmountLink } from "./amount-link";
import { ExpenseCategories } from "./expense-categories";
import { StatementLines } from "./statement-section";

const errorText = "Não foi possível carregar o resumo.";

export function OverviewPage() {
  const { data: books = [] } = useBooks();
  const seesBusiness = books.some(({ kind }) => kind === "business");
  return (
    <FinancePage title="Resumo" period="month" actions={<OverviewActions />} skeleton={<OverviewSkeleton />}>
      {({ book, period }) => (
        <div className="space-y-6">
          {(book.kind === "business" || !seesBusiness) && <CommissionsToReview />}
          <Overview book={book} period={period} />
        </div>
      )}
    </FinancePage>
  );
}

const entriesPath = "/financeiro/lancamentos";
const textLink = "inline-flex min-h-11 items-center text-sm text-primary underline underline-offset-4 md:min-h-6";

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

function CommissionsToReview() {
  const { href } = useFinanceAddress();
  const readByTheMenu = useCommissionCounts(false);
  const count = readByTheMenu.data?.to_review ?? 0;
  if (readByTheMenu.isError || count === 0) return null;
  return (
    <Alert role="note">
      <AlertDescription className="text-foreground">
        <p>
          {count === 1
            ? "1 comissão a revisar ainda não entra em nenhum livro."
            : `${count} comissões a revisar ainda não entram em nenhum livro.`}
        </p>
        <Link href={href("/financeiro/comissoes")} className={textLink}>
          Revisar comissões
        </Link>
      </AlertDescription>
    </Alert>
  );
}

function Overview({ book, period }: { book: Book; period: Period }) {
  const { data: user } = useCurrentUser();
  const { href } = useFinanceAddress();
  const summary = useSummary(book.id, period.year, period.month);
  const read = showsOnlyError(summary) ? undefined : summary.data;

  return (
    <div className={cn("space-y-8", underFloatingAction)}>
      <FinanceBlock query={summary} errorText={errorText} skeleton={<IncomeCardSkeleton />}>
        {({ has_entries, shown, month, year }) =>
          has_entries ? (
            <IncomeCard
              shown={shown}
              month={month.statement.income}
              left={month.statement.balance.settled}
              expense={month.statement.expense}
              year={year.statement.income}
            />
          ) : (
            <EmptyBook />
          )
        }
      </FinanceBlock>
      {user?.account_balances_enabled && (
        <Link href={href("/financeiro/ajustes", { secao: "saldo-das-contas" })} className={textLink}>
          Ver o saldo das contas
        </Link>
      )}
      {summary.isPending ? (
        <RowsSkeleton />
      ) : (
        <RecordRows>
          <RowGroup title="Em detalhe">
            {read && (
              <div
                aria-busy={summary.isPlaceholderData}
                className={cn("border-b transition-opacity duration-150 last:border-b-0", summary.isPlaceholderData && "opacity-60")}
              >
                <SummaryRows summary={read} />
              </div>
            )}
            {read?.has_entries !== false && <ChartRow bookId={book.id} period={period} />}
          </RowGroup>
        </RecordRows>
      )}
    </div>
  );
}

const amountText = (cents: number) => `${cents < 0 ? "−" : ""}R$ ${formatMoney(Math.abs(cents))}`;

// The card above has only what was settled. Another balance on the same page has to say why it is another.
// By each line: what waits to come in and to go out may add up to the same, and the balance alone would hide it.
const balanceText = (statement: Statement) => {
  const isWaiting = detailLines.some(({ key }) => statement[key].counted !== statement[key].settled);
  return `${isWaiting ? "Saldo com o que está aguardando" : "Saldo"}: ${amountText(statement.balance.counted)}`;
};

// The ids are the same in every month, so that the rows stay as they are when the month changes.
function SummaryRows({ summary: { shown, month, year, opening_balance } }: { summary: Summary }) {
  const { expense } = month.statement;
  const highest = month.categories.find(({ group, totals }) => group === "expense" && totals.counted > 0);
  const help = <p className="text-sm text-muted-foreground">{totalsHelp}</p>;
  return (
    <>
      <RecordRow
        id="resumo-mes"
        title={capitalize(periodLabel({ ...shown, wholeYear: false }))}
        summary={balanceText(month.statement)}
      >
        {help}
        <StatementLines
          title={capitalize(periodLabel({ ...shown, wholeYear: false }))}
          year={shown.year}
          month={shown.month}
          statement={month.statement}
          opening={opening_balance}
        />
      </RecordRow>
      <RecordRow
        id="resumo-categorias"
        title="Gastos por categoria"
        summary={highest ? `Maior: ${highest.name}, ${amountText(highest.totals.counted)}` : "Nenhum gasto neste mês"}
      >
        {highest && help}
        <ExpenseCategories categories={month.categories} whole={expense.counted} period={shown} />
      </RecordRow>
      <RecordRow id="resumo-ano" title={`Ano de ${shown.year}`} summary={balanceText(year.statement)}>
        {help}
        <StatementLines
          title={`Ano de ${shown.year}`}
          year={shown.year}
          statement={year.statement}
          opening={opening_balance}
        />
      </RecordRow>
    </>
  );
}

const chartTitle = "Receitas e gastos por mês";

function ChartRow(props: { bookId: string; period: Period }) {
  return (
    <RecordRow id="resumo-grafico" title={chartTitle} summary={String(props.period.year)}>
      <WhenOpened id="resumo-grafico">
        <Chart {...props} />
      </WhenOpened>
    </RecordRow>
  );
}

// The year and the library of charts are only for who opens the row. After that it stays, as the other rows do.
function WhenOpened({ id, children }: { id: string; children: React.ReactNode }) {
  const isOpen = useRows()?.isOpen(id);
  const [wasOpened, setWasOpened] = useState(false);
  if (isOpen && !wasOpened) setWasOpened(true);
  return wasOpened && children;
}

function Chart({ bookId, period }: { bookId: string; period: Period }) {
  return (
    <FinanceBlock
      query={useCashFlow(bookId, period.year)}
      errorText="Não foi possível carregar o gráfico."
      skeleton={<ChartSkeleton />}
    >
      {(data) => <IncomeAndExpenseChart data={data} openMonth={period.month} />}
    </FinanceBlock>
  );
}

function IncomeCard({
  shown,
  month,
  left,
  expense,
  year,
}: {
  shown: { year: number; month: number };
  month: Totals;
  left: number;
  expense: Totals;
  year: Totals;
}) {
  const { href } = useFinanceAddress();
  const period = periodLabel({ ...shown, wholeYear: false });
  const pendingExpense = expense.counted - expense.settled;
  const pendingInYear = year.counted - year.settled;
  const today = currentPeriod("month");
  // What was left waiting in December is in no other number of the new year. Until March, for who takes some weeks to receive.
  const leadsToLastYear = shown.year === today.year && today.month <= 3;
  const incomeHref = (mes: string, situacao: string) =>
    href(entriesPath, { ano: String(shown.year), mes, grupo: entryGroups.income.slug, situacao });
  const monthText = String(shown.month);
  const amounts = [
    { label: `Recebido em ${period}`, cents: month.settled, href: incomeHref(monthText, "efetivado") },
    { label: `Ainda a receber em ${period}`, cents: month.counted - month.settled, href: incomeHref(monthText, "aguardando") },
    {
      label: `${left < 0 ? "Faltou" : "Sobrou"} em ${period}`,
      cents: Math.abs(left),
      href: href(entriesPath, { ano: String(shown.year), mes: monthText, situacao: "efetivado" }),
    },
  ];
  return (
    <Card className="gap-4 p-4">
      <dl className="grid gap-x-6 gap-y-3 md:grid-cols-[auto_minmax(0,1fr)] md:items-center">
        {amounts.map(({ label, cents, href }) => (
          <div key={label} className="md:contents">
            <dt className="text-sm text-muted-foreground">{label}</dt>
            <dd className="flex">
              <AmountLink
                label={label}
                cents={cents}
                href={href}
                className="text-2xl font-semibold large-text:text-lg"
              />
            </dd>
          </div>
        ))}
      </dl>
      <LeftHelp isShort={left < 0} />
      {pendingExpense > 0 && (
        <div className="flex">
          <Link
            href={href(entriesPath, {
              ano: String(shown.year),
              mes: monthText,
              grupo: entryGroups.expense.slug,
              situacao: "aguardando",
            })}
            className={textLink}
          >
            <span>
              Gastos aguardando:{" "}
              <span className="whitespace-nowrap large-text:whitespace-normal">R$ {formatMoney(pendingExpense)}</span>
            </span>
          </Link>
        </div>
      )}
      {(pendingInYear > 0 || leadsToLastYear) && (
        <div className="flex flex-col items-start gap-2 border-t pt-4">
          {pendingInYear > 0 && (
            <Link href={incomeHref(wholeYear, "aguardando")} className={textLink}>
              <span>
                Ver tudo o que falta receber em {shown.year}{" "}
                <span className="whitespace-nowrap large-text:whitespace-normal">(R$ {formatMoney(pendingInYear)})</span>
              </span>
            </Link>
          )}
          {leadsToLastYear && (
            <Link
              href={href(entriesPath, { ano: String(shown.year - 1), mes: wholeYear, situacao: "aguardando" })}
              className={textLink}
            >
              Ver se ficou algo a receber ou a pagar em {shown.year - 1}
            </Link>
          )}
        </div>
      )}
    </Card>
  );
}

function LeftHelp({ isShort = false }: { isShort?: boolean }) {
  return (
    <p className="text-sm text-muted-foreground">
      {isShort
        ? "O que faltou é o Saldo do mês só com o que já foi efetivado: as saídas passaram das entradas."
        : "O que sobrou é o Saldo do mês só com o que já foi efetivado: as entradas menos as saídas."}{" "}
      Não é o saldo do banco: a compra no cartão só conta quando a fatura é paga.
    </p>
  );
}

function IncomeCardSkeleton() {
  return (
    <Card className="gap-4 p-4">
      <Skeleton className="h-[180px] w-full md:h-[120px]" />
      <LeftHelp />
      <div className="border-t pt-4">
        <Skeleton className="h-11 w-full md:h-6" />
      </div>
    </Card>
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
      title={chartTitle}
      help={totalsHelp}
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
      <IncomeCardSkeleton />
      <RowsSkeleton />
    </div>
  );
}

function RowsSkeleton() {
  return (
    <Delayed>
      <Skeleton className="h-60 w-full" />
    </Delayed>
  );
}

function ChartSkeleton() {
  return <Skeleton className="h-[200px] w-full md:h-[260px]" />;
}
