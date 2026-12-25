import { readCsv } from "./csv";
import { checkUntil, limits, SpreadsheetError, type Check, type Table } from "./table";
import { openWorkbook, type SheetInfo } from "./xlsx";

const startsWith = (bytes: Uint8Array, start: number[]) => start.every((byte, index) => bytes[index] === byte);
const zipStart = [0x50, 0x4b, 0x03, 0x04];
// A file with a password starts as the ones before 2007.
const oldExcelStart = [0xd0, 0xcf, 0x11, 0xe0];
const pdfStart = [0x25, 0x50, 0x44, 0x46];

export type Read = { sheets: SheetInfo[]; table?: Table };

async function read(file: File, sheet: number | undefined, check: Check): Promise<Read> {
  const extension = file.name.toLowerCase().split(".").at(-1) ?? "";
  if (["xlsm", "xltm", "xlam"].includes(extension)) throw new SpreadsheetError("macros");
  if (extension === "xls") throw new SpreadsheetError("locked");
  if (extension !== "xlsx" && extension !== "csv") throw new SpreadsheetError("type");
  if (file.size > limits.file) throw new SpreadsheetError("heavy");
  const bytes = new Uint8Array(await file.arrayBuffer());
  check();
  if (startsWith(bytes, oldExcelStart)) throw new SpreadsheetError("locked");
  if (extension === "csv") {
    if (startsWith(bytes, zipStart) || startsWith(bytes, pdfStart)) throw new SpreadsheetError("type");
    return { sheets: [], table: readCsv(bytes, check) };
  }
  if (!startsWith(bytes, zipStart)) throw new SpreadsheetError("type");
  if (typeof DecompressionStream === "undefined") throw new SpreadsheetError("browser");
  const workbook = await openWorkbook(bytes, check);
  const chosen = workbook.sheets.length === 1 ? 0 : sheet;
  return { sheets: workbook.sheets, table: chosen === undefined ? undefined : await workbook.read(chosen) };
}

/**
 * Reads it here, in the browser: nothing of the file goes to the API. Without `sheet`, a file with more than one answers
 * only their names. Nothing is calculated and no link is followed.
 */
export async function readSpreadsheet(file: File, sheet: number | undefined, signal: AbortSignal): Promise<Read> {
  try {
    return await read(file, sheet, checkUntil(signal));
  } catch (error) {
    if (signal.aborted || error instanceof SpreadsheetError) throw error;
    // Bytes missing, a part that does not unpack, or a file that changed after it was chosen.
    throw new SpreadsheetError("damaged");
  }
}
