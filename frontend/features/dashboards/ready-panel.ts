import { cardOf, catalog, withChart, type Card, type Entry } from "./catalog";

const entry = (title: string) => catalog.find((each) => each.title === title) as Entry;

/** The panel of who never assembled one. A card of an area that the person does not open is not there at all. */
export function readyPanel({ bookId, seesDeals }: { bookId?: string; seesDeals: boolean }): Card[] {
  const closed = entry("Negócios fechados");
  const ofFinance: Card[] = [
    cardOf(entry("Receitas"), "income", bookId),
    cardOf(entry("Gastos"), "expense", bookId),
    cardOf(entry("Resultado"), "result", bookId),
    {
      id: "margin",
      kind: "formula",
      title: "Quanto sobra de cada receita",
      width: 1,
      height: 1,
      text: "=SE({income}=0; 0; {result}/{income})",
      format: "percent",
    },
    cardOf(entry("Receitas e gastos por mês"), "months", bookId),
    cardOf(entry("Gastos por categoria"), "categories", bookId),
  ];
  const ofDeals: Card[] = [
    cardOf(entry("Negócios abertos por etapa"), "stages"),
    { ...withChart(cardOf(closed, "closed"), closed, "bar"), title: "Negócios fechados por mês", height: 2 },
  ];
  return [...(bookId ? ofFinance : []), ...(seesDeals ? ofDeals : [])];
}
