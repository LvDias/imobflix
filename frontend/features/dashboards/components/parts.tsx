import type { Numbers } from "../api/use-dashboard";
import { share, type Unit } from "../texts";
import { Amount } from "./amount";

type Rows = NonNullable<Numbers["rows"]>;
type Props = { rows: Rows; unit: Unit };

const valueOf = ({ values }: Rows[number]) => values[0] ?? 0;

/** One bar for each part, with its name and number written: there is nothing else to open. */
export function PartBars({ rows, unit, color }: Props & { color: string }) {
  const longest = Math.max(...rows.map((row) => Math.abs(valueOf(row))));
  return (
    <ul className="flex flex-1 flex-col justify-evenly gap-3 text-sm">
      {rows.map((row) => (
        <li key={row.key} className="space-y-1">
          <p className="flex justify-between gap-4 large-text:flex-wrap">
            <span className="min-w-0 wrap-anywhere">{row.label}</span>
            <Amount value={row.values[0]} unit={unit} />
          </p>
          <div aria-hidden className="h-2 rounded-full bg-muted">
            <div
              className="h-full rounded-full"
              style={{ width: `${longest ? (Math.abs(valueOf(row)) / longest) * 100 : 0}%`, background: color }}
            />
          </div>
        </li>
      ))}
    </ul>
  );
}

const slices = ["var(--chart-1)", "var(--chart-2)", "var(--chart-3)", "var(--chart-4)", "var(--chart-5)"];

/** The five largest parts and the rest of `total`, which covers also what did not fit in the list. */
export function Donut({ rows, unit, total }: Props & { total: number }) {
  // A ring has no place for what is below zero, nor for what has no value yet.
  if (rows.some(({ values: [value] }) => value === null || value < 0)) return <PartBars rows={rows} unit={unit} color={slices[1]} />;
  const largest = rows.filter((row) => valueOf(row) > 0).sort((a, b) => valueOf(b) - valueOf(a)).slice(0, slices.length);
  const rest = total - largest.reduce((sum, row) => sum + valueOf(row), 0);
  const parts = [
    ...largest.map((row, index) => ({ key: row.key, label: row.label, value: valueOf(row), color: slices[index] })),
    ...(rest > 0 ? [{ key: "rest", label: "Demais", value: rest, color: "var(--muted-foreground)" }] : []),
  ];
  const starts = parts.map((_, index) => parts.slice(0, index).reduce((sum, { value }) => sum + value, 0));
  const percent = (value: number) => (value / total) * 100;
  const gap = parts.length > 1 ? 0.8 : 0;
  return (
    <div className="flex flex-1 flex-wrap content-center items-center gap-x-6 gap-y-4">
      <svg aria-hidden viewBox="0 0 100 100" className="mx-auto size-36 shrink-0 -rotate-90">
        {parts.map(({ key, value, color }, index) => (
          <circle
            key={key}
            cx={50}
            cy={50}
            r={40}
            pathLength={100}
            fill="none"
            stroke={color}
            strokeWidth={18}
            strokeDasharray={`${Math.max(percent(value) - gap, 0.2)} 100`}
            strokeDashoffset={-percent(starts[index])}
          />
        ))}
      </svg>
      <ul className="min-w-0 flex-[1_1_14rem] space-y-2 text-sm">
        {parts.map(({ key, label, value, color }) => (
          <li key={key} className="flex items-start gap-2">
            <span aria-hidden className="mt-1 size-3 shrink-0 rounded-[3px]" style={{ background: color }} />
            <span className="flex min-w-0 flex-1 flex-wrap justify-between gap-x-4">
              <span className="min-w-0 wrap-anywhere">{label}</span>
              <span>
                <Amount value={value} unit={unit} /> <span className="text-muted-foreground">({share(value, total)})</span>
              </span>
            </span>
          </li>
        ))}
      </ul>
    </div>
  );
}
