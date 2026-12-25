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
  // `similar` is the entry that the person saw beside the line.
  ticks: ReadonlyMap<number, { situation: Situation; similar?: string; ticked: boolean; settles: boolean }>;
  categories: ReadonlyMap<number, string>;
};
export type ImportRow = {
  line: StatementLine;
  selectable: boolean;
  // It may be the awaited commission: the person answers in the line, never for many at once.
  asks: boolean;
  ticked: boolean;
  // Ticked to settle the commission beside it, and to create no entry.
  settles: boolean;
  category: string;
};
export type Answer = "out" | "settle" | "import";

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

const isAwaited = ({ situation, similar }: StatementLine) => situation === "similar" && similar?.kind === "awaited_commission";

// The money of an awaited commission is not in the book as received yet: it is not a repeated line.
export const statusOf = (line: StatementLine): Status =>
  isAwaited(line) ? { label: "Confira", icon: TriangleAlert, tone: "warning" } : lineStatuses[line.situation];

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
    const { number, situation, direction, similar } = line;
    const selectable = Boolean(direction) && (situation === "new" || situation === "similar");
    const asks = selectable && isAwaited(line);
    // Forgotten when the line changed, or when what looks like it is now another entry.
    const last = ticks.get(number);
    const decided = last?.situation === situation && last.similar === similar?.id ? last : undefined;
    const ticked = selectable && (decided ? decided.ticked : situation === "new");
    const category = categories.get(number) ?? "";
    const group = groups.get(category);
    const fits = Boolean(group && direction && groupsOf[direction].includes(group));
    return { line, selectable, asks, ticked, settles: asks && ticked && Boolean(decided?.settles), category: fits ? category : "" };
  });
}

export function withTicks(choices: Choices, rows: ImportRow[], ticked: boolean, settles = false): Choices {
  const ticks = new Map(choices.ticks);
  for (const { line, selectable } of rows) {
    if (selectable) ticks.set(line.number, { situation: line.situation, similar: line.similar?.id, ticked, settles });
  }
  return { ...choices, ticks };
}

export const answerOf = ({ ticked, settles }: ImportRow): Answer => (settles ? "settle" : ticked ? "import" : "out");
export const withAnswer = (choices: Choices, row: ImportRow, answer: Answer) =>
  withTicks(choices, [row], answer !== "out", answer === "settle");

export function withCategory(choices: Choices, rows: ImportRow[], category: string): Choices {
  const categories = new Map(choices.categories);
  for (const { line } of rows) categories.set(line.number, category);
  return { ...choices, categories };
}

export function summaryOf(rows: ImportRow[]) {
  const ticked = rows.filter((row) => row.ticked);
  const imported = ticked.filter(({ settles }) => !settles);
  const settled = ticked.filter(({ settles }) => settles);
  const isOf = (row: ImportRow) => (other: ImportRow) => row !== other && row.line.similar?.id === other.line.similar?.id;
  const total = (direction: Direction) =>
    imported.reduce((sum, { line }) => sum + (line.direction === direction ? (line.amount ?? 0) : 0), 0);
  return {
    // Everything that goes in the request, in the order of the file.
    ticked,
    imported,
    settled,
    // The same commission in more than one line.
    twice: settled.filter((row) => settled.some(isOf(row))),
    missing: imported.filter(({ category }) => !category),
    similar: imported.filter(({ line }) => line.situation === "similar").length,
    incoming: total("in"),
    outgoing: total("out"),
  };
}

export const changedNumbers = (before: StatementLine[], after: StatementLine[]) =>
  after
    .filter(({ situation, similar }, index) => situation !== before[index]?.situation || similar?.id !== before[index].similar?.id)
    .map(({ number }) => number);

export const commissions = (count: number) => counted(count, "comissão", "comissões");

// Of what was done. An import that only settled does not speak of entries.
export function doneText(entries: number, settled: number) {
  const parts = [
    (entries > 0 || settled === 0) && counted(entries, "lançamento importado", "lançamentos importados"),
    settled > 0 && counted(settled, "comissão efetivada", "comissões efetivadas"),
  ];
  return parts.filter(Boolean).join(" e ");
}

export const settlesText = (line: StatementLine, account: string) =>
  line.similar &&
  `${line.similar.description}, prevista para ${shownDate(line.similar.date)}, passa a Efetivado em ${dateText(line)}, em ${account}. Nenhuma receita nova é criada.`;

export function detailOf({ situation, reason, similar }: StatementLine) {
  if (situation === "already_imported") return "Importada antes nesta conta bancária.";
  if (situation === "error") return reason ?? undefined;
  if (situation !== "similar" || !similar) return undefined;
  const { amount, description, kind } = similar;
  const date = shownDate(similar.date);
  switch (kind) {
    case "awaited_commission":
      return `Pode ser a comissão que você espera: ${description}, prevista para ${date}.`;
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
