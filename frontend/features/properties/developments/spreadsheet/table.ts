const megabyte = 1024 * 1024;

/** Checked while reading, in real bytes: the size that a file declares may be a lie. */
export const limits = {
  file: 5 * megabyte,
  entries: 2_000,
  part: 20 * megabyte,
  allParts: 40 * megabyte,
  sheets: 50,
  rows: 5_000,
  columns: 100,
  text: 500,
  milliseconds: 10_000,
} as const;

// They never carry what is written in a cell, nor the name of the file.
export const problems = {
  heavy: "O arquivo passa de 5 MB.",
  type: "Escolha uma planilha XLSX ou CSV.",
  locked: "Este arquivo tem senha ou está no formato antigo do Excel. Salve como XLSX, sem senha.",
  macros: "Arquivos com macros não são aceitos. Salve como XLSX.",
  large: "A planilha é grande demais. Deixe só a tabela de preços e tente de novo.",
  damaged: "Não foi possível ler este arquivo. Tente salvar de novo no Excel, ou digite a tabela.",
  empty: "Esta aba não tem dados.",
  browser: "Atualize o navegador para importar. Digitar continua funcionando.",
} as const;

export class SpreadsheetError extends Error {
  constructor(problem: keyof typeof problems) {
    super(problems[problem]);
  }
}

export type Cell =
  | { kind: "text"; text: string }
  | { kind: "number"; text: string; value: number }
  // A formula that the file keeps without a result, or with an error.
  | { kind: "no-result"; text: "" }
  // A date or a true or false.
  | { kind: "other"; text: string };

// Rows as the spreadsheet numbers them, from 1. Columns from 0.
export type Row = { number: number; cells: Map<number, Cell>; isHidden: boolean };
export type Merge = { top: number; bottom: number; left: number; right: number };
export type Table = { rows: Row[]; merges: Merge[]; hiddenColumns: { from: number; to: number }[] };

/** Throws when the person gave up or the time is over. */
export type Check = () => void;

export function checkUntil(signal: AbortSignal): Check {
  const end = performance.now() + limits.milliseconds;
  return () => {
    signal.throwIfAborted();
    if (performance.now() > end) throw new SpreadsheetError("damaged");
  };
}

/** Keeps only the cells that exist, so that one far away does not make a grid. */
export function rowCollector(check: Check) {
  const rows: Row[] = [];
  const columns = new Set<number>();
  return {
    add(row: Row) {
      check();
      if (row.cells.size === 0) return;
      for (const column of row.cells.keys()) columns.add(column);
      rows.push(row);
      if (rows.length > limits.rows || columns.size > limits.columns) throw new SpreadsheetError("large");
    },
    done() {
      if (rows.length === 0) throw new SpreadsheetError("empty");
      return rows.sort((one, other) => one.number - other.number);
    },
  };
}

export const textCell = (text: string): Cell | undefined =>
  text.trim() ? { kind: "text", text: text.trim().slice(0, limits.text) } : undefined;

export function columnName(index: number) {
  let name = "";
  for (let left = index + 1; left > 0; left = Math.floor((left - 1) / 26)) {
    name = String.fromCharCode(65 + ((left - 1) % 26)) + name;
  }
  return name;
}
