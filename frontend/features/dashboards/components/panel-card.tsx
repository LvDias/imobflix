import { useId } from "react";
import { CircleAlert, Download, Lock } from "lucide-react";
import { cn } from "cn";
import { Delayed } from "@/components/shared/delayed";
import { Skeleton } from "@/components/ui/skeleton";
import { Button } from "@/components/ui/button";
import { csvName, csvOf, downloadCsv } from "@/lib/formula/csv";
import type { Result } from "@/lib/formula/panel";
import type { Numbers } from "../api/use-dashboard";
import { engineCards } from "../calculation";
import { entryOf, type Card } from "../catalog";
import { failed, highest, inPeriod, monthBefore, nameOf, noAccess, partial, periodText } from "../texts";
import { Amount } from "./amount";
import { MonthChart } from "./month-chart";
import { NumbersTable } from "./numbers-table";
import { Donut, PartBars } from "./parts";

export const panelGrid = "grid gap-4 md:grid-cols-2 xl:grid-cols-4";
const spans: Record<number, string> = {
  2: "md:col-span-2",
  3: "md:col-span-2 xl:col-span-3",
  4: "md:col-span-2 xl:col-span-4",
};

export function PanelCardBox({
  card,
  books,
  numbers,
  result,
  isReading,
  tools,
  lifted = false,
  target = false,
  children,
}: {
  card: Card;
  // More than one: the card says of which it is.
  books: { id: string; name: string }[];
  numbers?: Numbers;
  result?: Result;
  isReading: boolean;
  // While the person edits. The card then takes the focus of what was done to it.
  tools?: React.ReactNode;
  lifted?: boolean;
  target?: boolean;
  // In place of the numbers.
  children?: React.ReactNode;
}) {
  const id = useId();
  const book = books.length > 1 && books.find((each) => each.id === card.filter?.book_id)?.name;
  const period = numbers?.state === "ok" && periodText(numbers, card);
  // Resumo, in Financeiro, has numbers with these names that also add what is still pending.
  const settled = period && card.source === "finance_results" && "efetivado";
  const hasFile = !tools && (card.kind === "formula" ? result?.state === "ready" : card.kind === "numbers" && !isReading && numbers?.state === "ok");
  // Written at the click, from what is on the screen, and kept nowhere.
  function download() {
    const said = [period && `Período: ${period}.`, settled && "Só o efetivado.", book && `Livro: ${book}`, numbers?.counted && countedText[numbers.counted]].filter(
      (note) => typeof note === "string",
    );
    const file = csvOf(engineCards([card], numbers && [numbers])[0], result, said);
    if (file) downloadCsv(csvName(nameOf(card)), file);
  }
  return (
    <section
      aria-labelledby={id}
      {...(tools && { "data-card": card.id, tabIndex: -1 })}
      className={cn(
        "flex min-w-0 scroll-mt-40 flex-col gap-3 rounded-xl border bg-card p-4 text-card-foreground",
        spans[card.width],
        lifted && "opacity-50",
        target && "outline-2 outline-offset-2 outline-ring",
      )}
    >
      {tools}
      <div className="flex items-start justify-between gap-2">
        <div className="min-w-0">
          <h2 id={id} className="text-sm font-semibold wrap-anywhere">
            {nameOf(card)}
          </h2>
          {(period || book) && (
            <p className="text-xs wrap-anywhere text-muted-foreground first-letter:uppercase">{[period, settled, book].filter(Boolean).join(" · ")}</p>
          )}
        </div>
        {hasFile && (
          <Button variant="ghost" size="icon" className="-my-2 -mr-2 size-11 shrink-0 text-muted-foreground md:size-9" aria-label={`Baixar em planilha: ${nameOf(card)}`} title="Baixar em planilha" onClick={download}>
            <Download aria-hidden />
          </Button>
        )}
      </div>
      {children ||
        (card.kind === "unknown" ? (
          <Unread icon={CircleAlert}>{tools ? "Esta versão não conhece este cartão. Tire-o para salvar o painel." : "Esta versão não mostra este cartão."}</Unread>
        ) : card.kind === "formula" ? (
          result && <FormulaResult result={result} />
        ) : isReading ? (
          <Waiting className={card.chart === "number" ? "h-9 w-32" : "h-[220px] w-full"} />
        ) : (
          <CardNumbers card={card} numbers={numbers} />
        ))}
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

// Of an individual account there is nothing to tell apart.
const countedText = { account: undefined, agency: "Todos os imóveis da imobiliária.", captured: "Só os imóveis em que você é o captador." };

function CardNumbers({ card, numbers }: { card: Card; numbers?: Numbers }) {
  if (numbers?.state === "no_access") return <Unread icon={Lock}>{noAccess}</Unread>;
  const main = numbers?.columns[0];
  if (numbers?.state !== "ok" || !main || !numbers.unit) return <Unread icon={CircleAlert}>{failed}</Unread>;
  const { unit, rows, columns, from } = numbers;
  const { colors, empty } = entryOf(card) ?? { colors: ["var(--chart-1)", "var(--chart-2)"], empty: "Nada para mostrar" };
  const note = (
    <>
      {Boolean(numbers.undated) && (
        <p className="text-xs text-muted-foreground">Fora desta conta: {numbers.undated} sem o dia da perda.</p>
      )}
      {!numbers.is_whole && rows && <p className="text-xs text-muted-foreground">Só as primeiras {rows.length.toLocaleString("pt-BR")} linhas.</p>}
      {numbers.counted && countedText[numbers.counted] && <p className="text-xs text-muted-foreground">{countedText[numbers.counted]}</p>}
      {!numbers.covers_everything && <p className="text-xs text-muted-foreground">{partial}</p>}
    </>
  );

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
  // Null is not zero: something is there, still without a value.
  const isEmpty = !rows?.some(({ values }) => values.some((value) => value !== 0));
  if (!rows || isEmpty) {
    return (
      <>
        <p className="text-sm text-muted-foreground">
          {empty} {inPeriod(numbers, card)}.
        </p>
        {note}
      </>
    );
  }
  return (
    <>
      {card.chart === "table" ? (
        <NumbersTable title={nameOf(card)} head={numbers.group_label ?? ""} rows={rows} columns={columns} unit={unit} />
      ) : card.chart === "donut" ? (
        <Donut rows={rows} unit={unit} total={main.total ?? 0} />
      ) : card.group_by === "month" ? (
        <MonthChart
          title={nameOf(card)}
          chart={card.chart ?? "bar"}
          tall={card.height > 2}
          rows={rows}
          columns={columns}
          colors={colors}
          unit={unit}
          fact={`${nameOf(card)}, ${periodText(numbers, card)}. ${highest({ rows, columns, unit })}`}
        />
      ) : (
        <PartBars rows={rows} unit={unit} color={colors[0]} />
      )}
      {note}
    </>
  );
}

export function FormulaResult({ result }: { result: Result }) {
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
