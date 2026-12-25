import { afterEach, describe, expect, it, vi } from "vitest";
import { xlsxOf, xlsxParts, zipOf, type SheetExample } from "@/test/spreadsheet";
import { readSpreadsheet } from "./read-spreadsheet";
import { columnName, limits, problems } from "./table";

const never = new AbortController().signal;
const fileOf = (content: BlobPart, name = "tabela.xlsx") => new File([content], name);
const read = (content: BlobPart, name?: string, sheet?: number) => readSpreadsheet(fileOf(content, name), sheet, never);
const readSheet = async (sheet: SheetExample) => (await read(xlsxOf(sheet))).table!;
const textsOf = (table: { rows: { cells: Map<number, { text: string }> }[] }) =>
  table.rows.map(({ cells }) => [...cells.values()].map(({ text }) => text));

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("a spreadsheet of Excel", () => {
  it("reads texts, numbers and formulas by their stored result, at their rows", async () => {
    const table = await readSheet({
      rows: [
        ["Planta", "Preço"],
        [],
        ["2 quartos <img onerror=x> & cia", 596000.5],
        ["3 quartos", { xml: '<c><f>B3*2</f><v>1192001</v></c>' }],
        ["4 quartos", { xml: "<c><f>B4*2</f></c>" }],
        ["Studio", { xml: '<c t="e"><f>Z1</f><v>#REF!</v></c>' }],
        ["Loja", { xml: '<c t="b"><v>1</v></c>' }],
        ["Sem conta", { xml: "<c><f>B4*2</f><v></v></c>" }],
        ["Vazia", { xml: '<c t="str"><f>""</f><v></v></c>' }],
      ],
    });
    expect(table.rows.map(({ number }) => number)).toEqual([1, 3, 4, 5, 6, 7, 8, 9]);
    expect(table.rows[1].cells.get(0)).toEqual({ kind: "text", text: "2 quartos <img onerror=x> & cia" });
    expect(table.rows.slice(1).map(({ cells }) => cells.get(1))).toEqual([
      { kind: "number", text: "596000.5", value: 596000.5 },
      { kind: "number", text: "1192001", value: 1192001 },
      { kind: "no-result", text: "" },
      { kind: "no-result", text: "" },
      { kind: "other", text: "1" },
      { kind: "no-result", text: "" },
      undefined,
    ]);
  });

  it("reads the shared texts, in pieces and without the reading aid", async () => {
    const shared = '<si><t>Planta</t></si><si><r><t>2 </t></r><r><t>quartos</t></r><rPh sb="0" eb="1"><t>x</t></rPh></si>';
    const rows = [[{ xml: '<c t="s"><v>0</v></c>' }], [{ xml: '<c t="s"><v>1</v></c>' }]];
    const { table } = await read(zipOf(xlsxParts([{ rows }], shared)));
    expect(textsOf(table!)).toEqual([["Planta"], ["2 quartos"]]);
  });

  it("says the names of the sheets, and which is hidden, before reading one", async () => {
    const book = xlsxOf({ name: "Capa", rows: [["Oi"]] }, { name: "Preços", state: "hidden", rows: [["Planta"]] });
    expect(await read(book)).toEqual({
      sheets: [
        { name: "Capa", isHidden: false },
        { name: "Preços", isHidden: true },
      ],
      table: undefined,
    });
    expect(textsOf((await read(book, undefined, 1)).table!)).toEqual([["Planta"]]);
  });

  it("keeps the merged cells and what is hidden", async () => {
    const table = await readSheet({
      rows: [["Planta"], ["2 quartos"], [null, 1]],
      hiddenRows: [3],
      before: '<cols><col min="2" max="3" hidden="1"/></cols>',
      extra: '<mergeCells><mergeCell ref="A2:A3"/></mergeCells>',
    });
    expect(table.merges).toEqual([{ top: 2, bottom: 3, left: 0, right: 0 }]);
    expect(table.rows.map(({ isHidden }) => isHidden)).toEqual([false, false, true]);
    expect(table.hiddenColumns).toEqual([{ from: 1, to: 2 }]);
  });

  it("does not make a grid for a cell far away", async () => {
    const xml = '<worksheet xmlns="x"><sheetData><row r="1048576"><c r="XFD1048576"><v>5</v></c></row></sheetData></worksheet>';
    const parts = xlsxParts([{ rows: [] }]).map(([name, text]): [string, string] => [name, name.includes("sheet1") ? xml : text]);
    const { table } = await read(zipOf(parts, { isStored: true }));
    expect(table!.rows).toHaveLength(1);
    expect([...table!.rows[0].cells.keys()]).toEqual([16_383]);
    expect(columnName(16_383)).toBe("XFD");
    expect([0, 25, 26, 701, 702].map(columnName)).toEqual(["A", "Z", "AA", "ZZ", "AAA"]);
  });
});

describe("a CSV", () => {
  it.each([
    ["semicolons", 'Planta;Preço\r\n"2 ""q""; suíte";596.000,00\r\n\r\n3 quartos;1,5\r\n', ['2 "q"; suíte', "596.000,00"]],
    ["tabs", "Planta\tPreço\n2 quartos\t596.000,00", ["2 quartos", "596.000,00"]],
    ["commas", 'Planta,Preço\n2 quartos,"596.000,00"', ["2 quartos", "596.000,00"]],
    ["a line break inside a cell", 'Planta;Preço\n"2\nquartos";1', ["2\nquartos", "1"]],
  ])("with %s", async (_, text, second) => {
    const { sheets, table } = await read(text, "tabela.csv");
    expect(sheets).toEqual([]);
    expect(textsOf(table!).slice(0, 2)).toEqual([["Planta", "Preço"], second]);
  });

  it("counts the empty rows, as the spreadsheet does", async () => {
    const { table } = await read("Planta;Preço\n\n2 quartos;1", "tabela.csv");
    expect(table!.rows.map(({ number }) => number)).toEqual([1, 3]);
  });

  it("reads the accents in both ways that Excel saves", async () => {
    const text = "Preço;Suíte";
    const latin = Uint8Array.from(text, (letter) => letter.charCodeAt(0));
    expect(textsOf((await read(latin, "tabela.csv")).table!)).toEqual([["Preço", "Suíte"]]);
    expect(textsOf((await read(`\uFEFF${text}`, "tabela.csv")).table!)).toEqual([["Preço", "Suíte"]]);
  });

  it("cuts a long text", async () => {
    const { table } = await read(`${"a".repeat(600)};b`, "tabela.csv");
    expect(table!.rows[0].cells.get(0)!.text).toHaveLength(limits.text);
  });
});

describe("what is refused, and why", () => {
  const book = xlsxOf({ rows: [["Planta"]] });
  const withPart = (name: string, content: string | Uint8Array): Uint8Array<ArrayBuffer> =>
    zipOf([...xlsxParts([{ rows: [["Planta"]] }]).filter(([other]) => other !== name), [name, content]]);
  const sheet = "xl/worksheets/sheet1.xml";

  it.each<[string, BlobPart, string, string]>([
    ["another type", "x", "tabela.pdf", problems.type],
    ["a zip that is not a spreadsheet", zipOf([["a.txt", "x"]]), "tabela.xlsx", problems.type],
    ["a text called XLSX", "Planta;Preço", "tabela.xlsx", problems.type],
    ["a spreadsheet called CSV", book, "tabela.csv", problems.type],
    ["a PDF called CSV", "%PDF-1.7", "tabela.csv", problems.type],
    ["bytes called CSV", Uint8Array.of(65, 0, 66), "tabela.csv", problems.type],
    ["the old Excel", "x", "tabela.xls", problems.locked],
    ["a password", Uint8Array.of(0xd0, 0xcf, 0x11, 0xe0, 0), "tabela.xlsx", problems.locked],
    ["a locked part", zipOf(xlsxParts([{ rows: [["a"]] }]), { isLocked: true }), "tabela.xlsx", problems.locked],
    ["macros, by the name", book, "tabela.xlsm", problems.macros],
    ["macros inside", withPart("xl/vbaProject.bin", "x"), "tabela.xlsx", problems.macros],
    ["more than 5 MB", new Uint8Array(limits.file + 1), "tabela.xlsx", problems.heavy],
    ["a file cut in the middle", book.slice(0, 200), "tabela.xlsx", problems.damaged],
    ["a part twice", zipOf([...xlsxParts([{ rows: [["a"]] }]), ["XL/workbook.xml", "x"]]), "tabela.xlsx", problems.damaged],
    ["XML that does not close", withPart(sheet, "<worksheet><sheetData>"), "tabela.xlsx", problems.damaged],
    [
      "entities that multiply",
      withPart(sheet, '<!DOCTYPE x [<!ENTITY a "aaaa"><!ENTITY b "&a;&a;">]><worksheet>&b;</worksheet>'),
      "tabela.xlsx",
      problems.damaged,
    ],
    ["a quote that does not close", 'Planta;"Preço\n1;2', "tabela.csv", problems.damaged],
    ["nothing written", xlsxOf({ rows: [[], [null]] }), "tabela.xlsx", problems.empty],
    ["an empty CSV", "", "tabela.csv", problems.empty],
    ["too many rows", "a;b\n".repeat(limits.rows + 1), "tabela.csv", problems.large],
    ["too many columns", Array(limits.columns + 1).fill("a").join(";"), "tabela.csv", problems.large],
    [
      "too many sheets, before their links are looked at",
      zipOf([["xl/workbook.xml", `<workbook xmlns="urn:sheet">${"<sheet/>".repeat(limits.sheets + 1)}</workbook>`]]),
      "tabela.xlsx",
      problems.large,
    ],
    ["too many sheets", xlsxOf(...Array.from({ length: limits.sheets + 1 }, () => ({ rows: [["a"]] }))), "tabela.xlsx", problems.large],
    [
      "too many parts",
      zipOf(Array.from({ length: limits.entries + 1 }, (_, index): [string, string] => [`a${index}`, ""]), { isStored: true }),
      "tabela.xlsx",
      problems.large,
    ],
  ])("%s", async (_, content, name, message) => {
    await expect(read(content, name)).rejects.toThrow(message);
  });

  it("a small file that grows past the limit, whatever the size it declares", async () => {
    const parts = xlsxParts([{ rows: [["a"]] }]).map(([name, text]): [string, string | Uint8Array] => [
      name,
      name === sheet ? new Uint8Array(limits.part + 1).fill(32) : text,
    ]);
    const bomb = zipOf(parts, { declaredSize: 10 });
    expect(bomb.length).toBeLessThan(100_000);
    await expect(read(bomb)).rejects.toThrow(problems.large);
  });

  it("a browser that does not unpack", async () => {
    vi.stubGlobal("DecompressionStream", undefined);
    await expect(read(book)).rejects.toThrow(problems.browser);
  });

  it("a reading that takes too long", async () => {
    let now = 0;
    vi.spyOn(performance, "now").mockImplementation(() => (now += limits.milliseconds));
    await expect(read(book)).rejects.toThrow(problems.damaged);
  });

  it("never with what is in the file, nor its name", async () => {
    const failure = await read(withPart(sheet, "<worksheet>Maria Compradora"), "Maria.xlsx").catch((error: Error) => error);
    expect(String(failure)).not.toContain("Maria");
  });
});

it("stops when the person gives up", async () => {
  const controller = new AbortController();
  const reading = readSpreadsheet(fileOf(xlsxOf({ rows: [["a"]] })), undefined, controller.signal);
  controller.abort();
  await expect(reading).rejects.toHaveProperty("name", "AbortError");
});
