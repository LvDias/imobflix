import { useId } from "react";
import { CircleAlert, Download, Lock } from "lucide-react";
import { cn } from "cn";
import { Delayed } from "@/components/shared/delayed";
import { Skeleton } from "@/components/ui/skeleton";
import { Button } from "@/components/ui/button";
import { csvName, csvOf, downloadCsv } from "@/lib/formula/csv";
import type { Result } from "@/lib/formula/panel";
import { useCategories, useStages, type Numbers } from "../api/use-dashboard";
import { leastOf, type Size } from "../arrange";
import { engineCards } from "../calculation";
import { entryOf, type Card } from "../catalog";
import { creditCardGone, creditCardNotes, failed, highest, inPeriod, monthBefore, nameOf, noAccess, partial, periodText, stageGone } from "../texts";
import { Amount } from "./amount";
import { CreditCardNumbers } from "./credit-card";
import { MonthChart } from "./month-chart";
import { NumbersTable } from "./numbers-table";
import { Donut, PartBars } from "./parts";

// Twelve columns, and lines of 1.5rem that with the gap make the step of `arrange.ts`. They grow with what is in a card, so
// that nothing is cut. The phone has one column: twelve gaps alone would be wider than it.
export const panelGrid = "relative grid auto-rows-[minmax(1.5rem,auto)] gap-4 md:grid-cols-12";
export const placeClass = "[grid-row:span_var(--phone-steps)] md:[grid-row:span_var(--steps)] md:[grid-column:span_var(--half)] xl:[grid-column:span_var(--columns)]";
export const cardPlace = ({ width, height }: Size, phoneHeight = height) =>
  ({ "--columns": width, "--half": width > 6 ? 12 : 6, "--steps": height, "--phone-steps": phoneHeight }) as React.CSSProperties;
// While the hand has it: out of the grid, where a shadow keeps its place. With no transition: who asks for less motion has a
// very short one on everything (globals.css), and the height read right after a change would still be the old one.
const liftedClass =
  "data-lifted:absolute data-lifted:z-20 data-lifted:min-h-min data-lifted:border-ring data-lifted:shadow-xl data-lifted:transition-none data-lifted:[grid-area:auto]";

/** The one category or stage of a card. The name comes from the lists of now, is never saved, and leaves with the access. */
function useOnlyOne({ filter }: Card, isShown: boolean) {
  // Without access nothing is asked: a refusal would also drop what the other pages keep.
  const { book_id, category_id, stage_id } = (isShown && filter) || {};
  const categories = useCategories(category_id && book_id ? book_id : undefined);
  const stages = useStages(Boolean(stage_id));
  const nameIn = (list: { id: string; name: string }[] | undefined, id: string) => list?.find((each) => each.id === id)?.name;
  // Removed, or not read: the card still says that it does not count all of them.
  if (category_id) return nameIn(categories.data, category_id) ?? "só uma categoria";
  if (stage_id) return nameIn(stages.data, stage_id) ?? "só uma etapa";
}

export function PanelCardBox({
  card,
  books,
  numbers,
  result,
  isReading,
  isReady = false,
  tools,
  onPointerDown,
  children,
}: {
  card: Card;
  // More than one: the card says of which it is.
  books: { id: string; name: string }[];
  numbers?: Numbers;
  result?: Result;
  isReading: boolean;
  // Of the ready panel: nobody chose its height, and on a phone one number takes only what it needs.
  isReady?: boolean;
  // While the person edits. The card then takes the focus of what was done to it.
  tools?: React.ReactNode;
  onPointerDown?: (event: React.PointerEvent<HTMLElement>) => void;
  // In place of the numbers.
  children?: React.ReactNode;
}) {
  const id = useId();
  const ownBook = books.find((each) => each.id === card.filter?.book_id)?.name;
  const book = books.length > 1 && ownBook;
  const credit = card.source === "credit_card" ? numbers?.credit_card : undefined;
  const least = leastOf(card);
  const height = Math.max(card.height, least.height);
  const isOneNumber = card.kind === "formula" || (card.chart === "number" && card.source !== "credit_card");
  const period = numbers?.state === "ok" && card.source !== "credit_card" && periodText(numbers, card);
  // Resumo, in Financeiro, has numbers with these names that also add what is still pending.
  const settled = period && card.source === "finance_results" && (card.filter?.with_pending ? "efetivado e pendente" : "efetivado");
  const onlyOne = useOnlyOne(card, numbers ? numbers.state === "ok" : Boolean(tools));
  const hasFile = !tools && (card.kind === "formula" ? result?.state === "ready" : card.kind === "numbers" && !isReading && numbers?.state === "ok");
  // Written at the click, from what is on the screen, and kept nowhere.
  function download() {
    const said = [...(credit ? creditCardNotes(credit, card) : []), period && `Período: ${period}.`, settled && (card.filter?.with_pending ? "Efetivado e pendente." : "Só o efetivado."), onlyOne && `Só: ${onlyOne}`, (credit ? ownBook : book) && `Livro: ${ownBook}`, numbers?.counted && countedText(card, numbers.counted)].filter(
      (note) => typeof note === "string",
    );
    const file = csvOf(engineCards([card], numbers && [numbers])[0], result, said);
    if (file) downloadCsv(csvName(nameOf(card)), file);
  }
  return (
    <section
      aria-labelledby={id}
      {...(tools && { "data-card": card.id, tabIndex: -1 })}
      style={cardPlace({ width: Math.max(card.width, least.width), height }, isReady && isOneNumber ? 2 : height)}
      onPointerDown={onPointerDown}
      className={cn(
        "relative flex min-w-0 scroll-mt-40 flex-col gap-3 rounded-xl border bg-card p-4 text-card-foreground",
        placeClass,
        // On a phone, one number is beside its name. What does not fit goes below.
        isOneNumber && !tools && "max-md:flex-row max-md:flex-wrap max-md:items-center max-md:gap-x-4 max-md:gap-y-1 large-text:px-2",
        tools && cn("gap-2 md:cursor-grab", liftedClass),
      )}
    >
      {tools}
      <div className={cn("flex items-start justify-between gap-2", isOneNumber && !tools && "max-md:min-w-0 max-md:flex-[1_1_6rem]")}>
        <div className="min-w-0">
          <h2 id={id} className="text-sm font-semibold wrap-anywhere">
            {nameOf(card)}
          </h2>
          {/* The buttons take the line of the period while the person edits: the card keeps its size. */}
          {((!tools && period) || onlyOne || book) && (
            <p className="text-xs wrap-anywhere text-muted-foreground first-letter:uppercase">{[period, settled, onlyOne, book].filter(Boolean).join(" · ")}</p>
          )}
        </div>
        {hasFile && (
          <Button variant="ghost" size="icon" className={cn("-my-2 -mr-2 size-11 shrink-0 text-muted-foreground md:size-9", isOneNumber && "max-md:hidden")} aria-label={`Baixar em planilha: ${nameOf(card)}`} title="Baixar em planilha" onClick={download}>
            <Download aria-hidden />
          </Button>
        )}
      </div>
      {children ||
        (card.kind === "unknown" ? (
          <Unread icon={CircleAlert}>{tools ? "Esta versão não conhece este cartão. Tire-o para salvar o painel." : "Esta versão não mostra este cartão."}</Unread>
        ) : card.kind === "formula" ? (
          result && <FormulaResult result={result} card={card} isBeside={!tools} />
        ) : isReading ? (
          <Waiting className={card.chart === "number" ? "h-9 w-32" : "min-h-28 w-full flex-1"} />
        ) : (
          <CardNumbers card={card} numbers={numbers} isBrief={Boolean(tools)} />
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

// With large text on a phone, an amount as large as this one would leave the card.
const bigNumber = "text-2xl font-semibold wrap-anywhere tabular-nums large-text:text-lg";
// From a million reais on, it would break in two lines in a quarter of the line of a computer.
const longNumber = (cents: number, card?: Card) => card && card.width < 4 && Math.abs(cents) >= 100_000_000 && "xl:text-lg";
const beside = "max-md:ml-auto max-md:max-w-full";

// Of an individual account there is nothing to tell apart.
const everyOne = { account: undefined, agency: "Todos os imóveis da imobiliária.", captured: "Só os imóveis em que você é o captador." };
// Only by status every one counts.
const onOffer = {
  account: "Só os disponíveis e os reservados.",
  agency: "Os disponíveis e os reservados de toda a imobiliária.",
  captured: "Só os disponíveis e os reservados em que você é o captador.",
};
const countedText = ({ group_by }: Card, counted: NonNullable<Numbers["counted"]>) => (group_by === "status" ? everyOne : onOffer)[counted];

function CardNumbers({ card, numbers, isBrief }: { card: Card; numbers?: Numbers; isBrief: boolean }) {
  if (numbers?.state === "no_access") return <Unread icon={Lock}>{card.source === "credit_card" ? creditCardGone : card.filter?.stage_id ? stageGone : noAccess}</Unread>;
  const main = numbers?.columns[0];
  if (numbers?.state !== "ok" || !main || !numbers.unit) return <Unread icon={CircleAlert}>{failed}</Unread>;
  if (card.source === "credit_card") {
    return numbers.credit_card ? <CreditCardNumbers card={card} credit={numbers.credit_card} isBrief={isBrief} /> : <Unread icon={CircleAlert}>{failed}</Unread>;
  }
  const { unit, rows, columns, from } = numbers;
  const { colors, empty } = entryOf(card) ?? { colors: ["var(--chart-1)", "var(--chart-2)"], empty: "Nada para mostrar" };
  const note = (
    <>
      {Boolean(numbers.undated) && (
        <p className="text-xs text-muted-foreground">Fora desta conta: {numbers.undated} sem o dia da perda.</p>
      )}
      {!numbers.is_whole && rows && <p className="text-xs text-muted-foreground">Só as primeiras {rows.length.toLocaleString("pt-BR")} linhas.</p>}
      {numbers.counted && countedText(card, numbers.counted) && <p className="text-xs text-muted-foreground">{countedText(card, numbers.counted)}</p>}
      {!numbers.covers_everything && <p className="text-xs text-muted-foreground">{partial}</p>}
    </>
  );

  if (card.chart === "number") {
    return (
      <div className={isBrief ? undefined : beside}>
        <p className={cn(bigNumber, unit === "cents" && longNumber(main.total ?? 0, card), !isBrief && "max-md:text-right")}>
          <Amount value={main.total} unit={unit} />
        </p>
        {!isBrief && from && typeof main.previous_total === "number" && (
          <p className="text-xs text-muted-foreground max-md:text-right">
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
          {card.filter?.with_pending ? "Nada efetivado nem pendente" : empty} {inPeriod(numbers, card)}.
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

// `isBeside`: in a card of a phone, whose name is at the left. In the sheet of the formula it is alone, and has no `card`.
export function FormulaResult({ result, card, isBeside = false }: { result: Result; card?: Card; isBeside?: boolean }) {
  if (result.state === "loading") return <Waiting className="h-9 w-32" />;
  if (result.state !== "ready") return <Unread icon={result.state === "denied" ? Lock : CircleAlert}>{result.message}</Unread>;
  const { value, isPartial, notes } = result;
  return (
    <div className={isBeside ? beside : undefined}>
      <p className={cn(bigNumber, "unit" in value && value.unit === "money" && longNumber(value.units, card), isBeside && "max-md:text-right")}>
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
