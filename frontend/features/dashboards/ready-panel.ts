import type { Unit } from "@/lib/formula/panel";
import type { Asked } from "./api/use-dashboard";

type Place = { id: string; title: string; width: 1 | 2 };
/** `colors` follow the measures: income and expense look the same as in Financeiro. `empty` comes before the period. */
export type NumbersCard = Place & { chart: "number" | "bar" | "donut"; colors: string[]; empty: string; asked: Omit<Asked, "id"> };
/** `formula` cites each card by its id, between braces. */
export type FormulaCard = Place & { formula: string; unit: Unit };
export type PanelCard = NumbersCard | FormulaCard;

const [first, second, third] = ["var(--chart-1)", "var(--chart-2)", "var(--chart-3)"];

/** The panel of who never assembled one. A card of an area that the person does not open is not there at all. */
export function readyPanel({ bookId, seesDeals }: { bookId?: string; seesDeals: boolean }): PanelCard[] {
  const finance = (measures: Asked["measures"], period: string, group_by?: Asked["group_by"]): Omit<Asked, "id"> => ({
    source: "finance_results",
    measures,
    period,
    group_by,
    filter: { book_id: bookId, with_pending: false },
  });
  const number = { chart: "number" as const, width: 1 as const, colors: [], empty: "" };
  const ofFinance: PanelCard[] = [
    { ...number, id: "income", title: "Receitas", asked: finance(["income"], "this_month") },
    { ...number, id: "expense", title: "Gastos", asked: finance(["expense"], "this_month") },
    { ...number, id: "result", title: "Resultado", asked: finance(["result"], "this_month") },
    {
      id: "margin",
      title: "Quanto sobra de cada receita",
      width: 1,
      formula: "=SE({income}=0; 0; {result}/{income})",
      unit: "percent",
    },
    {
      id: "months",
      title: "Receitas e gastos por mês",
      width: 2,
      chart: "bar",
      colors: [first, second],
      empty: "Nada efetivado",
      asked: finance(["income", "expense"], "this_year", "month"),
    },
    {
      id: "categories",
      title: "Gastos por categoria",
      width: 2,
      chart: "donut",
      colors: [],
      empty: "Nenhum gasto efetivado",
      asked: finance(["expense"], "this_month", "category"),
    },
  ];
  const ofDeals: PanelCard[] = [
    {
      id: "stages",
      title: "Negócios abertos por etapa",
      width: 2,
      chart: "bar",
      colors: [third],
      empty: "Nenhum negócio aberto",
      asked: { source: "open_deals", measures: ["count"], group_by: "stage" },
    },
    {
      id: "closed",
      title: "Negócios fechados por mês",
      width: 2,
      chart: "bar",
      colors: [third],
      empty: "Nenhum negócio fechado",
      asked: { source: "closed_deals", measures: ["count"], group_by: "month", period: "this_year" },
    },
  ];
  return [...(bookId ? ofFinance : []), ...(seesDeals ? ofDeals : [])];
}
