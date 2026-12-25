import { rowCollector, SpreadsheetError, textCell, type Cell, type Check, type Table } from "./table";

function decode(bytes: Uint8Array) {
  if (bytes.includes(0)) throw new SpreadsheetError("type");
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  } catch {
    // How Excel saves a CSV in Brazil.
    return new TextDecoder("windows-1252").decode(bytes);
  }
}

// By most of the first lines, and the comma last: it is in the cents of the other two.
function separatorOf(text: string) {
  const lines = text
    .slice(0, 100_000)
    .split(/\r\n|\r|\n/)
    .filter((line) => line.trim())
    .slice(0, 50)
    .map((line) => line.replace(/"[^"]*"/g, ""));
  return [";", "\t"].find((mark) => lines.filter((line) => line.includes(mark)).length * 2 > lines.length) ?? ",";
}

export function readCsv(bytes: Uint8Array, check: Check): Table {
  const text = decode(bytes);
  const separator = separatorOf(text);
  const collector = rowCollector(check);
  let number = 1;
  let column = 0;
  let value = "";
  let isQuoted = false;
  let cells = new Map<number, Cell>();

  function endCell() {
    const cell = textCell(value);
    if (cell) cells.set(column, cell);
    value = "";
    column++;
  }
  function endRow() {
    endCell();
    collector.add({ number, cells, isHidden: false });
    number++;
    column = 0;
    cells = new Map();
  }

  for (let at = 0; at < text.length; at++) {
    const letter = text[at];
    if (isQuoted) {
      if (letter !== '"') value += letter;
      else if (text[at + 1] === '"') value += text[++at];
      else isQuoted = false;
    } else if (letter === '"' && !value.trim()) {
      value = "";
      isQuoted = true;
    } else if (letter === separator) endCell();
    else if (letter === "\n" || letter === "\r") {
      if (letter === "\r" && text[at + 1] === "\n") at++;
      endRow();
    } else value += letter;
  }
  // Cut in the middle of a text: the rows after the quote would all be in one cell.
  if (isQuoted) throw new SpreadsheetError("damaged");
  endRow();
  return { rows: collector.done(), merges: [], hiddenColumns: [] };
}
