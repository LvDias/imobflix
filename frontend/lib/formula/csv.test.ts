import { afterEach, expect, test, vi } from "vitest";
import { csvName, csvOf, csvOfRows, downloadCsv } from "./csv";
import { calculate, type Card, type Column, type SourceValue } from "./panel";

const column = (name: string, unit: Column["unit"], isPerson = false): Column => ({ name, unit, isPerson });

function list(columns: Column[], rows: SourceValue[][], changes = {}): Card {
  const source = { state: "ready" as const, isPartial: false, unit: "money" as const, value: 0, main: "Valor", isWhole: true };
  return { id: "a", title: "Lista", source: { ...source, columns, rows, ...changes } };
}

/** The lines of the file, without the mark of the start. */
function lines(card: Card, result?: Parameters<typeof csvOf>[1]) {
  const file = csvOf(card, result)!;
  expect(file.startsWith("\ufeff")).toBe(true);
  expect(file.endsWith("\r\n")).toBe(true);
  return file.slice(1, -2).split("\r\n");
}

const ofText = (value: string) => csvOf(list([column("Nome", "text")], [[value]]))!.slice('\ufeff"Nome"\r\n'.length, -2);

test("a list goes with numbers that can be added, and an empty cell is never zero", () => {
  const columns = [column("Mês", "text"), column("Valor", "money"), column("Quantos", "number"), column("Parte", "percent")];
  const rows = [
    ["Março", 123_456_789, 3, "12.5"],
    ["Abril", -5, "0.25", -100],
    ["Maio", 0, null, null],
  ];
  expect(lines(list(columns, rows))).toEqual([
    '"Mês";"Valor";"Quantos";"Parte"',
    '"Março";1234567,89;3;12,5%',
    '"Abril";-0,05;0,25;-100%',
    '"Maio";0,00;;',
  ]);
});

test.each(["=1+1", "+1", "-1", "@SUM(A1)", "\t=1", "\tx", "\r=1", "\nx", " =1", "\u00a0=1", "\ufeff=1", "＝1", "＠x"])(
  "%j does not run in a spreadsheet",
  (value) => expect(ofText(value)).toBe(`"'${value}"`),
);

test("quotes, the separator and a line break stay inside the cell", () => {
  expect(ofText('=HYPERLINK("http://x";"y")')).toBe(`"'=HYPERLINK(""http://x"";""y"")"`);
  expect(ofText('a";=1')).toBe('"a"";=1"');
  expect(ofText("a,=1")).toBe('"a,=1"');
  expect(ofText("a\r\n=1")).toBe('"a\r\n=1"');
  expect(ofText("Ação = 1 - 2")).toBe('"Ação = 1 - 2"');
});

test("what is not a number in a column of numbers goes as text", () => {
  for (const unit of ["money", "number", "percent"] as const) {
    for (const value of ["=1", "-1+cmd", "1;=2", "1e5", "-", "", Number.NaN]) {
      const [, line] = lines(list([column("Valor", unit)], [[value]]));
      expect(line, `${unit} ${value}`).toMatch(/^".*"$/);
    }
  }
});

test("the names of the columns and the title of the card are texts too", () => {
  expect(lines(list([column("=1", "text")], []))).toEqual([`"'=1"`]);
  const source = { state: "ready" as const, isPartial: false, unit: "money" as const, value: 150 };
  expect(lines({ id: "a", title: "@Meu", source })).toEqual(['"Cartão";"Valor"', `"'@Meu";1,50`]);
  expect(lines({ id: "a", title: "Meu", source: { ...source, value: null } })[1]).toBe('"Meu";');
});

test("a column that says who a person is never leaves, nor a card that has only these", () => {
  const columns = [column("Cliente", "text", true), column("Valor", "money"), column("Telefone", "text", true)];
  const file = csvOf(list(columns, [["Bia Inventada", 100, "62900000001"]]))!;
  expect(file).toBe('\ufeff"Valor"\r\n1,00\r\n');
  expect(csvOf(list([columns[0]], [["Bia Inventada"]]))).toBeUndefined();
});

test("a file that has not everything says it, out of the table", () => {
  const card = list([column("Valor", "money")], [[100], [200]], { isWhole: false, isPartial: true });
  expect(lines(card)).toEqual([
    '"Valor"',
    "1,00",
    "2,00",
    "",
    '"Este arquivo tem só as primeiras 2 linhas do cartão."',
    '"Este cartão não cobre todos os livros."',
  ]);
});

test("what the screen says of the card goes at the end, first, and does not run either", () => {
  const card = list([column("Valor", "money")], [[100]], { isPartial: true });
  const file = csvOf(card, undefined, ["Período: dezembro de 2026.", "=1+1"])!;
  expect(file.slice(1).split("\r\n")).toEqual([
    '"Valor"',
    "1,00",
    "",
    '"Período: dezembro de 2026."',
    `"'=1+1"`,
    '"Este cartão não cobre todos os livros."',
    "",
  ]);
});

test("a formula goes with its result, and what cannot be read has no file", () => {
  const source = { state: "ready" as const, isPartial: false, unit: "money" as const, value: -1050 };
  const base: Card = { id: "a", title: "Base", source };
  const formula = (written: string, unit: "money" | "percent" = "money"): Card => ({ id: "f", title: "Conta", formula: written, unit });
  const fileOf = (card: Card, others: Card[] = [base]) => {
    const file = csvOf(card, calculate([...others, card]).get("f"));
    return file?.split("\r\n")[1];
  };
  expect(fileOf(formula("={a}*2"))).toBe('"Conta";-21,00');
  expect(fileOf(formula("=1/8", "percent"))).toBe('"Conta";12,50%');
  expect(fileOf(formula('=SE(1=1;"=cmd";"x")'))).toBe(`"Conta";"'=cmd"`);
  expect(fileOf(formula("=1/0"))).toBeUndefined();
  for (const state of ["loading", "failed", "denied"] as const) {
    const unread: Card = { ...base, source: { state } };
    expect(csvOf(unread)).toBeUndefined();
    expect(fileOf(formula("={a}"), [unread])).toBeUndefined();
  }
  expect(csvOf(formula("=1"))).toBeUndefined();
});

test("a table of a screen has the same rules, with an empty cell for what has no value", () => {
  const columns = [{ name: "=Nome", unit: "text" as const }, { name: "Valor", unit: "money" as const }];
  const file = csvOfRows(columns, [["Ação", -5], [null, null], ["@x", 0]], ["=1+1"]);
  expect(file).toBe(`\ufeff"'=Nome";"Valor"\r\n"Ação";-0,05\r\n;\r\n"'@x";0,00\r\n\r\n"'=1+1"\r\n`);
  expect(csvOfRows(columns, [], [])).toBe(`\ufeff"'=Nome";"Valor"\r\n`);
});

test("the name of the file comes from the title, with nothing a system refuses", () => {
  expect(csvName("Aluguéis do mês (2)")).toBe("imobflix-alugueis-do-mes-2.csv");
  expect(csvName("../../x\u202egnp.exe")).toBe("imobflix-x-gnp-exe.csv");
  expect(csvName("***")).toBe("imobflix-cartao.csv");
  expect(csvName("a".repeat(500)).length).toBeLessThan(80);
});

afterEach(() => vi.unstubAllGlobals());

test("the file is saved with its name and as UTF-8", () => {
  let saved: Blob | undefined;
  const createObjectURL = (file: Blob) => {
    saved = file;
    return "blob:x";
  };
  vi.stubGlobal("URL", { createObjectURL, revokeObjectURL: vi.fn() });
  const click = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (this: HTMLAnchorElement) {
    expect([this.href, this.download]).toEqual(["blob:x", "imobflix-x.csv"]);
  });
  downloadCsv("imobflix-x.csv", "\ufeffação");
  expect(click).toHaveBeenCalledOnce();
  expect(saved).toMatchObject({ type: "text/csv;charset=utf-8", size: 9 });
  click.mockRestore();
});
