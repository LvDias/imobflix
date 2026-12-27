import { Area, Bar, CartesianGrid, ComposedChart, Line, XAxis, YAxis } from "recharts";
import { ChartContainer, ChartLegend, ChartLegendContent, ChartTooltip } from "@/components/ui/chart";
import type { Numbers } from "../api/use-dashboard";
import type { Chart } from "../catalog";
import { isAlone, type Unit } from "../texts";
import { Amount } from "./amount";

const short = new Intl.NumberFormat("pt-BR", { notation: "compact", maximumFractionDigits: 1 });

export type MonthProps = {
  chart: Chart;
  rows: NonNullable<Numbers["rows"]>;
  columns: Numbers["columns"];
  colors: string[];
  unit: Unit;
  fact: string;
};

// Only through import(): it brings the library of charts.
export function MonthDrawing({ chart, rows, columns, colors, unit, fact, wide, isLargeText }: MonthProps & { wide: boolean; isLargeText: boolean }) {
  const config = Object.fromEntries(columns.map(({ label }, index) => [`value${index}`, { label, color: colors[index] }]));
  const data = rows.map(({ key, values }) => ({ key, ...Object.fromEntries(values.map((value, index) => [`value${index}`, value])) }));
  const rowOf = (key: unknown) => rows.find((row) => row.key === key);
  return (
    <ChartContainer config={config} className="absolute inset-0 aspect-auto">
      <ComposedChart
        accessibilityLayer
        role="img"
        aria-label={fact}
        data={data}
        barGap={2}
        margin={{ top: 8, right: 4, bottom: 0, left: 8 }}
      >
        <CartesianGrid vertical={false} />
        <XAxis
          dataKey="key"
          // With large text on a phone twelve letters do not fit: then every second month, or every third.
          interval="equidistantPreserveStart"
          minTickGap={2}
          tickSize={2}
          tickLine={false}
          axisLine={false}
          tick={{ fill: "var(--muted-foreground)" }}
          tickFormatter={(key) => rowOf(key)?.label.slice(0, wide ? 3 : 1) ?? ""}
        />
        <YAxis
          // The library measures the text before its font may have come, and on a phone with large text the amounts take the room
          // of the months: there they are in "Ver em tabela" and at the touch of a month.
          hide={isLargeText}
          width="auto"
          tick={{ fill: "var(--muted-foreground)" }}
          tickLine={false}
          axisLine={false}
          allowDecimals={false}
          tickFormatter={(value: number) => short.format(unit === "cents" ? value / 100 : value)}
        />
        <ChartTooltip
          isAnimationActive={false}
          content={({ active, label }) => {
            const row = active && rowOf(label);
            return row ? (
              <div className="space-y-1.5 rounded-lg border bg-popover px-3 py-2 text-xs text-popover-foreground shadow-md">
                <p className="font-semibold">{row.label}</p>
                {columns.map(({ label: name }, index) => (
                  <p key={name} className="flex items-center gap-1.5">
                    <span aria-hidden className="size-2 rounded-[2px]" style={{ background: colors[index] }} />
                    {name}: <Amount value={row.values[index]} unit={unit} />
                  </p>
                ))}
              </div>
            ) : null;
          }}
        />
        {columns.length > 1 && (
          <ChartLegend verticalAlign="top" itemSorter={null} content={<ChartLegendContent className="text-muted-foreground" />} />
        )}
        {columns.map(({ label }, index) => {
          const shared = { dataKey: `value${index}`, isAnimationActive: false };
          const stroke = { stroke: colors[index], strokeWidth: 2, activeDot: { r: 4 } };
          const dot = ({ index: place, cx, cy }: { index: number; cx?: number | string; cy?: number | string }) => (
            <g key={place}>{isAlone(rows, place, index) && <circle cx={cx} cy={cy} r={4} fill={colors[index]} />}</g>
          );
          if (chart === "line") return <Line key={label} {...shared} {...stroke} dot={dot} />;
          if (chart === "area") return <Area key={label} {...shared} {...stroke} fill={colors[index]} fillOpacity={0.15} dot={dot} />;
          return <Bar key={label} {...shared} fill={colors[index]} maxBarSize={24} radius={[4, 4, 0, 0]} />;
        })}
      </ComposedChart>
    </ChartContainer>
  );
}
