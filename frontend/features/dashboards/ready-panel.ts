import type { CreditCard } from "./api/use-dashboard";
import { cardOf, catalog, withChart, type Card, type Entry } from "./catalog";

const entry = (title: string) => catalog.find((each) => each.title === title) as Entry;

/** The panel of who never assembled one. A card of an area that the person does not open is not there at all. */
export function readyPanel({ bookId, seesDeals, creditCards = [] }: { bookId?: string; seesDeals: boolean; creditCards?: CreditCard[] }): Card[] {
  // The one that is due first; between two of the same day, the first of the list.
  const due = creditCards.reduce<CreditCard | undefined>((first, each) => (first && first.due_on <= each.due_on ? first : each), undefined);
  const closed = entry("Negócios fechados");
  const ofFinance: Card[] = [
    cardOf(entry("Receitas"), "income", bookId),
    cardOf(entry("Gastos"), "expense", bookId),
    cardOf(entry("Resultado"), "result", bookId),
    {
      id: "margin",
      kind: "formula",
      title: "Quanto sobra de cada receita",
      width: 3,
      height: 4,
      text: "=SE({income}=0; 0; {result}/{income})",
      format: "percent",
    },
    ...(due ? [{ ...cardOf(entry("Fatura do cartão"), "invoice", bookId, due.id), width: 12, height: 5 }] : []),
    cardOf(entry("Receitas e gastos por mês"), "months", bookId),
    cardOf(entry("Gastos por categoria"), "categories", bookId),
  ];
  const ofDeals: Card[] = [
    cardOf(entry("Negócios abertos por etapa"), "stages"),
    { ...withChart(cardOf(closed, "closed"), closed, "bar"), title: "Negócios fechados por mês" },
  ];
  return [...(bookId ? ofFinance : []), ...(seesDeals ? ofDeals : [])];
}
