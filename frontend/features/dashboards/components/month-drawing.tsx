import { cn } from "cn";
import { Bar, BarChart, CartesianGrid, XAxis, YAxis } from "recharts";
import { ChartContainer, ChartLegend, ChartLegendContent, ChartTooltip } from "@/components/ui/chart";
import type { Numbers } from "../api/use-dashboard";
import type { Unit } from "../texts";
import { Amount } from "./amount";

const short = new Intl.NumberFormat("pt-BR", { notation: "compact", maximumFractionDigits: 1 });

export type MonthProps = {
  rows: NonNullable<Numbers["rows"]>;
  columns: Numbers["columns"];
  colors: string[];
  unit: Unit;
  fact: string;
  tall: boolean;
};

// Only through import(): it brings the library of charts.
export function MonthDrawing({ rows, columns, colors, unit, fact, tall, wide }: MonthProps & { wide: boolean }) {
  const config = Object.fromEntries(columns.map(({ label }, index) => [`value${index}`, { label, color: colors[index] }]));
  const data = rows.map(({ key, values }) => ({ key, ...Object.fromEntries(values.map((value, index) => [`value${index}`, value])) }));
  const rowOf = (key: unknown) => rows.find((row) => row.key === key);
  return (
    <ChartContainer config={config} className={cn("aspect-auto w-full", tall ? "h-[360px]" : "h-[220px]")}>
      <BarChart
        accessibilityLayer
        role="img"
        aria-label={fact}
        data={data}
        barGap={2}
        margin={{ top: 8, right: 4, bottom: 0, left: 0 }}
      >
        <CartesianGrid vertical={false} />
        <XAxis
          dataKey="key"
          interval={0}
          tickLine={false}
          axisLine={false}
          tick={{ fill: "var(--muted-foreground)" }}
          tickFormatter={(key) => rowOf(key)?.label.slice(0, wide ? 3 : 1) ?? ""}
        />
        <YAxis
          width={unit === "cents" ? 60 : 32}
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
        {columns.map(({ label }, index) => (
          <Bar key={label} dataKey={`value${index}`} fill={colors[index]} maxBarSize={24} radius={[4, 4, 0, 0]} isAnimationActive={false} />
        ))}
      </BarChart>
    </ChartContainer>
  );
}
