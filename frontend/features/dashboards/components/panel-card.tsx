import { useId } from "react";
import { CircleAlert, Lock } from "lucide-react";
import { cn } from "cn";
import { Delayed } from "@/components/shared/delayed";
import { Skeleton } from "@/components/ui/skeleton";
import type { Result } from "@/lib/formula/panel";
import type { Numbers } from "../api/use-dashboard";
import type { NumbersCard, PanelCard } from "../ready-panel";
import { failed, monthBefore, noAccess, partial, periodText, spoken } from "../texts";
import { Amount } from "./amount";
import { MonthChart } from "./month-chart";
import { Donut, PartBars } from "./parts";

export function PanelCardBox({
  card,
  numbers,
  result,
  isReading,
}: {
  card: PanelCard;
  numbers?: Numbers;
  result?: Result;
  isReading: boolean;
}) {
  const id = useId();
  return (
    <section
      aria-labelledby={id}
      className={cn("flex min-w-0 flex-col gap-3 rounded-xl border bg-card p-4 text-card-foreground", card.width === 2 && "md:col-span-2")}
    >
      <div>
        <h2 id={id} className="text-sm font-semibold wrap-anywhere">
          {card.title}
        </h2>
        {numbers?.state === "ok" && <p className="text-xs text-muted-foreground first-letter:uppercase">{periodText(numbers)}</p>}
      </div>
      {"formula" in card ? (
        result && <FormulaResult result={result} />
      ) : isReading ? (
        <Waiting className={card.chart === "number" ? "h-9 w-32" : "h-[220px] w-full"} />
      ) : (
        <CardNumbers card={card} numbers={numbers} />
      )}
    </section>
  );
}

const Waiting = ({ className }: { className: string }) => (
  <Delayed>
    <Skeleton className={className} />
  </Delayed>
);

function Unread({ icon: Icon, children }: { icon: typeof Lock; children: React.ReactNode }) {
  return (
    <p className="flex items-start gap-2 text-sm text-muted-foreground">
      <Icon aria-hidden className="mt-0.5 size-4 shrink-0" />
      <span className="min-w-0 wrap-anywhere">{children}</span>
    </p>
  );
}

const bigNumber = "text-2xl font-semibold tabular-nums";

function CardNumbers({ card, numbers }: { card: NumbersCard; numbers?: Numbers }) {
  if (numbers?.state === "no_access") return <Unread icon={Lock}>{noAccess}</Unread>;
  const main = numbers?.columns[0];
  if (numbers?.state !== "ok" || !main || !numbers.unit) return <Unread icon={CircleAlert}>{failed}</Unread>;
  const { unit, rows, columns, from } = numbers;
  const note = !numbers.covers_everything && <p className="text-xs text-muted-foreground">{partial}</p>;

  if (card.chart === "number") {
    return (
      <div>
        <p className={bigNumber}>
          <Amount value={main.total} unit={unit} />
        </p>
        {from && typeof main.previous_total === "number" && (
          <p className="text-xs text-muted-foreground">
            Em {monthBefore(from)}: <Amount value={main.previous_total} unit={unit} />
          </p>
        )}
        {note}
      </div>
    );
  }
  const isEmpty = !rows?.some(({ values }) => values.some(Boolean));
  if (!rows || isEmpty) {
    const period = periodText(numbers);
    return (
      <>
        <p className="text-sm text-muted-foreground">
          {card.empty} {from ? `em ${period}` : period}.
        </p>
        {note}
      </>
    );
  }
  return (
    <>
      {card.chart === "donut" ? (
        <Donut rows={rows} unit={unit} total={main.total ?? 0} />
      ) : card.asked.group_by === "month" ? (
        <MonthChart
          title={card.title}
          rows={rows}
          columns={columns}
          colors={card.colors}
          unit={unit}
          fact={`${card.title} em ${periodText(numbers)}. ${highest({ rows, columns, unit })}`}
        />
      ) : (
        <PartBars rows={rows} unit={unit} color={card.colors[0]} />
      )}
      {note}
    </>
  );
}

function highest({ rows, columns, unit }: { rows: NonNullable<Numbers["rows"]>; columns: Numbers["columns"]; unit: NonNullable<Numbers["unit"]> }) {
  return columns
    .map(({ label }, index) => {
      const best = rows.reduce((top, row) => ((row.values[index] ?? 0) > (top.values[index] ?? 0) ? row : top));
      return `${label}: o maior mês foi ${best.label.toLowerCase()}, com ${spoken(best.values[index] ?? 0, unit)}.`;
    })
    .join(" ");
}

function FormulaResult({ result }: { result: Result }) {
  if (result.state === "loading") return <Waiting className="h-9 w-32" />;
  if (result.state !== "ready") return <Unread icon={result.state === "denied" ? Lock : CircleAlert}>{result.message}</Unread>;
  const { value, isPartial, notes } = result;
  return (
    <div>
      <p className={cn(bigNumber, "wrap-anywhere")}>
        {"text" in value ? (
          value.text
        ) : value.unit === "money" ? (
          <Amount value={value.units} unit="cents" />
        ) : (
          `${(value.units / 100).toLocaleString("pt-BR").replace("-", "−")}${value.unit === "percent" ? "%" : ""}`
        )}
      </p>
      {[...notes, ...(isPartial ? [partial] : [])].map((note) => (
        <p key={note} className="text-xs text-muted-foreground">
          {note}
        </p>
      ))}
    </div>
  );
}
