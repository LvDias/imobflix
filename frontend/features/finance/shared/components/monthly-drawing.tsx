import { Bar, BarChart, CartesianGrid, Line, LineChart, ReferenceLine, XAxis, YAxis } from "recharts";
import { Money } from "@/components/shared/money-text";
import { ChartContainer, ChartLegend, ChartLegendContent, ChartTooltip } from "@/components/ui/chart";
import { formatShortMoney } from "../amounts";
import { capitalize, monthName } from "../periods";
import { seriesLooks, type MonthRow, type Part, type SeriesName } from "./monthly-chart";

// Only through import(): it brings the library of charts.
export function MonthlyDrawing<Name extends SeriesName>({
  form,
  fact,
  year,
  series,
  rows,
  part,
  openMonth,
  wide,
}: {
  form: "bars" | "line";
  fact: string;
  year: number;
  series: Name[];
  rows: MonthRow<Name>[];
  part: Part;
  openMonth?: number;
  wide: boolean;
}) {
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
          {rows.some((row) => series.some((name) => row[name][part] < 0)) && (
            <ReferenceLine y={0} ifOverflow="extendDomain" stroke="var(--input)" />
          )}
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
