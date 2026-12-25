import { CircleAlert, CircleCheck, Copy, Plus, TriangleAlert } from "lucide-react";
import { formatMoney } from "@/components/shared/money";
import type { Status } from "@/components/shared/status-badge";
import type { EntryGroup } from "../shared/amounts";
import type { Category } from "../shared/api/use-catalog";
import { shownDate } from "../shared/periods";
import type { StatementLine } from "./api/imports";

export type Situation = StatementLine["situation"];
export type Direction = NonNullable<StatementLine["direction"]>;
export type Choices = {
  ticks: ReadonlyMap<number, { situation: Situation; ticked: boolean }>;
  categories: ReadonlyMap<number, string>;
};
export type ImportRow = { line: StatementLine; selectable: boolean; ticked: boolean; category: string };

export const noChoices: Choices = { ticks: new Map(), categories: new Map() };
export const linesPerPage = 50;

export const groupsOf: Record<Direction, readonly EntryGroup[]> = {
  in: ["income", "redemption", "contribution"],
  out: ["expense", "investment", "withdrawal"],
};

const lineStatuses: Record<Situation, Status> = {
  new: { label: "Nova", icon: Plus, tone: "muted" },
  already_imported: { label: "Já importada", icon: CircleCheck, tone: "success" },
  similar: { label: "Parece repetida", icon: Copy, tone: "warning" },
  error: { label: "Com erro", icon: CircleAlert, tone: "destructive" },
};

// The money of an awaited commission is not in the book as received yet: it is not a repeated line.
export const statusOf = ({ situation, similar }: StatementLine): Status =>
  situation === "similar" && similar?.kind === "awaited_commission"
    ? { label: "Confira", icon: TriangleAlert, tone: "warning" }
    : lineStatuses[situation];

export const situationFilters: { value: string; label: string; situation?: Situation }[] = [
  { value: "todas", label: "Todas" },
  { value: "novas", label: "Novas", situation: "new" },
  { value: "ja-importadas", label: "Já importadas", situation: "already_imported" },
  { value: "repetidas", label: "Parecem repetidas", situation: "similar" },
  { value: "com-erro", label: "Com erro", situation: "error" },
];

export const formatCount = (count: number) => count.toLocaleString("pt-BR");
export const counted = (count: number, one: string, many: string) => `${formatCount(count)} ${count === 1 ? one : many}`;

export function rowsOf(lines: StatementLine[], { ticks, categories }: Choices, catalog: Category[]): ImportRow[] {
  const groups = new Map(catalog.map(({ id, group }) => [id, group]));
  return lines.map((line) => {
    const { number, situation, direction } = line;
    const selectable = Boolean(direction) && (situation === "new" || situation === "similar");
    const decided = ticks.get(number);
    const ticked = decided?.situation === situation ? decided.ticked : situation === "new";
    const category = categories.get(number) ?? "";
    const group = groups.get(category);
    const fits = Boolean(group && direction && groupsOf[direction].includes(group));
    return { line, selectable, ticked: selectable && ticked, category: fits ? category : "" };
  });
}

export function withTicks(choices: Choices, rows: ImportRow[], ticked: boolean): Choices {
  const ticks = new Map(choices.ticks);
  for (const { line, selectable } of rows) {
    if (selectable) ticks.set(line.number, { situation: line.situation, ticked });
  }
  return { ...choices, ticks };
}

export function withCategory(choices: Choices, rows: ImportRow[], category: string): Choices {
  const categories = new Map(choices.categories);
  for (const { line } of rows) categories.set(line.number, category);
  return { ...choices, categories };
}

export function summaryOf(rows: ImportRow[]) {
  const ticked = rows.filter((row) => row.ticked);
  const total = (direction: Direction) =>
    ticked.reduce((sum, { line }) => sum + (line.direction === direction ? (line.amount ?? 0) : 0), 0);
  return {
    ticked,
    missing: ticked.filter(({ category }) => !category),
    similar: ticked.filter(({ line }) => line.situation === "similar").length,
    incoming: total("in"),
    outgoing: total("out"),
  };
}

export const changedNumbers = (before: StatementLine[], after: StatementLine[]) =>
  after.filter(({ situation }, index) => situation !== before[index]?.situation).map(({ number }) => number);

export function detailOf({ situation, reason, similar }: StatementLine) {
  if (situation === "already_imported") return "Importada antes nesta conta bancária.";
  if (situation === "error") return reason ?? undefined;
  if (situation !== "similar" || !similar) return undefined;
  const { amount, description, kind } = similar;
  const date = shownDate(similar.date);
  switch (kind) {
    case "awaited_commission":
      return `Pode ser a comissão que você espera: ${description}, prevista para ${date}. Se for, não importe esta linha: em Lançamentos, toque em Marcar como efetivado na comissão, com a data do extrato.`;
    // No entry: `id` is of the payment, and `description` the name of the card.
    case "invoice":
      return `Parece o pagamento da fatura de ${description}, já registrado em ${date}. Se for, não importe esta linha.`;
    case "charge":
    case "loan":
      return `Parece ${description}, já registrada em ${date}. Se for, não importe esta linha.`;
    default:
      return `Parecida com ${description}, ${date}, R$\u00a0${formatMoney(amount)}.`;
  }
}

export const dateText = ({ date }: StatementLine) => (date ? shownDate(date) : "Data não lida");

export function nameOf(line: StatementLine) {
  const { amount, direction, description } = line;
  const value = amount && direction ? `${direction === "in" ? "mais" : "menos"} R$ ${formatMoney(amount)}` : "Valor não lido";
  return `${description}, ${dateText(line)}, ${value}, ${statusOf(line).label}`;
}
