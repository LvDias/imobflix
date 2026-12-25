import { calculate, type Source, type Unit } from "@/lib/formula/panel";
import type { Numbers } from "./api/use-dashboard";
import type { PanelCard } from "./ready-panel";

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

/** The result of each formula, from the last answer and never from an older one. Undefined while it did not come. */
export function resultsOf(cards: PanelCard[], answer: Numbers[] | undefined) {
  return calculate(
    cards.map((card) =>
      "formula" in card
        ? { id: card.id, title: card.title, formula: card.formula, unit: card.unit }
        : { id: card.id, title: card.title, source: sourceOf(answer?.find(({ id }) => id === card.id), !answer) },
    ),
  );
}
