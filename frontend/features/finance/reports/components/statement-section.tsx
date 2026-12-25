"use client";

import { cn } from "cn";
import { Money } from "@/components/shared/money-text";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { entryGroups } from "@/features/finance/shared/amounts";
import { useFinanceAddress } from "@/features/finance/shared/components/use-finance-address";
import { wholeYear } from "@/features/finance/shared/periods";
import { useMediaQuery } from "@/lib/use-media-query";
import type { OpeningBalance, Statement, Totals } from "../api/use-reports";
import { detailLines, type StatementLine } from "../statement-lines";
import { AmountLink } from "./amount-link";
import { OpeningBalanceNote } from "./opening-balance-note";

// With nothing in them, they are said in one line.
const mayBeStill = new Set<keyof Statement>(["investment", "redemption", "contribution", "withdrawal"]);

type Row = Omit<StatementLine, "key"> & {
  key: string;
  totals: Totals;
  help?: React.ReactNode;
  leadsTo?: "entries" | "cash-flow";
};

// Inside a row that has the title.
export function StatementLines({
  title,
  year,
  month,
  statement,
  opening,
}: {
  title: string;
  year: number;
  month?: number;
  statement: Statement;
  opening: OpeningBalance;
}) {
  const wide = useMediaQuery("(min-width: 768px)");
  const { href } = useFinanceAddress();
  const still = detailLines.filter(({ key }) => mayBeStill.has(key) && !statement[key].counted && !statement[key].settled);
  const rows: Row[] = [
    ...detailLines.filter((line) => !still.includes(line)).map((line) => ({
      ...line,
      totals: statement[line.key],
      help: line.key === "result" ? "Receitas menos gastos." : undefined,
      leadsTo: "entries" as const,
    })),
    {
      key: "balance",
      label: month ? "Saldo do mês" : "Saldo do ano",
      totals: statement.balance,
      help: "Resultado, menos investimentos e retiradas, mais resgates e aportes.",
      leadsTo: "entries",
    },
    ...(!month
      ? [{ key: "opening", label: "Saldo inicial", totals: opening.amount, help: <OpeningBalanceNote balance={opening} /> }]
      : []),
    {
      key: "accumulated",
      label: month ? "Saldo acumulado" : "Saldo no fim do ano",
      totals: statement.accumulated,
      help: month ? (
        <>
          Saldo inicial de {year} mais o saldo de cada mês até aqui.{" "}
          {/* Who opens only the month would take it for the money that there is. */}
          {opening.source === "zero" && <OpeningBalanceNote balance={opening} />}
        </>
      ) : (
        "Saldo inicial mais o saldo do ano."
      ),
      leadsTo: "cash-flow",
    },
  ];

  const amount = ({ label, sign, groups, totals, leadsTo }: Row, part: "total" | "efetivado") => {
    const settled = part === "efetivado";
    const money = { cents: settled ? totals.settled : totals.counted, sign };
    if (!leadsTo) return <Money {...money} />;
    if (leadsTo === "cash-flow") {
      const path = href("/financeiro/fluxo-de-caixa", { ano: String(year), valores: settled ? "efetivado" : null });
      return <AmountLink {...money} label={label} part={part} target="ver fluxo de caixa" href={path} />;
    }
    const path = href("/financeiro/lancamentos", {
      ano: String(year),
      mes: month ? String(month) : wholeYear,
      grupo: groups ? groups.map((group) => entryGroups[group].slug).join(",") : null,
      situacao: settled ? "efetivado" : "contados",
    });
    return <AmountLink {...money} label={label} part={part} href={path} />;
  };

  const isSum = ({ key }: Row) => key === "result" || key === "balance" || key === "accumulated";
  const hasRule = ({ key }: Row) => key === "result" || key === "balance";
  const help = (row: Row) =>
    row.help && <span className="block text-sm font-normal whitespace-normal text-muted-foreground">{row.help}</span>;

  return (
    <div className="max-w-3xl space-y-2">
      {wide ? (
        <Table>
          <caption className="sr-only">{title}</caption>
          <TableHeader>
            <TableRow>
              <TableHead scope="col">Linha</TableHead>
              <TableHead scope="col" className="text-right">
                Total
              </TableHead>
              <TableHead scope="col" className="text-right">
                Efetivado
              </TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.map((row) => (
              <TableRow key={row.key} className={cn("border-0", isSum(row) && "font-semibold", hasRule(row) && "border-t")}>
                <TableHead scope="row" abbr={row.label} className={cn("h-auto py-2", !isSum(row) && "font-normal")}>
                  <span className="leading-6">{row.label}</span>
                  {help(row)}
                </TableHead>
                <TableCell className="text-right align-top">{amount(row, "total")}</TableCell>
                <TableCell className="text-right align-top">{amount(row, "efetivado")}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      ) : (
        <dl>
          {rows.map((row) => (
            <div
              key={row.key}
              className={cn("flex justify-between gap-4 py-2 text-sm large-text:flex-wrap", isSum(row) && "font-semibold", hasRule(row) && "border-t")}
            >
              <dt className="min-w-0">
                <span className="leading-6">{row.label}</span>
                {help(row)}
              </dt>
              <dd className="shrink-0 text-right large-text:shrink">
                {amount(row, "total")}
                <span className="block text-xs font-normal text-muted-foreground">Efetivado: {amount(row, "efetivado")}</span>
              </dd>
            </div>
          ))}
        </dl>
      )}
      {still.length > 0 && (
        <p className="text-sm text-muted-foreground">Sem movimento: {still.map(({ label }) => label).join(", ")}.</p>
      )}
    </div>
  );
}
