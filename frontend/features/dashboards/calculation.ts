import { calculate, type Card as EngineCard, type Source, type Unit } from "@/lib/formula/panel";
import type { Numbers } from "./api/use-dashboard";
import type { Card } from "./catalog";
import { nameOf } from "./texts";

function sourceOf(numbers: Numbers | undefined, isReading: boolean): Source {
  if (!numbers) return { state: isReading ? "loading" : "failed" };
  if (numbers.state === "no_access") return { state: "denied" };
  const [main] = numbers.columns;
  if (numbers.state !== "ok" || !main) return { state: "failed" };
  const unit: Unit = numbers.unit === "cents" ? "money" : "number";
  const single = { state: "ready", isPartial: !numbers.covers_everything, unit, value: main.total ?? null } as const;
  if (!numbers.rows || !numbers.group_label) return single;
  // No card groups by person, so no column names one. If one ever does, the mark has to come from the server.
  return {
    ...single,
    main: main.label,
    columns: [
      { name: numbers.group_label, unit: "text", isPerson: false },
      ...numbers.columns.map(({ label }) => ({ name: label, unit, isPerson: false })),
    ],
    rows: numbers.rows.map(({ label, values }) => [label, ...values]),
    isWhole: numbers.is_whole,
  };
}

/** The cards as the formulas see them, with the numbers of the last answer. */
export const engineCards = (cards: Card[], answer: Numbers[] | undefined): EngineCard[] =>
  cards.map((card) => {
    const { id, kind, text, format } = card;
    const title = nameOf(card);
    if (kind === "formula") return { id, title, formula: text ?? "", unit: format ?? "number" };
    return { id, title, source: sourceOf(answer?.find((numbers) => numbers.id === id), !answer) };
  });

/** The result of each formula, from the last answer and never from an older one. */
export const resultsOf = (cards: Card[], answer: Numbers[] | undefined) => calculate(engineCards(cards, answer));
