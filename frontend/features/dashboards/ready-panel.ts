import type { CreditCard } from "./api/use-dashboard";
import { cardOf, catalog, withChart, type Card, type Entry } from "./catalog";

const entry = (title: string) => catalog.find((each) => each.title === title) as Entry;

type Reach = { bookId?: string; seesDeals: boolean; creditCards?: CreditCard[] };

function moneyOf(bookId: string, creditCards: CreditCard[] = []): Card[] {
  // The one that is due first; between two of the same day, the first of the list.
  const due = creditCards.reduce<CreditCard | undefined>((first, each) => (first && first.due_on <= each.due_on ? first : each), undefined);
  return [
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
  ];
}

const months = (bookId: string) => cardOf(entry("Receitas e gastos por mês"), "months", bookId);
const categories = (bookId: string) => cardOf(entry("Gastos por categoria"), "categories", bookId);
const stages = () => cardOf(entry("Negócios abertos por etapa"), "stages");
function closedByMonth(): Card {
  const closed = entry("Negócios fechados");
  return { ...withChart(cardOf(closed, "closed"), closed, "bar"), title: "Negócios fechados por mês" };
}

/** The panel of who never assembled one. A card of an area that the person does not open is not there at all. */
export function readyPanel({ bookId, seesDeals, creditCards }: Reach): Card[] {
  return [
    ...(bookId ? [...moneyOf(bookId, creditCards), months(bookId), categories(bookId)] : []),
    ...(seesDeals ? [stages(), closedByMonth()] : []),
  ];
}

/** What a new panel may start from. Only the ones with something that the person opens. */
export function arrangementsOf({ seesProperties, seesRentals, ...reach }: Reach & { seesProperties: boolean; seesRentals: boolean }) {
  const { bookId, seesDeals, creditCards } = reach;
  const wide = (title: string, id: string): Card => ({ ...cardOf(entry(title), id), width: 6 });
  const all: { name: string; cards: Card[] }[] = [
    { name: "Visão geral", cards: readyPanel(reach) },
    {
      name: "Dinheiro do mês",
      cards: bookId
        ? [...moneyOf(bookId, creditCards), { ...months(bookId), width: 12 }, categories(bookId), cardOf(entry("Receitas por categoria"), "sources", bookId)]
        : [],
    },
    {
      name: "Vendas e clientes",
      cards: seesDeals
        ? [
            wide("Negócios fechados", "sales"),
            wide("Clientes novos", "customers"),
            stages(),
            closedByMonth(),
            cardOf(entry("Perdidos por motivo"), "reasons"),
            cardOf(entry("Clientes por origem"), "origins"),
          ]
        : [],
    },
    {
      name: "Imóveis",
      cards: seesProperties
        ? [
            ...(seesRentals
              ? [
                  cardOf(entry("Aluguéis a receber"), "receive"),
                  cardOf(entry("Aluguéis em atraso"), "late"),
                  cardOf(entry("A repassar"), "transfer"),
                  cardOf(entry("Taxa de administração"), "fee"),
                ]
              : []),
            cardOf(entry("Imóveis por situação"), "status"),
            ...(seesDeals ? [stages()] : []),
          ]
        : [],
    },
  ];
  return all.filter(({ cards }) => cards.length > 0);
}
