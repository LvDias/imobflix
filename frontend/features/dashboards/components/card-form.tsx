import { useState } from "react";
import { businessDate } from "@/components/shared/business-date";
import { Button } from "@/components/ui/button";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter } from "@/components/shared/form-sheet";
import { BlockField } from "@/components/shared/block-field";
import { CheckboxRow } from "@/components/shared/checkbox-row";
import { Input } from "@/components/ui/input";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { leastOf, type Size } from "../arrange";
import { useCategories, useCreditCards, useStages } from "../api/use-dashboard";
import { asksPeriod, chartsOf, entryOf, filterOf, isOneMonth, monthsUntil, periodNames, periodsOf, withChart, written, type Card, type Chart, type Entry } from "../catalog";
import { monthOfYear } from "../texts";
import { ChartExample } from "./chart-example";

export type Book = { id: string; name: string };

const chartNames: Record<Chart, string> = {
  number: "Número",
  bar: "Barras",
  line: "Linhas",
  area: "Área",
  donut: "Rosca",
  table: "Tabela",
};
const isByMonth = ({ shows }: Entry) => shows === "series" || shows === "month";
const nameOfChart = (chart: Chart, entry: Entry) => {
  if (chart === "number" || !isByMonth(entry)) return chartNames[chart];
  const name = chart === "bar" ? "Colunas" : chartNames[chart];
  return entry.shows === "series" ? `${name} por mês` : name;
};
const widths = [
  [3, "Um quarto da linha"],
  [4, "Um terço da linha"],
  [6, "Metade da linha"],
  [8, "Dois terços da linha"],
  [9, "Três quartos da linha"],
  [12, "Linha inteira"],
] as const;
const heights = [
  [4, "Baixo"],
  [8, "Normal"],
  [12, "Alto"],
] as const;

/** Nothing for a width between two of these, which only the hand gives. */
export const widthName = (width: number) => widths.find(([size]) => size === width)?.[1];

/** The same that the edges of the card do for the mouse and the finger. */
export function SizeFields({ card, onChange }: { card: Card; onChange: (size: Partial<Size>) => void }) {
  const least = leastOf(card);
  return (
    <>
      <FormField label="Largura no computador" help="No celular, cada cartão ocupa a tela toda.">
        {(control) => (
          <SizeSelect {...control} value={Math.max(card.width, least.width)} least={least.width} sizes={widths} onChange={(width) => onChange({ width })} />
        )}
      </FormField>
      <FormField label="Altura">
        {(control) => (
          <SizeSelect {...control} value={Math.max(card.height, least.height)} least={least.height} sizes={heights} onChange={(height) => onChange({ height })} />
        )}
      </FormField>
    </>
  );
}

function SizeSelect({
  value,
  least,
  sizes,
  onChange,
  ...control
}: Omit<React.ComponentProps<typeof NativeSelect>, "value" | "onChange" | "size"> & {
  value: number;
  least: number;
  sizes: readonly (readonly [number, string])[];
  onChange: (value: number) => void;
}) {
  return (
    <NativeSelect {...control} value={value} onChange={(event) => onChange(Number(event.target.value))}>
      {/* The hand may have left it between two of these. */}
      {!sizes.some(([size]) => size === value) && <NativeSelectOption value={value}>Como está agora</NativeSelectOption>}
      {sizes
        .filter(([size]) => size >= least)
        .map(([size, name]) => (
          <NativeSelectOption key={size} value={size}>
            {name}
          </NativeSelectOption>
        ))}
    </NativeSelect>
  );
}

/** Only one category or one stage. The title does not follow the choice: the name of a category is never saved by us. */
function OnlyOne({ by, card, bookId, onChange }: { by: "category_id" | "stage_id"; card: Card; bookId?: string; onChange: (id?: string) => void }) {
  const isCategory = by === "category_id";
  const categories = useCategories(isCategory ? bookId : undefined);
  const stages = useStages(!isCategory);
  const { isError, refetch } = isCategory ? categories : stages;
  const options = isCategory
    ? categories.data?.filter(({ group }) => group === card.measures?.[0])
    : stages.data?.filter(({ funnel, kind }) => funnel !== "rent" && kind !== "closed" && kind !== "lost");
  const chosen = card.filter?.[by] ?? "";
  return (
    <>
      <FormField
        label={isCategory ? "Categoria" : "Etapa"}
        help={chosen ? "O cartão diz qual é. Mude também o título: é por ele que uma fórmula encontra o cartão." : undefined}
        error={isError ? `Não foi possível carregar as ${isCategory ? "categorias" : "etapas"}.` : undefined}
      >
        {(control) => (
          <NativeSelect {...control} value={chosen} onChange={(event) => onChange(event.target.value || undefined)}>
            <NativeSelectOption value="">Todas</NativeSelectOption>
            {/* Still loading, removed, or closed since then: it counts until the person changes it. */}
            {chosen && !options?.some(({ id }) => id === chosen) && <NativeSelectOption value={chosen}>Como está agora</NativeSelectOption>}
            {options?.map(({ id, name }) => (
              <NativeSelectOption key={id} value={id}>
                {name}
              </NativeSelectOption>
            ))}
          </NativeSelect>
        )}
      </FormField>
      {isError && (
        <Button type="button" variant="outline" className="h-11 md:h-9" onClick={() => void refetch()}>
          Tentar novamente
        </Button>
      )}
    </>
  );
}

export function CardForm({ start, books, onApply }: { start: Card; books: Book[]; onApply: (card: Card) => void }) {
  const [card, setCard] = useState(start);
  const [isTried, setTried] = useState(false);
  const entry = entryOf(card);
  const charts = entry ? chartsOf(entry) : [];
  const months = monthsUntil(businessDate());
  const onlyOneBy = filterOf(card, entry);
  const periods = periodsOf(card);
  const bookId = books.find(({ id }) => id === card.filter?.book_id)?.id;
  const isCredit = card.source === "credit_card";
  const asksBook = (card.source === "finance_results" || isCredit) && books.length > 0 && (books.length > 1 || !bookId);
  const creditCards = useCreditCards(isCredit ? bookId : undefined);
  // While the list does not come, the one that the card has still counts.
  const cardId = card.filter?.card_id;
  const creditId = creditCards.data ? creditCards.data.find(({ id }) => id === cardId)?.id : cardId;
  const change = (part: Partial<Card>) => setCard({ ...card, ...part });

  return (
    <form
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        setTried(true);
        if ((asksBook && !bookId) || (isCredit && !creditId)) return;
        onApply({ ...card, title: card.title?.replace(/\s+/g, " ").trim() || (entry?.title ?? start.title) });
      }}
    >
      <FormField label="Título">
        {(control) => (
          <Input {...control} autoComplete="off" maxLength={60} value={card.title ?? ""} onChange={(event) => change({ title: event.target.value })} />
        )}
      </FormField>
      {entry && charts.length > 1 && (
        <BlockField
          legend="Como mostrar"
          name="chart"
          chosen={card.chart ?? ""}
          onChange={(event) => setCard(withChart(card, entry, event.target.value as Chart))}
          groups={[
            {
              options: charts.map((chart) => ({
                value: chart,
                label: nameOfChart(chart, entry),
                drawing: <ChartExample chart={chart} isByMonth={isByMonth(entry)} />,
              })),
            },
          ]}
        />
      )}
      {card.kind === "numbers" && periods.length > 0 && asksPeriod(card) && (
        <FormField label="Período">
          {(control) => (
            <NativeSelect
              {...control}
              value={isOneMonth(card.period) ? "one" : (card.period ?? "")}
              // The same month of the year before: what is most compared with the one of now.
              onChange={(event) => change({ period: event.target.value === "one" ? months[12] : event.target.value || undefined })}
            >
              {periods.map((period) => (
                <NativeSelectOption key={period} value={period}>
                  {periodNames[period]}
                </NativeSelectOption>
              ))}
              {periods.includes("last_month") && <NativeSelectOption value="one">Escolher o mês</NativeSelectOption>}
            </NativeSelect>
          )}
        </FormField>
      )}
      {card.period && isOneMonth(card.period) && (
        <FormField label="Qual mês" help="O cartão fica neste mês, também quando o mês virar.">
          {(control) => (
            <NativeSelect {...control} value={card.period ?? ""} onChange={(event) => change({ period: event.target.value })}>
              {[...new Set([...months, card.period ?? ""])].map((month) => (
                <NativeSelectOption key={month} value={month}>
                  {monthOfYear(month)}
                </NativeSelectOption>
              ))}
            </NativeSelect>
          )}
        </FormField>
      )}
      {asksBook && (
        <FormField label="Livro" error={isTried && !bookId ? "Escolha um livro." : undefined}>
          {(control) => (
            <NativeSelect {...control} value={bookId ?? ""} onChange={(event) => change({ filter: { ...card.filter, book_id: event.target.value, card_id: undefined, category_id: undefined } })}>
              {!bookId && <NativeSelectOption value="">Escolha</NativeSelectOption>}
              {books.map(({ id, name }) => (
                <NativeSelectOption key={id} value={id}>
                  {name}
                </NativeSelectOption>
              ))}
            </NativeSelect>
          )}
        </FormField>
      )}
      {isCredit && bookId && (
        <FormField
          label="Qual cartão de crédito"
          help={creditCards.data?.length === 0 ? "Nenhum cartão neste livro." : undefined}
          error={isTried && !creditId ? "Escolha um cartão de crédito." : creditCards.isError ? "Não foi possível carregar os cartões." : undefined}
        >
          {(control) => (
            <NativeSelect {...control} value={creditId ?? ""} onChange={(event) => change({ filter: { ...card.filter, card_id: event.target.value || undefined } })}>
              {!creditId && <NativeSelectOption value="">{creditCards.isPending ? "Carregando…" : "Escolha"}</NativeSelectOption>}
              {creditId && !creditCards.data && <NativeSelectOption value={creditId}>Como está agora</NativeSelectOption>}
              {creditCards.data?.map(({ id, name }) => (
                <NativeSelectOption key={id} value={id}>
                  {name}
                </NativeSelectOption>
              ))}
            </NativeSelect>
          )}
        </FormField>
      )}
      {isCredit && creditCards.isError && (
        <Button type="button" variant="outline" className="h-11 md:h-9" onClick={() => void creditCards.refetch()}>
          Tentar novamente
        </Button>
      )}
      {onlyOneBy && <OnlyOne by={onlyOneBy} card={card} bookId={bookId} onChange={(id) => change({ filter: { ...card.filter, [onlyOneBy]: id } })} />}
      {card.source === "finance_results" && (
        <CheckboxRow
          label="Contar também o que está pendente"
          hint="Sem marcar, só conta o que já foi efetivado."
          checked={card.filter?.with_pending === true}
          onCheckedChange={(checked) => change({ filter: { ...card.filter, with_pending: checked === true || undefined } })}
        />
      )}
      <SizeFields card={card} onChange={change} />
      <FormSheetFooter dirty={written([card]) !== written([start])} pending={false}>
        Aplicar
      </FormSheetFooter>
    </form>
  );
}
