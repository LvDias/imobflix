"use client";

import Link from "next/link";
import { Money } from "@/components/shared/money-text";
import { TableBody, TableCell, TableFooter, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useFinanceAddress } from "@/features/finance/shared/components/use-finance-address";
import { capitalize, currentPeriod, monthName } from "@/features/finance/shared/periods";
import type { CashFlow, Statement, Totals } from "../api/use-reports";
import { detailLines, type StatementLine } from "../statement-lines";
import { OpeningBalanceNote } from "./opening-balance-note";

const columns: StatementLine[] = [
  { key: "balance", label: "Saldo do mês" },
  { key: "accumulated", label: "Acumulado" },
  ...detailLines,
];

const fixedClass = "sticky left-0 z-10 bg-background";

export function CashFlowTable({ data, part }: { data: CashFlow; part: keyof Totals }) {
  const { href } = useFinanceAddress();
  const today = currentPeriod("month");
  const { year } = data.opening_balance;
  const title = `Fluxo de caixa de ${year}`;
  const cells = (statement: Statement) =>
    columns.map(({ key, sign }) => (
      <TableCell key={key} className="text-right">
        <Money cents={statement[key][part]} sign={sign} />
      </TableCell>
    ));

  return (
    <div role="region" aria-label={title} tabIndex={0} className="relative overflow-x-auto focus-visible:-outline-offset-2">
      <table className="w-full text-sm">
        <caption className="caption-top pb-2 text-left text-muted-foreground">
          {title}: {part === "settled" ? "só o que foi efetivado." : "total, com o efetivado e o que está aguardando."}
        </caption>
        <TableHeader>
          <TableRow>
            <TableHead scope="col" className={fixedClass}>
              Mês
            </TableHead>
            {columns.map(({ key, label }) => (
              <TableHead key={key} scope="col" className="text-right">
                {label}
              </TableHead>
            ))}
          </TableRow>
        </TableHeader>
        <TableBody>
          <TableRow>
            <TableHead scope="row" className={fixedClass}>
              Saldo inicial
            </TableHead>
            <TableCell />
            <TableCell className="text-right">
              <Money cents={data.opening_balance.amount[part]} />
            </TableCell>
            <TableCell colSpan={detailLines.length}>
              <OpeningBalanceNote balance={data.opening_balance} />
            </TableCell>
          </TableRow>
          {data.months.map(({ month, statement }) => (
            <TableRow key={month}>
              <TableHead scope="row" className={`${fixedClass} font-normal`}>
                <Link
                  href={href("/financeiro", { ano: String(year), mes: String(month) })}
                  className="inline-flex min-h-6 items-center text-primary underline underline-offset-4"
                >
                  {capitalize(monthName(month))}
                  <span className="sr-only">, ver resumo</span>
                </Link>
                {year === today.year && month === today.month && (
                  <span className="block pb-1 text-xs text-muted-foreground"> (mês atual)</span>
                )}
              </TableHead>
              {cells(statement)}
            </TableRow>
          ))}
        </TableBody>
        <TableFooter>
          <TableRow>
            <TableHead scope="row" className={fixedClass}>
              Total do ano
            </TableHead>
            {cells(data.year)}
          </TableRow>
        </TableFooter>
      </table>
    </div>
  );
}
