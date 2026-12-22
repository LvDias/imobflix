"use client";

import { useId, useState } from "react";
import { Bar, BarChart, CartesianGrid, Line, LineChart, ReferenceLine, XAxis, YAxis } from "recharts";
import { Money } from "@/components/shared/money-text";
import { Button } from "@/components/ui/button";
import { ChartContainer, ChartLegend, ChartLegendContent, ChartTooltip } from "@/components/ui/chart";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useMediaQuery } from "@/lib/use-media-query";
import { entryGroups, formatShortMoney } from "../amounts";
import { capitalize, monthName } from "../periods";

const seriesLooks = {
  income: { label: entryGroups.income.plural, color: "var(--chart-1)" },
  expense: { label: entryGroups.expense.plural, color: "var(--chart-2)" },
  accumulated: { label: "Saldo acumulado", color: "var(--chart-3)" },
};

type SeriesName = keyof typeof seriesLooks;
type Part = "total" | "settled";
export type MonthRow<Name extends SeriesName = SeriesName> = { month: number } & Record<Name, Record<Part, number>>;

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
}) {
  const headingId = useId();
  const [asTable, setAsTable] = useState(false);
  const wide = useMediaQuery("(min-width: 768px)");
  const values = rows.flatMap((row) => series.map((name) => row[name]));
  if (values.every(({ total, settled }) => total === 0 && settled === 0)) {
    return (
      <section aria-labelledby={headingId} className="space-y-4">
        <h2 id={headingId} className="text-base font-semibold">
          {title}
        </h2>
        <p className="text-sm text-muted-foreground">{emptyText}</p>
      </section>
    );
  }

  const data = rows.map((row) => ({
    month: row.month,
    ...Object.fromEntries(series.map((name) => [name, row[name][part]])),
  }));
  const root = {
    accessibilityLayer: true,
    data,
    role: "img",
    "aria-label": fact,
    margin: { top: 8, right: 16, bottom: 0, left: 0 },
  };
  const axes = (
    <>
      <CartesianGrid vertical={false} />
      <XAxis
        dataKey="month"
        interval={0}
        tickLine={false}
        axisLine={false}
        tick={({ x, y, payload }) => {
          const month = Number(payload.value);
          const name = monthName(month);
          const open = month === openMonth;
          return (
            <text
              x={x}
              y={y}
              dy={12}
              textAnchor="middle"
              fontWeight={open ? 600 : 400}
              className={open ? "fill-foreground" : "fill-muted-foreground"}
            >
              {wide ? name.slice(0, 3) : name.charAt(0).toUpperCase()}
            </text>
          );
        }}
      />
      <YAxis
        width={90}
        tick={{ fill: "var(--muted-foreground)" }}
        tickLine={false}
        axisLine={false}
        allowDecimals={false}
        tickFormatter={(cents: number) => formatShortMoney(cents)}
      />
      <ChartTooltip
        isAnimationActive={false}
        content={({ active, label }) => {
          const row = active && rows.find(({ month }) => month === label);
          return row ? <MonthTooltip row={row} series={series} year={year} /> : null;
        }}
      />
      {series.length > 1 && (
        <ChartLegend verticalAlign="top" itemSorter={null} content={<ChartLegendContent className="text-muted-foreground" />} />
      )}
    </>
  );

  return (
    <section aria-labelledby={headingId} className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2 id={headingId} className="text-base font-semibold">
          {title}
        </h2>
        <Button variant="outline" className="h-11 md:h-9" onClick={() => setAsTable(!asTable)}>
          {asTable ? "Ver em gráfico" : "Ver em tabela"}
        </Button>
      </div>
      {asTable ? (
        <MonthTable title={title} series={series} rows={rows} wide={wide} />
      ) : (
        <ChartContainer config={seriesLooks} className="aspect-auto h-[200px] w-full md:h-[260px]">
          {form === "bars" ? (
            <BarChart {...root} barGap={2}>
              {axes}
              {series.map((name) => (
                <Bar
                  key={name}
                  dataKey={name}
                  fill={seriesLooks[name].color}
                  maxBarSize={24}
                  radius={[4, 4, 0, 0]}
                  isAnimationActive={false}
                />
              ))}
            </BarChart>
          ) : (
            <LineChart {...root}>
              {axes}
              {values.some((value) => value[part] < 0) && <ReferenceLine y={0} ifOverflow="extendDomain" stroke="var(--input)" />}
              {series.map((name) => (
                <Line
                  key={name}
                  dataKey={name}
                  stroke={seriesLooks[name].color}
                  strokeWidth={2}
                  dot={false}
                  activeDot={{ r: 4 }}
                  isAnimationActive={false}
                />
              ))}
            </LineChart>
          )}
        </ChartContainer>
      )}
    </section>
  );
}

function MonthTooltip<Name extends SeriesName>({
  row,
  series,
  year,
}: {
  row: MonthRow<Name>;
  series: Name[];
  year: number;
}) {
  return (
    <div className="space-y-1.5 rounded-lg border bg-popover px-3 py-2 text-xs text-popover-foreground shadow-md">
      <p className="font-semibold">
        {capitalize(monthName(row.month))} de {year}
      </p>
      {series.map((name) => (
        <div key={name}>
          <p className="flex items-center gap-1.5">
            <span aria-hidden className="size-2 rounded-[2px]" style={{ background: seriesLooks[name].color }} />
            {seriesLooks[name].label}
          </p>
          <p>
            Total: <Money cents={row[name].total} />
          </p>
          <p className="text-muted-foreground">
            Efetivado: <Money cents={row[name].settled} />
          </p>
        </div>
      ))}
    </div>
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
