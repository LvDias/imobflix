"use client";

import { useId } from "react";
import Link from "next/link";
import { Download } from "lucide-react";
import { parseAsStringLiteral, useQueryState } from "nuqs";
import { formatMoney } from "@/components/shared/money";
import { RadioField } from "@/components/shared/radio-field";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import type { Book } from "@/features/finance/shared/api/use-books";
import { FinanceBlock } from "@/features/finance/shared/components/finance-block";
import { FinancePage } from "@/features/finance/shared/components/finance-page";
import { ImportLink } from "@/features/finance/shared/components/import-link";
import { MonthlyChart } from "@/features/finance/shared/components/monthly-chart";
import { useFinanceAddress } from "@/features/finance/shared/components/use-finance-address";
import { csvName, downloadCsv } from "@/lib/formula/csv";
import { useMediaQuery } from "@/lib/use-media-query";
import { useCashFlow, type CashFlow, type Totals } from "../api/use-reports";
import { cashFlowFile } from "../cash-flow-file";
import { detailLines, totalAndSettled } from "../statement-lines";
import { CashFlowList } from "./cash-flow-list";
import { CashFlowTable } from "./cash-flow-table";

export function CashFlowPage() {
  return (
    <FinancePage title="Fluxo de caixa" period="year" skeleton={<CashFlowSkeleton />}>
      {({ book, period }) => <CashFlowContent book={book} year={period.year} />}
    </FinancePage>
  );
}

function CashFlowContent({ book, year }: { book: Book; year: number }) {
  const query = useCashFlow(book.id, year);
  const wide = useMediaQuery("(min-width: 768px)");
  const [shown, setShown] = useQueryState("valores", parseAsStringLiteral(["efetivado"]));
  const part = shown ? "settled" : "counted";

  return (
    <FinanceBlock query={query} errorText="Não foi possível carregar o fluxo de caixa." skeleton={<CashFlowSkeleton />}>
      {(data) => (
        <div className="space-y-6">
          <AccumulatedChart data={data} part={part} />
          <div className="flex flex-wrap items-end justify-between gap-4">
            <RadioField
              legend="Mostrar"
              className="flex flex-wrap gap-x-6 gap-y-0"
              value={shown ?? "total"}
              onValueChange={(value) => void setShown(value === "efetivado" ? value : null)}
              options={[
                { value: "total", label: "Total" },
                { value: "efetivado", label: "Só efetivado" },
              ]}
            />
            <Button
              variant="outline"
              className="h-11 md:h-9"
              onClick={() =>
                downloadCsv(csvName(`Fluxo de caixa de ${data.opening_balance.year}`), cashFlowFile(data, part, book.name))
              }
            >
              <Download aria-hidden />
              Baixar em planilha
            </Button>
          </div>
          {wide ? <CashFlowTable data={data} part={part} /> : <CashFlowList data={data} part={part} />}
        </div>
      )}
    </FinanceBlock>
  );
}

const inWords = (cents: number) => `${cents < 0 ? "menos " : ""}R$ ${formatMoney(Math.abs(cents))}`;

function AccumulatedChart({ data, part }: { data: CashFlow; part: keyof Totals }) {
  const id = useId();
  const { href } = useFinanceAddress();
  const { year, amount } = data.opening_balance;
  const title = `Saldo acumulado em ${year}`;
  const hasEntries = data.months.some(({ statement }) => detailLines.some(({ key }) => statement[key].counted !== 0));
  return (
    <div className="space-y-4">
      {hasEntries ? (
        <MonthlyChart
          form="line"
          title={title}
          fact={`${title}. Começa o ano em ${inWords(amount[part])} e termina em ${inWords(data.year.accumulated[part])}.`}
          year={year}
          series={["accumulated"]}
          rows={data.months.map(({ month, statement }) => ({ month, accumulated: totalAndSettled(statement.accumulated) }))}
          part={part === "settled" ? "settled" : "total"}
        />
      ) : (
        <section aria-labelledby={id} className="space-y-4">
          <h2 id={id} className="text-base font-semibold">
            {title}
          </h2>
          <p className="text-sm text-muted-foreground">Sem lançamentos em {year}.</p>
          <div className="flex flex-wrap gap-2">
            <Button asChild variant="outline" className="h-11 md:h-9">
              <Link href={href("/financeiro/lancamentos", { novo: "1" })}>Novo lançamento</Link>
            </Button>
            <ImportLink />
          </div>
        </section>
      )}
      <p className="text-sm text-muted-foreground">
        Só entra o que já é lançamento. Cobranças ainda não pagas e comissões a revisar não aparecem aqui.
      </p>
    </div>
  );
}

function CashFlowSkeleton() {
  return (
    <div className="space-y-6">
      <Skeleton className="h-[200px] w-full md:h-[260px]" />
      <div className="space-y-2">
        {Array.from({ length: 12 }, (_, index) => (
          <Skeleton key={index} className="h-10 w-full" />
        ))}
      </div>
    </div>
  );
}
