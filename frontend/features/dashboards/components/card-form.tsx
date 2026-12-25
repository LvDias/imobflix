import { useState } from "react";
import { FormField } from "@/components/shared/form-field";
import { FormSheetFooter } from "@/components/shared/form-sheet";
import { RadioField } from "@/components/shared/radio-field";
import { Input } from "@/components/ui/input";
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select";
import { leastOf, type Size } from "../arrange";
import { asksPeriod, chartsOf, entryOf, periodNames, periodsOf, withChart, written, type Card, type Chart, type Entry } from "../catalog";

export type Book = { id: string; name: string };

const chartNames: Record<Chart, string> = {
  number: "Número",
  bar: "Barras",
  line: "Linhas",
  area: "Área",
  donut: "Rosca",
  table: "Tabela",
};
const nameOfChart = (chart: Chart, { shows }: Entry) => {
  if (chart === "number" || (shows !== "series" && shows !== "month")) return chartNames[chart];
  const name = chart === "bar" ? "Colunas" : chartNames[chart];
  return shows === "series" ? `${name} por mês` : name;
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

export function CardForm({ start, books, onApply }: { start: Card; books: Book[]; onApply: (card: Card) => void }) {
  const [card, setCard] = useState(start);
  const [isMissingBook, setMissingBook] = useState(false);
  const entry = entryOf(card);
  const charts = entry ? chartsOf(entry) : [];
  const periods = periodsOf(card);
  const bookId = books.find(({ id }) => id === card.filter?.book_id)?.id;
  const asksBook = card.source === "finance_results" && books.length > 0 && (books.length > 1 || !bookId);
  const change = (part: Partial<Card>) => setCard({ ...card, ...part });

  return (
    <form
      noValidate
      className="space-y-6"
      onSubmit={(event) => {
        event.preventDefault();
        if (asksBook && !bookId) return setMissingBook(true);
        onApply({ ...card, title: card.title?.replace(/\s+/g, " ").trim() || (entry?.title ?? start.title) });
      }}
    >
      <FormField label="Título">
        {(control) => (
          <Input {...control} autoComplete="off" maxLength={60} value={card.title ?? ""} onChange={(event) => change({ title: event.target.value })} />
        )}
      </FormField>
      {entry && charts.length > 1 && (
        <RadioField
          legend="Como mostrar"
          value={card.chart ?? undefined}
          onValueChange={(chart) => setCard(withChart(card, entry, chart as Chart))}
          options={charts.map((chart) => ({ value: chart, label: nameOfChart(chart, entry) }))}
        />
      )}
      {card.kind === "numbers" && periods.length > 0 && asksPeriod(card) && (
        <FormField label="Período">
          {(control) => (
            <NativeSelect {...control} value={card.period ?? ""} onChange={(event) => change({ period: event.target.value || undefined })}>
              {periods.map((period) => (
                <NativeSelectOption key={period} value={period}>
                  {periodNames[period]}
                </NativeSelectOption>
              ))}
            </NativeSelect>
          )}
        </FormField>
      )}
      {asksBook && (
        <FormField label="Livro" error={isMissingBook && !bookId ? "Escolha um livro." : undefined}>
          {(control) => (
            <NativeSelect {...control} value={bookId ?? ""} onChange={(event) => change({ filter: { ...card.filter, book_id: event.target.value } })}>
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
      <SizeFields card={card} onChange={change} />
      <FormSheetFooter dirty={written([card]) !== written([start])} pending={false}>
        Aplicar
      </FormSheetFooter>
    </form>
  );
}
