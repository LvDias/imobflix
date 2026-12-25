import { limits, rowCollector, SpreadsheetError, textCell, type Cell, type Check, type Merge, type Table } from "./table";
import { openZip, type Zip } from "./zip";

const workbookPath = "xl/workbook.xml";

function parseXml(bytes: Uint8Array) {
  const encoding = bytes[0] === 0xff && bytes[1] === 0xfe ? "utf-16le" : bytes[0] === 0xfe && bytes[1] === 0xff ? "utf-16be" : "utf-8";
  const text = new TextDecoder(encoding).decode(bytes);
  // Before the parser: a document type may multiply its entities, or point to another address.
  if (/<!DOCTYPE/i.test(text)) throw new SpreadsheetError("damaged");
  const xml = new DOMParser().parseFromString(text, "application/xml");
  if (xml.getElementsByTagName("parsererror").length > 0) throw new SpreadsheetError("damaged");
  return xml;
}

async function readXml(zip: Zip, name: string) {
  const bytes = await zip.read(name);
  return bytes && parseXml(bytes);
}

// The same names come with or without a prefix, and in two namespaces.
const every = (node: Document | Element, name: string) => [...node.getElementsByTagNameNS("*", name)];
const childOf = (node: Element, name: string) => [...node.children].find((child) => child.localName === name);
const isOn = (value: string | null) => value === "1" || value === "true";

// Without the reading aid of the Japanese texts.
const textOf = (node: Element) =>
  every(node, "t")
    .filter((part) => part.parentElement?.localName !== "rPh")
    .map((part) => part.textContent)
    .join("");

function placeOf(reference: string) {
  const [, letters, digits] = /^\$?([A-Z]{1,3})\$?(\d{1,7})$/i.exec(reference) ?? [];
  if (!letters) return undefined;
  const column = [...letters.toUpperCase()].reduce((sum, letter) => sum * 26 + letter.charCodeAt(0) - 64, 0) - 1;
  return { column, row: Number(digits) };
}

function mergeOf(reference: string): Merge[] {
  const [first, last] = reference.split(":").map(placeOf);
  return first && last ? [{ top: first.row, bottom: last.row, left: first.column, right: last.column }] : [];
}

function cellOf(node: Element, shared: string[]): Cell | undefined {
  const type = node.getAttribute("t") ?? "n";
  const inside = childOf(node, "is");
  if (type === "inlineStr") return inside && textCell(textOf(inside));
  const stored = childOf(node, "v");
  const value = stored?.textContent ?? "";
  const isPending = childOf(node, "f") && (!stored || (type !== "str" && !value.trim()));
  if (type === "e" || isPending) return { kind: "no-result", text: "" };
  if (!value.trim()) return undefined;
  if (type === "s") return textCell(shared[Number(value)] ?? "");
  if (type === "str") return textCell(value);
  const number = Number(value);
  if (type !== "n" || !Number.isFinite(number)) return { kind: "other", text: value.slice(0, limits.text) };
  return { kind: "number", text: value.trim(), value: number };
}

export type SheetInfo = { name: string; isHidden: boolean };

export async function openWorkbook(bytes: Uint8Array<ArrayBuffer>, check: Check) {
  const zip = openZip(bytes, check);
  if (zip.names.some((name) => name.endsWith("vbaproject.bin"))) throw new SpreadsheetError("macros");
  const workbook = await readXml(zip, workbookPath);
  if (!workbook) throw new SpreadsheetError("type");
  // Before each one is looked up among the links, which a file made for it would turn into hours.
  const listed = every(workbook, "sheet");
  if (listed.length > limits.sheets) throw new SpreadsheetError("large");
  const links = await readXml(zip, "xl/_rels/workbook.xml.rels");
  if (!links) throw new SpreadsheetError("damaged");
  const parts = every(links, "Relationship")
    .filter((link) => link.getAttribute("TargetMode") !== "External")
    .map((link) => ({
      id: link.getAttribute("Id"),
      kind: link.getAttribute("Type")?.split("/").at(-1),
      // From the folder of the workbook, or from the root when it starts with a slash. It is only a name in the package.
      path: new URL(link.getAttribute("Target") ?? "", `https://package.invalid/${workbookPath}`).pathname.slice(1),
    }));
  const sheets = listed.flatMap((node) => {
    const id = [...node.attributes].find((attribute) => attribute.localName === "id")?.value;
    const part = parts.find((link) => link.id === id && link.kind === "worksheet");
    const state = node.getAttribute("state");
    return part
      ? [{ name: (node.getAttribute("name") ?? "").slice(0, limits.text), isHidden: state !== null && state !== "visible", path: part.path }]
      : [];
  });
  if (sheets.length === 0) throw new SpreadsheetError("empty");
  const texts = parts.find((link) => link.kind === "sharedStrings")?.path;

  return {
    sheets: sheets.map(({ name, isHidden }): SheetInfo => ({ name, isHidden })),
    async read(index: number): Promise<Table> {
      const strings = texts && (await readXml(zip, texts));
      check();
      const shared = strings ? every(strings, "si").map(textOf) : [];
      const sheet = await readXml(zip, sheets[index].path);
      if (!sheet) throw new SpreadsheetError("damaged");
      const collector = rowCollector(check);
      let last = 0;
      for (const node of every(sheet, "row")) {
        const number = Number(node.getAttribute("r") ?? last + 1);
        // Two rows with one number would leave two prices with the same origin.
        if (!Number.isSafeInteger(number) || number <= last) throw new SpreadsheetError("damaged");
        last = number;
        const cells = new Map<number, Cell>();
        let column = -1;
        for (const child of node.children) {
          if (child.localName !== "c") continue;
          const reference = child.getAttribute("r");
          const next = reference ? placeOf(reference)?.column : column + 1;
          if (next === undefined) throw new SpreadsheetError("damaged");
          column = next;
          const cell = cellOf(child, shared);
          if (cell) cells.set(column, cell);
        }
        collector.add({ number, cells, isHidden: isOn(node.getAttribute("hidden")) });
      }
      return {
        rows: collector.done(),
        merges: every(sheet, "mergeCell").flatMap((node) => mergeOf(node.getAttribute("ref") ?? "")),
        hiddenColumns: every(sheet, "col")
          .filter((node) => isOn(node.getAttribute("hidden")))
          .map((node) => ({ from: Number(node.getAttribute("min")) - 1, to: Number(node.getAttribute("max")) - 1 })),
      };
    },
  };
}
