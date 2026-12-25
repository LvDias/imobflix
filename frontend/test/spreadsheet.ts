import { deflateRawSync } from "node:zlib";

type Part = string | Uint8Array;
type PartOptions = { isStored?: boolean; isLocked?: boolean; declaredSize?: number };

const words = (...values: number[]) => values.flatMap((value) => [value & 0xff, (value >>> 8) & 0xff]);
const longs = (...values: number[]) => values.flatMap((value) => words(value & 0xffff, value >>> 16));

/** A zip made here, also a broken one: no spreadsheet of anybody is in the repository. */
export function zipOf(parts: [name: string, content: Part][], options: PartOptions = {}): Uint8Array<ArrayBuffer> {
  const { isStored = false, isLocked = false, declaredSize } = options;
  const flags = isLocked ? 1 : 0;
  const files: number[] = [];
  const directory: number[] = [];
  const bodies: Uint8Array[] = [];
  let at = 0;
  for (const [name, content] of parts) {
    const label = new TextEncoder().encode(name);
    const plain = typeof content === "string" ? new TextEncoder().encode(content) : content;
    const body = isStored ? plain : new Uint8Array(deflateRawSync(plain));
    const shared = [
      ...words(20, flags, isStored ? 0 : 8, 0, 0),
      ...longs(0, body.length, declaredSize ?? plain.length),
      ...words(label.length, 0),
    ];
    const local = Uint8Array.from([...longs(0x04034b50), ...shared, ...label]);
    bodies.push(local, body);
    directory.push(...longs(0x02014b50), ...words(20), ...shared, ...words(0, 0, 0), ...longs(0, at), ...label);
    at += local.length + body.length;
  }
  files.push(...longs(0x06054b50), ...words(0, 0, parts.length, parts.length), ...longs(directory.length, at), ...words(0));
  const whole = new Uint8Array(at + directory.length + files.length);
  let next = 0;
  for (const piece of [...bodies, directory, files]) {
    whole.set(piece, next);
    next += piece.length;
  }
  return whole;
}

const escaped = (text: string) => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");

// `null` is an empty cell. An object is the XML of the cell, without its place.
type SheetCell = string | number | null | { xml: string };
export type SheetExample = { name?: string; state?: string; rows: SheetCell[][]; hiddenRows?: number[]; extra?: string; before?: string };

function sheetXml({ rows, hiddenRows = [], extra = "", before = "" }: SheetExample) {
  const cell = (value: SheetCell, row: number, column: number) => {
    const place = `${String.fromCharCode(65 + column)}${row}`;
    if (value === null) return `<c r="${place}"/>`;
    if (typeof value === "number") return `<c r="${place}"><v>${value}</v></c>`;
    if (typeof value === "string") return `<c r="${place}" t="inlineStr"><is><t>${escaped(value)}</t></is></c>`;
    return value.xml.replace("<c", `<c r="${place}"`);
  };
  const lines = rows.map((cells, index) => {
    const hidden = hiddenRows.includes(index + 1) ? ' hidden="1"' : "";
    return `<row r="${index + 1}"${hidden}>${cells.map((value, column) => cell(value, index + 1, column)).join("")}</row>`;
  });
  return `<?xml version="1.0"?><worksheet xmlns="urn:sheet">${before}<sheetData>${lines.join("")}</sheetData>${extra}</worksheet>`;
}

export function xlsxParts(sheets: SheetExample[], sharedStrings?: string): [string, string][] {
  const list = sheets.map(
    ({ name, state }, index) =>
      `<sheet name="${escaped(name ?? `Aba ${index + 1}`)}" sheetId="${index + 1}"${state ? ` state="${state}"` : ""} r:id="r${index + 1}"/>`,
  );
  const links = sheets.map((_, index) => `<Relationship Id="r${index + 1}" Type="x/worksheet" Target="worksheets/sheet${index + 1}.xml"/>`);
  if (sharedStrings) links.push('<Relationship Id="texts" Type="x/sharedStrings" Target="/xl/sharedStrings.xml"/>');
  return [
    ["xl/workbook.xml", `<workbook xmlns="urn:sheet" xmlns:r="urn:links"><sheets>${list.join("")}</sheets></workbook>`],
    ["xl/_rels/workbook.xml.rels", `<Relationships xmlns="urn:package">${links.join("")}</Relationships>`],
    ...sheets.map((sheet, index): [string, string] => [`xl/worksheets/sheet${index + 1}.xml`, sheetXml(sheet)]),
    ...(sharedStrings ? [["xl/sharedStrings.xml", `<sst xmlns="urn:sheet">${sharedStrings}</sst>`] as [string, string]] : []),
  ];
}

export const xlsxOf = (...sheets: SheetExample[]) => zipOf(xlsxParts(sheets));
