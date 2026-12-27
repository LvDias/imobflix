import { brandName } from "../brand";
import { isList, type Card, type Column, type Result, type SourceValue, type Unit } from "./panel";

// A spreadsheet runs a cell that starts with one of these, also after spaces, and quotes do not stop it. An apostrophe
// does. The wide ones are the same signs of an Asian keyboard.
const RUNS = /^(?:\s*[=+\-@＝＋－＠]|[\t\r\n])/;

/** Always between quotes, so that a program that splits by comma does not start a cell in the middle of it. */
const text = (value: string) => `"${(RUNS.test(value) ? `'${value}` : value).replaceAll('"', '""')}"`;

function hundredths(units: string) {
  const digits = units.replace("-", "").padStart(3, "0");
  return `${units.startsWith("-") ? "-" : ""}${digits.slice(0, -2)},${digits.slice(-2)}`;
}

/** A number goes without quotes and without R$, so that it can be added. What only says it is a number goes as text. */
function cell(value: SourceValue, unit: Unit | "text") {
  if (value === null) return "";
  const written = String(value);
  if (unit === "text" || !(unit === "money" ? /^-?\d+$/ : /^-?\d+(?:\.\d+)?$/).test(written)) return text(written);
  if (unit === "money") return hundredths(written);
  return written.replace(".", ",") + (unit === "percent" ? "%" : "");
}

function ofResult(result: Extract<Result, { state: "ready" }>) {
  if ("text" in result.value) return text(result.value.text);
  const { unit, units } = result.value;
  return hundredths(String(units)) + (unit === "percent" ? "%" : "");
}

type Heading = Pick<Column, "name" | "unit">;

const linesOf = (columns: Heading[], rows: SourceValue[][]) => [
  columns.map(({ name }) => text(name)),
  ...rows.map((row) => columns.map(({ unit }, index) => cell(row[index] ?? null, unit))),
];

// The notes go after an empty line, out of the table. The file may be opened by who never saw the screen.
function fileOf(lines: string[][], notes: string[]) {
  const all = notes.length ? [...lines, [], ...notes.map((note) => [text(note)])] : lines;
  return `\ufeff${all.map((line) => line.join(";")).join("\r\n")}\r\n`;
}

/**
 * The file of a table, as Excel in Portuguese opens it: `;` between cells, comma in the decimals, and the mark that keeps
 * the accents. Money is in cents.
 */
export const csvOfRows = (columns: Heading[], rows: SourceValue[][], notes: string[]) => fileOf(linesOf(columns, rows), notes);

/**
 * The file of one card. `result` is what `calculate` gave to a card with a formula. Undefined while there is nothing to save:
 * loading, failed, without access, or only columns that say who a person is, which never leave. `said` is what the screen
 * says of the card, as its period: it goes at the end, before what the file says of itself.
 */
export function csvOf(card: Card, result?: Result, said: string[] = []): string | undefined {
  const read = "formula" in card ? result : card.source;
  if (read?.state !== "ready") return undefined;

  const lines: string[][] = [];
  const notes = [...said, ...("notes" in read ? read.notes : [])];
  if ("unit" in read && isList(read)) {
    const kept = read.columns.flatMap((column, index) => (column.isPerson ? [] : [{ ...column, index }]));
    if (!kept.length) return undefined;
    lines.push(...linesOf(kept, read.rows.map((row) => kept.map(({ index }) => row[index] ?? null))));
    if (!read.isWhole) {
      notes.push(`Este arquivo tem só as primeiras ${read.rows.length.toLocaleString("pt-BR")} linhas do cartão.`);
    }
  } else {
    const value = "unit" in read ? cell(read.value, read.unit) : ofResult(read);
    lines.push([text("Cartão"), text("Valor")], [text(card.title), value]);
  }
  if (read.isPartial) notes.push("Este cartão não cobre todos os livros.");
  return fileOf(lines, notes);
}

/** From the title, with what any system accepts in a file name. */
export function csvName(title: string) {
  const plain = title.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  const name = plain.replace(/[^a-z0-9]+/g, "-").slice(0, 60).replace(/^-|-$/g, "");
  return `${brandName.toLowerCase()}-${name || "cartao"}.csv`;
}

export function downloadCsv(name: string, content: string) {
  const url = URL.createObjectURL(new Blob([content], { type: "text/csv;charset=utf-8" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}
