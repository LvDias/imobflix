import { formatMoney, parseMoney } from "@/components/shared/money";
import { noPrice, type PriceValues } from "../schemas/price-list";
import type { Cell, Table } from "./table";

// The row of the titles, 0 without one, and the columns that the person connected.
export type Columns = { header: number; plan: number; price: number; down?: number; installment?: number };

// What three digits after the only separator are: "596.000" is 596 thousand, or 596 with three decimals.
export type Way = "thousands" | "decimals";
type Separator = "." | ",";
type Reading = { separator: Separator; way: Way };
// One of these amounts, as it is written in the spreadsheet, and what it is in each way.
export type AmountExample = { text: string; separator: Separator } & Record<Way, string>;

type Amount = { cents?: number; problem?: string };
export type PricedRow = { number: number; plan: string; price: Amount; down: Amount; installment: Amount };
export type PlanGroup = { name: string; rows: PricedRow[] };
type Plan = { id: string; name: string };

const notMoney = "o valor não serve como preço";
const twoWays = "o valor pode ser lido de duas formas";

const cleanAmount = (text: string) => text.replace(/\s/g, "").replace(/^R\$/i, "");
const inTwoWays = /^(\d{1,3})([.,])(\d{3})$/;

function centsOfText(text: string, reading: Reading | undefined) {
  const amount = cleanAmount(text);
  const [, whole, separator, rest] = inTwoWays.exec(amount) ?? [];
  if (whole) {
    // The answer is about one separator: the other one in the same spreadsheet stays in doubt.
    if (separator !== reading?.separator || whole.startsWith("0")) return twoWays;
    if (reading.way === "thousands") return Number(whole + rest) * 100;
    return rest.endsWith("0") ? Number(whole + rest) / 10 : notMoney;
  }
  // Two digits after the only dot are cents, and nothing else.
  return parseMoney(/^\d+\.\d{1,2}$/.test(amount) ? amount.replace(".", ",") : amount) ?? notMoney;
}

function centsOfNumber(value: number) {
  const cents = Math.round(value * 100);
  // Only what the binary number leaves over: a third decimal is not rounded.
  if (cents < 0 || !Number.isSafeInteger(cents) || Math.abs(value * 100 - cents) > 0.0001) return notMoney;
  return cents;
}

function amountOf(cell: Cell | undefined, reading: Reading | undefined, isPrice = false): Amount {
  if (!cell) return {};
  if (cell.kind === "no-result") return { problem: "fórmula sem resultado" };
  if (cell.kind === "other") return { problem: notMoney };
  const cents = cell.kind === "number" ? centsOfNumber(cell.value) : centsOfText(cell.text, reading);
  if (typeof cents === "string") return { problem: cents };
  return isPrice && cents === 0 ? { problem: notMoney } : { cents };
}

const isEmpty = ({ cents, problem }: Amount) => cents === undefined && !problem;

// A merged cell counts for its whole area, only in the column of the floor plan: a price is never repeated.
function planTexts({ rows, merges }: Table, column: number) {
  const over = merges.filter(({ left, right }) => left <= column && column <= right).sort((one, other) => one.top - other.top);
  const textAt = new Map(rows.map(({ number, cells }) => [number, cells]));
  let next = 0;
  return new Map(
    rows.map(({ number, cells }) => {
      while (next < over.length && over[next].bottom < number) next++;
      const merge = over[next];
      const cell = merge && merge.top <= number ? textAt.get(merge.top)?.get(merge.left) : cells.get(column);
      return [number, cell?.text ?? ""];
    }),
  );
}

/** What to ask about, when an amount written as text can be read in two ways. */
export function exampleOf(table: Table, { header, price, down, installment }: Columns): AmountExample | undefined {
  const found = [price, down, installment].flatMap((column) =>
    table.rows.flatMap(({ number, cells }) => {
      const cell = column === undefined || number <= header ? undefined : cells.get(column);
      const [text, whole, separator, rest] = (cell?.kind === "text" && inTwoWays.exec(cleanAmount(cell.text))) || [];
      if (!text || !whole || whole.startsWith("0")) return [];
      return [{ text, separator: separator as Separator, whole, rest }];
    }),
  );
  const { separator } = found.find((one) => one.separator === ".") ?? found[0] ?? {};
  const same = found.filter((one) => one.separator === separator);
  // One that is an amount in both ways, if there is any.
  const chosen = same.find(({ rest }) => rest.endsWith("0")) ?? same[0];
  if (!chosen) return;
  const { text, whole, rest } = chosen;
  return {
    text,
    separator: chosen.separator,
    thousands: formatMoney(Number(whole + rest) * 100),
    decimals: `${whole},${rest.replace(/0$/, "")}`,
  };
}

/** Only the connected columns, below the titles. After this, nothing else of the spreadsheet is needed. */
export function pricedRows(table: Table, { header, plan, price, down, installment }: Columns, reading?: Reading) {
  const plans = planTexts(table, plan);
  const rows: PricedRow[] = [];
  const withoutValue: number[] = [];
  for (const { number, cells } of table.rows) {
    if (number <= header) continue;
    const row = {
      number,
      plan: plans.get(number) ?? "",
      price: amountOf(cells.get(price), reading, true),
      down: down === undefined ? {} : amountOf(cells.get(down), reading),
      installment: installment === undefined ? {} : amountOf(cells.get(installment), reading),
    };
    if (row.price.cents !== undefined && row.down.cents !== undefined && row.down.cents > row.price.cents) {
      row.down = { problem: "entrada maior que o preço" };
    }
    if (![row.price, row.down, row.installment].every(isEmpty)) rows.push(row);
    else if (row.plan) withoutValue.push(number);
  }
  return { rows, withoutValue };
}

const nameKey = (name: string) =>
  name.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase().replace(/\s+/g, " ").trim();

export function groupRows(rows: PricedRow[]): PlanGroup[] {
  const groups = new Map<string, PlanGroup>();
  for (const row of rows) {
    const key = nameKey(row.plan);
    const group = groups.get(key);
    if (group) group.rows.push(row);
    else groups.set(key, { name: row.plan, rows: [row] });
  }
  return [...groups.values()];
}

export const suggestedPlan = (name: string, plans: Plan[]) =>
  name ? plans.find((plan) => nameKey(plan.name) === nameKey(name))?.id : undefined;

export type Offer = { cents: number; rows: PricedRow[] };

/** The different prices, from the lowest. */
export function offersOf(rows: PricedRow[]): Offer[] {
  const offers = new Map<number, PricedRow[]>();
  for (const row of rows) {
    if (row.price.cents !== undefined) offers.set(row.price.cents, [...(offers.get(row.price.cents) ?? []), row]);
  }
  return [...offers].map(([cents, same]) => ({ cents, rows: same })).sort((one, other) => one.cents - other.cents);
}

const shownRows = 5;

/** "linha 14", "linhas 14 e 15" or "linhas 1, 2, 3, 4, 5 e mais 7". */
export function rowsText(numbers: number[]) {
  if (numbers.length === 1) return `linha ${numbers[0]}`;
  const more = numbers.length - shownRows;
  const shown = numbers.slice(0, more > 0 ? shownRows : -1).join(", ");
  return `linhas ${shown} e ${more > 0 ? `mais ${more}` : numbers.at(-1)}`;
}

export type PricePick = "lowest" | "highest" | "typed";
export type ImportedPrice = { values: PriceValues; notes: string[] };
export type ImportedPrices = Record<string, ImportedPrice>;
// Without an example, both ways are the same.
export type Imported = { byWay: Record<Way, ImportedPrices>; way: Way; example?: AmountExample };

const optionalAmounts = [
  { field: "down", name: "entrada" },
  { field: "installment", name: "parcela" },
] as const;

function problemsOf({ number, price, down, installment }: PricedRow) {
  const isAbovePrice = price.cents !== undefined && down.problem?.startsWith("entrada");
  return [
    isEmpty(price) ? `Linha ${number}: sem valor.` : price.problem && `Linha ${number}: ${price.problem}.`,
    down.problem && `Linha ${number}${isAbovePrice ? "" : ", entrada"}: ${down.problem}.`,
    installment.problem && `Linha ${number}, parcela: ${installment.problem}.`,
  ].filter((text) => typeof text === "string");
}

function importPlan(rows: PricedRow[], pick: PricePick | undefined): ImportedPrice {
  if (rows.length === 0) return { values: noPrice, notes: ["A planilha não trouxe preço para esta planta."] };
  const offers = offersOf(rows);
  const offer = offers.length === 1 ? offers[0] : { lowest: offers[0], highest: offers.at(-1), typed: undefined }[pick ?? "typed"];
  const values = { ...noPrice };
  const notes: string[] = [];
  if (offer) {
    values.price = formatMoney(offer.cents);
    notes.push(`Preço da planilha, ${rowsText(offer.rows.map(({ number }) => number))}.`);
    // Of the rows with that price. When they differ, nothing is chosen in silence.
    for (const { field, name } of optionalAmounts) {
      const found = new Set(offer.rows.flatMap((row) => row[field].cents ?? []));
      if (found.size === 1) values[field] = formatMoney([...found][0]);
      if (found.size > 1) notes.push(`A ${name} muda entre estas linhas. Digite a certa.`);
    }
  } else if (offers.length > 1) notes.push(`A planilha tem ${offers.length} preços diferentes para esta planta. Digite o certo.`);
  const problems = rows.flatMap(problemsOf);
  const more = problems.length - shownRows;
  notes.push(...problems.slice(0, shownRows));
  if (more > 0) notes.push(more === 1 ? "Mais 1 aviso como estes." : `Mais ${more} avisos como estes.`);
  return { values, notes };
}

export const rowsByPlan = (plans: Plan[], groups: PlanGroup[], choices: string[]) =>
  plans.map((plan) => ({
    plan,
    rows: groups.flatMap((group, index) => (choices[index] === plan.id ? group.rows : [])).sort((one, other) => one.number - other.number),
  }));

/** Only values and numbers of rows: no text of the spreadsheet goes on to the form. */
export const importPrices = (
  plans: Plan[],
  groups: PlanGroup[],
  choices: string[],
  picks: Record<string, PricePick>,
): ImportedPrices =>
  Object.fromEntries(rowsByPlan(plans, groups, choices).map(({ plan, rows }) => [plan.id, importPlan(rows, picks[plan.id])]));
