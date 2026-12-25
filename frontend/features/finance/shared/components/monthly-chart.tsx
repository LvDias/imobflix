"use client";

import { useEffect, useId, useRef, useState } from "react";
import { Delayed } from "@/components/shared/delayed";
import { LoadFailure } from "@/components/shared/load-failure";
import { Money } from "@/components/shared/money-text";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useMediaQuery } from "@/lib/use-media-query";
import { entryGroups } from "../amounts";
import { capitalize, monthName } from "../periods";
import type { MonthlyDrawing } from "./monthly-drawing";

export const seriesLooks = {
  income: { label: entryGroups.income.plural, color: "var(--chart-1)" },
  expense: { label: entryGroups.expense.plural, color: "var(--chart-2)" },
  accumulated: { label: "Saldo acumulado", color: "var(--chart-3)" },
};

export type SeriesName = keyof typeof seriesLooks;
export type Part = "total" | "settled";
export type MonthRow<Name extends SeriesName = SeriesName> = { month: number } & Record<Name, Record<Part, number>>;

// The library of charts is heavy, and the menu loads the pages of Financeiro ahead in every page: only who sees a chart
// downloads it. Without connection, or after a deploy, the file may not come.
function useDrawing() {
  const [Drawing, setDrawing] = useState<typeof MonthlyDrawing>();
  const [failed, setFailed] = useState(false);
  const [retrying, setRetrying] = useState(false);
  const [turn, setTurn] = useState(0);
  useEffect(() => {
    let isCurrent = true;
    async function load() {
      try {
        const { MonthlyDrawing } = await import("./monthly-drawing");
        if (isCurrent) setDrawing(() => MonthlyDrawing);
      } catch {
        if (!isCurrent) return;
        setFailed(true);
        setRetrying(false);
      }
    }
    void load();
    return () => {
      isCurrent = false;
    };
  }, [turn]);
  function retry() {
    setRetrying(true);
    setTurn((last) => last + 1);
  }
  return { Drawing, failed, retrying, retry };
}

export function MonthlyChart<Name extends SeriesName>({
  form,
  title,
  fact,
  year,
  series,
  rows,
  part = "total",
  openMonth,
  emptyText = `Sem lançamentos em ${year}.`,
  help,
}: {
  form: "bars" | "line";
  title: string;
  fact: string;
  year: number;
  series: Name[];
  rows: MonthRow<Name>[];
  part?: Part;
  openMonth?: number;
  emptyText?: string;
  /** For a chart inside a row that already has the title: what stands in its place. */
  help?: string;
}) {
  const headingId = useId();
  const headingRef = useRef<HTMLHeadingElement & HTMLParagraphElement>(null);
  const [asTable, setAsTable] = useState(false);
  const { Drawing, failed, retrying, retry } = useDrawing();
  const wide = useMediaQuery("(min-width: 768px)");
  const values = rows.flatMap((row) => series.map((name) => row[name]));
  if (values.every(({ total, settled }) => total === 0 && settled === 0)) {
    if (help) return <p className="text-sm text-muted-foreground">{emptyText}</p>;
    return (
      <section aria-labelledby={headingId} className="space-y-4">
        <h2 id={headingId} className="text-base font-semibold">
          {title}
        </h2>
        <p className="text-sm text-muted-foreground">{emptyText}</p>
      </section>
    );
  }

  const Box = help ? "div" : "section";
  return (
    <Box aria-labelledby={help ? undefined : headingId} className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        {help ? (
          <p ref={headingRef} tabIndex={-1} className="text-sm text-muted-foreground">
            {help}
          </p>
        ) : (
          <h2 ref={headingRef} tabIndex={-1} id={headingId} className="text-base font-semibold">
            {title}
          </h2>
        )}
        <Button variant="outline" className="h-11 md:h-9" onClick={() => setAsTable(!asTable)}>
          {asTable ? "Ver em gráfico" : "Ver em tabela"}
        </Button>
      </div>
      {asTable ? (
        <MonthTable title={title} series={series} rows={rows} wide={wide} />
      ) : (
        <div className="min-h-[200px] md:min-h-[260px]">
          {Drawing ? (
            <Drawing form={form} fact={fact} year={year} series={series} rows={rows} part={part} openMonth={openMonth} wide={wide} />
          ) : failed ? (
            <LoadFailure
              retrying={retrying}
              onRetry={() => {
                headingRef.current?.focus();
                retry();
              }}
            >
              Não foi possível abrir o gráfico. Os números estão em “Ver em tabela”.
            </LoadFailure>
          ) : (
            <Delayed>
              <div aria-busy="true">
                <span className="sr-only">Carregando o gráfico…</span>
                <Skeleton className="h-[200px] w-full md:h-[260px]" />
              </div>
            </Delayed>
          )}
        </div>
      )}
    </Box>
  );
}

function MonthTable<Name extends SeriesName>({
  title,
  series,
  rows,
  wide,
}: {
  title: string;
  series: Name[];
  rows: MonthRow<Name>[];
  wide: boolean;
}) {
  return (
    <Table>
      <caption className="sr-only">{title}</caption>
      <TableHeader>
        <TableRow>
          <TableHead scope="col" rowSpan={wide ? 2 : 1}>
            Mês
          </TableHead>
          {series.map((name) => (
            <TableHead key={name} scope={wide ? "colgroup" : "col"} colSpan={wide ? 2 : 1} className="text-right">
              {seriesLooks[name].label}
            </TableHead>
          ))}
        </TableRow>
        {wide && (
          <TableRow>
            {series.flatMap((name) => [
              <TableHead key={`${name}-total`} scope="col" className="text-right">
                Total
              </TableHead>,
              <TableHead key={`${name}-settled`} scope="col" className="text-right">
                Efetivado
              </TableHead>,
            ])}
          </TableRow>
        )}
      </TableHeader>
      <TableBody>
        {rows.map((row) => (
          <TableRow key={row.month}>
            <TableHead scope="row" className="font-normal">
              {capitalize(monthName(row.month))}
            </TableHead>
            {series.flatMap((name) => {
              const { total, settled } = row[name];
              if (!wide) {
                return (
                  <TableCell key={name} className="text-right whitespace-normal">
                    <Money cents={total} />
                    <span className="block text-xs text-muted-foreground">
                      Efetivado: <Money cents={settled} />
                    </span>
                  </TableCell>
                );
              }
              return [
                <TableCell key={`${name}-total`} className="text-right">
                  <Money cents={total} />
                </TableCell>,
                <TableCell key={`${name}-settled`} className="text-right">
                  <Money cents={settled} />
                </TableCell>,
              ];
            })}
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}
