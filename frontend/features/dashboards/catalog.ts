import type { components } from "@/lib/api/schema";
import type { Asked } from "./api/use-dashboard";

type Schemas = components["schemas"];
export type Card = Schemas["DashboardCardDto"];
export type Chart = Schemas["DashboardChartDto"];
type Source = Schemas["DashboardSourceDto"];
type Measure = Schemas["DashboardMeasureDto"];
type Grouping = Schemas["DashboardGroupingDto"];

export type Area = "Financeiro" | "Negócios" | "Clientes" | "Imóveis" | "Aluguéis do mês" | "Cartão de crédito";

/** What a card may show. `empty` comes before the period, in a sentence. */
export type Entry = {
  area: Area;
  title: string;
  about: string;
  source: Source;
  measures: Measure[];
  /** "series" is one number that may also be drawn by month. */
  shows: "number" | "series" | Grouping;
  chart: Chart;
  colors: string[];
  empty: string;
};
/** A card that may be put. There is one for each credit card, whose name is only said, and never saved. */
export type Offer = Entry & { creditCard?: { id: string; name: string } };

const [first, second, third, fourth] = [1, 2, 3, 4].map((place) => `var(--chart-${place})`);
const finance = { area: "Financeiro", source: "finance_results" } as const;
const lost = { area: "Negócios", source: "lost_deals", measures: ["count"], chart: "bar", colors: [second], empty: "Nenhum negócio perdido" } satisfies Partial<Entry>;
const open = { area: "Negócios", source: "open_deals", colors: [third], empty: "Nenhum negócio aberto" } satisfies Partial<Entry>;
const forSale = { area: "Imóveis", source: "properties", measures: ["count"], colors: [third], empty: "Nenhum imóvel disponível ou reservado" } satisfies Partial<Entry>;
const rental = { area: "Aluguéis do mês", source: "rental_month", shows: "number", chart: "number", colors: [], empty: "" } satisfies Partial<Entry>;

const credit = { area: "Cartão de crédito", source: "credit_card", shows: "number", chart: "number", colors: [], empty: "" } satisfies Partial<Entry>;

/** Income and expense keep the colours that they have in Financeiro. */
export const catalog: Entry[] = [
  { ...finance, title: "Receitas", about: "O que entrou, no total ou de uma só categoria.", measures: ["income"], shows: "series", chart: "number", colors: [first], empty: "Nada recebido" },
  { ...finance, title: "Gastos", about: "O que saiu, no total ou de uma só categoria.", measures: ["expense"], shows: "series", chart: "number", colors: [second], empty: "Nenhum gasto efetivado" },
  { ...finance, title: "Resultado", about: "Receitas menos gastos.", measures: ["result"], shows: "series", chart: "number", colors: [fourth], empty: "Nada efetivado" },
  { ...finance, title: "Saldo do período", about: "Tudo o que entrou menos tudo o que saiu, também investimentos, aportes e retiradas.", measures: ["balance"], shows: "series", chart: "number", colors: [fourth], empty: "Nada efetivado" },
  { ...finance, title: "Receitas e gastos por mês", about: "Lado a lado, mês a mês.", measures: ["income", "expense"], shows: "month", chart: "bar", colors: [first, second], empty: "Nada efetivado" },
  { ...finance, title: "Gastos por categoria", about: "Para onde vai o dinheiro.", measures: ["expense"], shows: "category", chart: "donut", colors: [second], empty: "Nenhum gasto efetivado" },
  { ...finance, title: "Receitas por categoria", about: "De onde vem o dinheiro.", measures: ["income"], shows: "category", chart: "bar", colors: [first], empty: "Nada recebido" },
  { area: "Negócios", title: "Negócios abertos por etapa", about: "O funil de vendas de agora.", source: "open_deals", measures: ["count"], shows: "stage", chart: "bar", colors: [third], empty: "Nenhum negócio aberto" },
  { ...open, title: "Negócios abertos", about: "Quantas vendas estão em andamento.", measures: ["count"], shows: "number", chart: "number" },
  { ...open, title: "Valor em negociação", about: "Quanto somam as vendas em andamento que já têm valor.", measures: ["value"], shows: "number", chart: "number" },
  { ...open, title: "Valor em negociação por etapa", about: "Onde está o dinheiro do funil de vendas.", measures: ["value"], shows: "stage", chart: "bar" },
  { area: "Negócios", title: "Negócios fechados", about: "Quantas vendas fecharam.", source: "closed_deals", measures: ["count"], shows: "series", chart: "number", colors: [third], empty: "Nenhum negócio fechado" },
  { area: "Negócios", title: "Valor fechado", about: "Quanto somam as vendas que fecharam, e não a sua comissão.", source: "closed_deals", measures: ["value"], shows: "series", chart: "number", colors: [third], empty: "Nenhum negócio fechado" },
  { ...lost, title: "Perdidos por motivo", about: "Por que as vendas não fecharam.", shows: "reason" },
  { ...lost, title: "Perdidos por mês", about: "Quando as vendas se perderam.", shows: "month" },
  { ...lost, title: "Valor perdido por motivo", about: "Quanto valiam as vendas que não fecharam.", measures: ["value"], shows: "reason" },
  { area: "Clientes", title: "Clientes por origem", about: "De onde eles vêm. Cada cliente conta uma vez, pela origem do cadastro.", source: "customers", measures: ["count"], shows: "origin", chart: "donut", colors: [fourth], empty: "Nenhum cliente cadastrado" },
  { area: "Clientes", title: "Clientes novos", about: "Quantos foram cadastrados.", source: "customers", measures: ["count"], shows: "series", chart: "number", colors: [fourth], empty: "Nenhum cliente cadastrado" },
  { area: "Imóveis", title: "Imóveis por situação", about: "A carteira de agora.", source: "properties", measures: ["count"], shows: "status", chart: "bar", colors: [third], empty: "Nenhum imóvel cadastrado" },
  { ...forSale, title: "Imóveis por finalidade", about: "Para venda ou locação, só os disponíveis e os reservados.", shows: "purpose", chart: "donut" },
  { ...forSale, title: "Imóveis por tipo", about: "Casa, apartamento e outros, só os disponíveis e os reservados.", shows: "property_category", chart: "bar" },
  { ...rental, title: "Aluguéis a receber", about: "O que os inquilinos ainda vão pagar.", measures: ["to_receive"] },
  { ...rental, title: "Aluguéis em atraso", about: "O que já venceu e não foi pago.", measures: ["late"] },
  { ...rental, title: "A repassar", about: "O que falta passar aos proprietários.", measures: ["to_transfer"] },
  { ...rental, title: "Taxa de administração", about: "A sua parte dos aluguéis.", measures: ["fee"] },
  { ...credit, title: "Fatura do cartão", about: "Quanto falta pagar, quando fecha e quando vence.", measures: ["to_pay"] },
  { ...credit, title: "Limite disponível", about: "O que ainda dá para gastar, sem as parcelas que faltam.", measures: ["available"] },
];

export function entryOf({ source, measures, group_by }: Card) {
  return catalog.find(
    (entry) =>
      entry.source === source &&
      entry.measures.join() === measures?.join() &&
      (entry.shows === "series" ? !group_by || group_by === "month" : (group_by ?? "number") === entry.shows),
  );
}

/** What a card may be of only one: a category of its book, or a stage of the open deals. */
export function filterOf({ source, measures }: Pick<Card, "source" | "measures">, entry: Entry | undefined) {
  if (source === "finance_results" && entry?.shows === "series" && (measures?.[0] === "income" || measures?.[0] === "expense")) return "category_id";
  return source === "open_deals" && entry?.shows === "number" ? "stage_id" : undefined;
}

const byMonth: Chart[] = ["bar", "line", "area", "table"];

export function chartsOf(entry: Entry): Chart[] {
  if (entry.shows === "number") return ["number"];
  if (entry.shows === "series") return ["number", ...byMonth];
  return entry.shows === "month" ? byMonth : ["bar", "donut", "table"];
}

export const periodNames: Record<string, string> = {
  this_month: "Este mês",
  last_month: "Mês passado",
  this_year: "Este ano",
  last_12_months: "Últimos 12 meses",
  "": "Desde o início",
};

/** Late, to transfer and the fee are of every month until now: another month would change nothing. */
export const asksPeriod = ({ measures }: Pick<Card, "measures">) => !measures?.some((measure) => measure === "late" || measure === "to_transfer" || measure === "fee");

/** The first one is the period of a new card. The empty one is no period at all. */
export function periodsOf({ source, group_by }: Pick<Card, "source" | "group_by">) {
  if (source === "open_deals" || source === "properties" || source === "credit_card") return [];
  if (source === "rental_month") return ["this_month", "last_month"];
  if (group_by === "month") return ["this_year", "last_12_months"];
  const all = ["this_month", "last_month", "this_year", "last_12_months"];
  return source === "lost_deals" || source === "customers" ? ["", ...all] : all;
}

export const isOneMonth = (period: string | null | undefined) => /^\d{4}-\d{2}$/.test(period ?? "");

/** The months until the one of `today`, as 2026-12, the newest first. */
// shortcut: three years, until somebody asks for an older one.
export const monthsUntil = (today: string) =>
  Array.from({ length: 36 }, (_, back) => {
    const date = new Date(`${today.slice(0, 7)}-01`);
    date.setUTCMonth(date.getUTCMonth() - back);
    return date.toISOString().slice(0, 7);
  });

/** The same card drawn in another way. A number becomes the months of a year, and back. */
export function withChart(card: Card, entry: Entry, chart: Chart): Card {
  if (entry.shows !== "series") return { ...card, chart };
  const group_by = chart === "number" ? undefined : ("month" as const);
  const periods = periodsOf({ source: card.source, group_by });
  const period = periods.includes(card.period ?? "") ? card.period : periods[0] || undefined;
  // Twelve months do not fit in a quarter of the page, nor a chart in the height of a number.
  const size = group_by ? { width: Math.max(card.width, 6), height: Math.max(card.height, 8) } : { height: card.group_by ? 4 : card.height };
  return { ...card, chart, group_by, period, ...size };
}

export function cardOf(entry: Entry, id: string, bookId?: string, cardId?: string): Card {
  const isCredit = entry.source === "credit_card";
  const group_by = entry.shows === "number" || entry.shows === "series" ? undefined : entry.shows;
  return {
    id,
    kind: "numbers",
    title: entry.title,
    ...(isCredit ? (entry.measures[0] === "to_pay" ? { width: 6, height: 7 } : { width: 3, height: 5 }) : group_by ? { width: 6, height: 8 } : { width: 3, height: 4 }),
    chart: entry.chart,
    source: entry.source,
    measures: entry.measures,
    group_by,
    period: periodsOf({ source: entry.source, group_by })[0] || undefined,
    filter: isCredit ? { book_id: bookId, card_id: cardId } : entry.area === "Financeiro" ? { book_id: bookId } : undefined,
  };
}

/** Short: a formula cites a card by its code, and the server has a ceiling for the text. */
export function freeId(cards: Card[]) {
  let number = cards.length + 1;
  while (cards.some(({ id }) => id === `c${number}`)) number++;
  return `c${number}`;
}

/** The card itself and the formulas that calculate with it, directly or through another formula. */
export function leavingWith(cards: Card[], id: string) {
  const leaving = new Set([id]);
  for (let before = 0; before !== leaving.size; ) {
    before = leaving.size;
    for (const card of cards) if ([...leaving].some((cited) => card.text?.includes(`{${cited}}`))) leaving.add(card.id);
  }
  return cards.filter((card) => leaving.has(card.id));
}

export function askedOf({ id, source, measures = [], group_by, period, filter }: Card): Asked[] {
  if (!source) return [];
  return [{ id, source, measures, group_by: group_by ?? undefined, period: period ?? undefined, filter: filter ?? undefined }];
}

/** Two arrangements that are the same give the same text, whoever wrote the empty fields. */
export const written = (cards: Card[]) =>
  JSON.stringify(
    cards.map(({ id, kind, title, width, height, chart, source, measures, group_by, period, filter, text, format }) => [
      id, kind, title || null, width, height, chart, source, measures ?? [], group_by, period,
      filter?.book_id, filter?.card_id, filter?.category_id, filter?.stage_id, filter?.with_pending || null, text, format,
    ]),
  );
