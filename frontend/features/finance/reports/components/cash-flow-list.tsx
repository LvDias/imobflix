"use client";

import Link from "next/link";
import { useId, useState } from "react";
import { ChevronDown } from "lucide-react";
import { cn } from "cn";
import { Money } from "@/components/shared/money-text";
import { useFinanceAddress } from "@/features/finance/shared/components/use-finance-address";
import { capitalize, currentPeriod, monthName } from "@/features/finance/shared/periods";
import type { CashFlow, Statement, Totals } from "../api/use-reports";
import { detailLines } from "../statement-lines";
import { OpeningBalanceNote } from "./opening-balance-note";

export function CashFlowList({ data, part }: { data: CashFlow; part: keyof Totals }) {
  const id = useId();
  const { href } = useFinanceAddress();
  const today = currentPeriod("month");
  const { year, amount } = data.opening_balance;

  return (
    <section aria-labelledby={id} className="space-y-2">
      <h2 id={id} className="text-base font-semibold">
        Mês a mês
      </h2>
      <div className="border-b pb-3 text-sm">
        <p className="flex justify-between gap-4 large-text:flex-wrap">
          Saldo inicial <Money cents={amount[part]} />
        </p>
        <OpeningBalanceNote balance={data.opening_balance} />
      </div>
      <ul>
        {data.months.map(({ month, statement }) => {
          const name = monthName(month);
          const isCurrent = year === today.year && month === today.month;
          return (
            <PeriodRow
              key={`${year}-${month}`}
              title={capitalize(name)}
              isCurrent={isCurrent}
              balanceLabel="Saldo do mês"
              statement={statement}
              part={part}
            >
              <Link
                href={href("/financeiro", { ano: String(year), mes: String(month) })}
                className="inline-flex min-h-11 items-center text-primary underline underline-offset-4"
              >
                Ver resumo de {name}
              </Link>
            </PeriodRow>
          );
        })}
        <PeriodRow title="Total do ano" balanceLabel="Saldo do ano" statement={data.year} part={part} />
      </ul>
    </section>
  );
}

function PeriodRow({
  title,
  isCurrent = false,
  balanceLabel,
  statement,
  part,
  children,
}: {
  title: string;
  isCurrent?: boolean;
  balanceLabel: string;
  statement: Statement;
  part: keyof Totals;
  children?: React.ReactNode;
}) {
  const id = useId();
  const [open, setOpen] = useState(isCurrent);
  return (
    <li className="border-b text-sm">
      <button
        type="button"
        aria-expanded={open}
        aria-controls={open ? id : undefined}
        onClick={() => setOpen(!open)}
        className="w-full space-y-1 py-3 text-left"
      >
        <span className="flex items-center justify-between gap-4 large-text:flex-wrap">
          <span className="font-semibold">
            {title}
            {isCurrent && <span className="font-normal text-muted-foreground"> (mês atual)</span>}
          </span>
          <ChevronDown aria-hidden className={cn("size-4 shrink-0", open && "rotate-180")} />
        </span>{" "}
        <span className="flex justify-between gap-4 large-text:flex-wrap">
          {balanceLabel} <Money cents={statement.balance[part]} />
        </span>{" "}
        <span className="flex justify-between gap-4 large-text:flex-wrap">
          Acumulado <Money cents={statement.accumulated[part]} />
        </span>
      </button>
      {open && (
        <div id={id} className="pb-3 pl-4">
          <dl>
            {detailLines.map(({ key, label, sign }) => (
              <div key={key} className="flex justify-between gap-4 py-1 large-text:flex-wrap">
                <dt>{label}</dt>
                <dd className="text-right">
                  <Money cents={statement[key][part]} sign={sign} />
                  {statement[key].settled !== statement[key][part] && (
                    <span className="block text-xs text-muted-foreground">
                      Efetivado: <Money cents={statement[key].settled} sign={sign} />
                    </span>
                  )}
                </dd>
              </div>
            ))}
          </dl>
          {children}
        </div>
      )}
    </li>
  );
}
