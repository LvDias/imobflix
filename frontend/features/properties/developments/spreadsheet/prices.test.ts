import { describe, expect, it } from "vitest";
import { exampleOf, groupRows, importPrices, offersOf, pricedRows, rowsText, suggestedPlan, type Columns, type PricePick } from "./prices";
import type { Cell, Merge, Table } from "./table";

const plans = [
  { id: "two", name: "2 quartos com suíte" },
  { id: "three", name: "3 quartos" },
];
const columns: Columns = { header: 1, plan: 0, price: 1, down: 2, installment: 3 };
const cellOf = (value: string | number | Cell): Cell => {
  if (typeof value === "object") return value;
  return typeof value === "number" ? { kind: "number", text: String(value), value } : { kind: "text", text: value };
};
const tableOf = (rows: (string | number | Cell | null)[][], merges: Merge[] = []): Table => ({
  rows: rows.map((cells, index) => ({
    number: index + 1,
    isHidden: false,
    cells: new Map(cells.flatMap((value, column) => (value === null ? [] : [[column, cellOf(value)]]))),
  })),
  merges,
  hiddenColumns: [],
});
const titles = ["Planta", "Preço", "Entrada", "Parcela"];

function importAll(rows: Parameters<typeof tableOf>[0], picks: Record<string, PricePick> = {}, merges?: Merge[]) {
  const groups = groupRows(pricedRows(tableOf([titles, ...rows], merges), columns).rows);
  const choices = groups.map(({ name }) => suggestedPlan(name, plans) ?? "none");
  return importPrices(plans, groups, choices, picks);
}
const amount = (price: string | number | Cell) => {
  const [row] = pricedRows(tableOf([titles, ["a", price]]), columns).rows;
  return row.price.cents ?? row.price.problem;
};

describe("an amount", () => {
  it.each<[string | number, number]>([
    ["R$ 596.000,00", 59_600_000],
    ["596000", 59_600_000],
    ["1.234.567", 123_456_700],
    ["596000.50", 59_600_050],
    ["1234,5", 123_450],
    [596000, 59_600_000],
    [1000.1 + 0.2, 100_030],
    // Half a cent goes up, as Excel shows it.
    [1000.005, 100_001],
    [531029.9349, 53_102_993],
    [1.005, 101],
    // Limit: the format of the cell is not read, so the number of a day is taken as an amount.
    [46388, 4_638_800],
    [999_999_999.99, 99_999_999_999],
  ])("%s is read", (written, cents) => {
    expect(amount(written)).toBe(cents);
  });

  it.each<[string | number | Cell, string]>([
    ["1.234", "o valor pode ser lido de duas formas"],
    ["1,234", "o valor pode ser lido de duas formas"],
    ["596.000", "o valor pode ser lido de duas formas"],
    ["vendido", "o valor não serve como preço"],
    ["596,000.00", "o valor não serve como preço"],
    ["10%", "o valor não serve como preço"],
    ["0,00", "o valor não serve como preço"],
    [0, "o valor não serve como preço"],
    [-5, "o valor não serve como preço"],
    // 10% and 35%.
    [0.1, "o valor não serve como preço"],
    [0.35, "o valor não serve como preço"],
    ["531.029,934", "o valor tem mais de duas casas. Digite o preço certo"],
    ["531029.934", "o valor tem mais de duas casas. Digite o preço certo"],
    [{ kind: "other", text: "2027-01-01" }, "o valor não serve como preço"],
    [{ kind: "no-result", text: "" }, "fórmula sem resultado"],
  ])("%s is said, never guessed", (written, problem) => {
    expect(amount(written)).toBe(problem);
  });
});

describe("an amount that can be read in two ways", () => {
  const read = (written: string, separator: "." | ",", way: "thousands" | "decimals") => {
    const [row] = pricedRows(tableOf([titles, ["a", written]]), columns, { separator, way }).rows;
    return row.price.cents ?? row.price.problem;
  };
  const doubt = "o valor pode ser lido de duas formas";

  it.each<[string, "." | ",", number | string, number | string]>([
    ["596.000", ".", 59_600_000, 59_600],
    ["R$ 1.250", ".", 125_000, 125],
    ["596,000", ",", 59_600_000, 59_600],
    // It has no third decimal as money.
    ["1.234", ".", 123_400, "o valor tem mais de duas casas. Digite o preço certo"],
    // The answer was about the other separator, or no thousand starts with zero.
    ["596,000", ".", doubt, doubt],
    ["0.500", ".", doubt, doubt],
    // Never in doubt.
    ["596.000,00", ".", 59_600_000, 59_600_000],
    ["596,00", ".", 59_600, 59_600],
  ])("%s, about %s", (written, separator, thousands, decimals) => {
    expect(read(written, separator, "thousands")).toBe(thousands);
    expect(read(written, separator, "decimals")).toBe(decimals);
  });

  it("is asked with an example of the spreadsheet, that is money in both ways when there is one", () => {
    const table = tableOf([["Planta", "1.000"], ["a", "R$ 1.234"], ["b", "596.000"], ["c", 5, "7,000"]]);
    expect(exampleOf(table, columns)).toEqual({
      text: "596.000",
      separator: ".",
      thousands: "596.000,00",
      decimals: "596,00",
    });
    expect(exampleOf(tableOf([titles, ["a", "1.234"]]), columns)?.decimals).toBe("1,234");
    expect(exampleOf(tableOf([titles, ["a", 5, null, "2.500"]]), columns)?.text).toBe("2.500");
  });

  it("is not asked without one", () => {
    const table = tableOf([titles, ["596.000", "596.000,00", "596,00", 1234], ["b", "0.500", null, null, "1.000"]]);
    expect(exampleOf(table, columns)).toBeUndefined();
  });
});

it("fills one row for each floor plan, and says where it came from", () => {
  expect(importAll([["2 QUARTOS com suite", 596000, 60000, 2500]])).toEqual({
    two: { values: { price: "596.000,00", down: "60.000,00", installment: "2.500,00" }, notes: ["Preço da planilha, linha 2."] },
    three: {
      values: { price: "", down: "", installment: "" },
      notes: ["A planilha não trouxe preço para esta planta."],
    },
  });
});

describe("one row for each unit", () => {
  const units = [
    ["3 quartos", 900000, 90000],
    ["3 quartos", 850000, 85000],
    ["3 quartos", 850000, 80000],
  ];

  it("joins the ones with the same name, and gives the different prices from the lowest", () => {
    const [group] = groupRows(pricedRows(tableOf([titles, ...units]), columns).rows);
    expect(offersOf(group.rows).map(({ cents, rows }) => [cents, rows.map(({ number }) => number)])).toEqual([
      [85_000_000, [3, 4]],
      [90_000_000, [2]],
    ]);
  });

  it("uses the price that was chosen, and leaves empty a down payment that differs", () => {
    expect(importAll(units, { three: "lowest" }).three).toEqual({
      values: { price: "850.000,00", down: "", installment: "" },
      notes: ["Preço da planilha, linhas 3 e 4.", "A entrada muda entre estas linhas. Digite a certa."],
    });
    expect(importAll(units, { three: "highest" }).three.values).toEqual({
      price: "900.000,00",
      down: "90.000,00",
      installment: "",
    });
  });

  it("picks nothing when nobody chose", () => {
    const empty = {
      values: { price: "", down: "", installment: "" },
      notes: ["A planilha tem 2 preços diferentes para esta planta. Digite o certo."],
    };
    expect(importAll(units).three).toEqual(empty);
    expect(importAll(units, { three: "typed" }).three).toEqual(empty);
  });
});

describe("rows that do not agree", () => {
  it("has a down payment in one and nothing in the other", () => {
    expect(importAll([["3 quartos", 850000, 85000], ["3 quartos", 850000]]).three).toEqual({
      values: { price: "850.000,00", down: "", installment: "" },
      notes: ["Preço da planilha, linhas 2 e 3.", "A entrada muda entre estas linhas. Digite a certa."],
    });
  });

  it("has another installment with the same price", () => {
    expect(importAll([["3 quartos", 850000, 85000, 2500], ["3 quartos", 850000, 85000, 2600]]).three).toEqual({
      values: { price: "850.000,00", down: "85.000,00", installment: "" },
      notes: ["Preço da planilha, linhas 2 e 3.", "A parcela muda entre estas linhas. Digite a certa."],
    });
  });

  it("has three prices, and the one in the middle is only typed", () => {
    const rows = [["3 quartos", 900000], ["3 quartos", 800000], ["3 quartos", 850000]];
    expect(importAll(rows, { three: "lowest" }).three.notes).toEqual(["Preço da planilha, linha 3."]);
    expect(importAll(rows, { three: "highest" }).three.notes).toEqual(["Preço da planilha, linha 2."]);
    expect(importAll(rows).three.notes).toEqual(["A planilha tem 3 preços diferentes para esta planta. Digite o certo."]);
  });

  it("has two names for one floor plan", () => {
    const groups = groupRows(pricedRows(tableOf([titles, ["Final 1", 900000], ["Final 2", 800000]]), columns).rows);
    const all = (picks: Record<string, PricePick>) => importPrices(plans, groups, ["three", "three"], picks).three;
    expect(all({}).values.price).toBe("");
    expect(all({ three: "lowest" })).toMatchObject({ values: { price: "800.000,00" }, notes: ["Preço da planilha, linha 3."] });
  });
});

it("says which amounts it rounded, only of the ones that it used", () => {
  const { three } = importAll([["3 quartos", 531029.934, 53102.996], ["3 quartos", 600000.001]], { three: "lowest" });
  expect(three).toEqual({
    values: { price: "531.029,93", down: "53.103,00", installment: "" },
    notes: [
      "Preço da planilha, linha 2.",
      "Linha 2: arredondado para R$ 531.029,93.",
      "Linha 2, entrada: arredondado para R$ 53.103,00.",
    ],
  });
});

it("shows the row of each problem, and leaves it empty", () => {
  const { two, three } = importAll([
    ["2 quartos com suíte", 100000, 200000, "1.234"],
    ["3 quartos", "1.234", 5],
    ["3 quartos", null, 5],
  ]);
  expect(two).toEqual({
    values: { price: "100.000,00", down: "", installment: "" },
    notes: [
      "Preço da planilha, linha 2.",
      "Linha 2: entrada maior que o preço.",
      "Linha 2, parcela: o valor pode ser lido de duas formas.",
    ],
  });
  expect(three).toEqual({
    values: { price: "", down: "", installment: "" },
    notes: ["Linha 3: o valor pode ser lido de duas formas.", "Linha 4: sem valor."],
  });
});

it("says at most five problems, and how many more there are", () => {
  const { notes } = importAll(Array.from({ length: 8 }, () => ["3 quartos", "vendido"])).three;
  expect(notes).toHaveLength(6);
  expect(notes.at(-1)).toBe("Mais 3 avisos como estes.");
});

it("repeats a merged floor plan in its rows, and never a merged price", () => {
  const merges = [
    { top: 2, bottom: 3, left: 0, right: 0 },
    { top: 4, bottom: 5, left: 1, right: 1 },
  ];
  const rows = [
    ["2 quartos com suíte", 100000],
    [null, 200000],
    ["3 quartos", 300000],
    ["3 quartos", null, 5],
  ];
  const all = importAll(rows, { two: "highest" }, merges);
  expect(all.two.notes).toEqual(["Preço da planilha, linha 3."]);
  expect(all.three.notes).toEqual(["Preço da planilha, linha 4.", "Linha 5: sem valor."]);
});

it("leaves out the titles and the rows without any value, and says which", () => {
  const table = tableOf([["Tabela de janeiro"], titles, ["Torre A"], ["3 quartos", 1], [null, null, null, null, "obs"]]);
  const { rows, withoutValue } = pricedRows(table, { ...columns, header: 2 });
  expect(rows.map(({ number }) => number)).toEqual([4]);
  expect(withoutValue).toEqual([{ number: 3, isHidden: false }]);
});

it("takes nothing of the other columns, nor the text of the floor plan, to the form", () => {
  const table = tableOf([
    [...titles, "Comprador"],
    ["3 quartos", 1, null, null, "Maria Compradora"],
  ]);
  const { rows } = pricedRows(table, columns);
  expect(JSON.stringify(rows)).not.toContain("Maria");
  const groups = groupRows([{ ...rows[0], plan: "Maria Compradora" }]);
  expect(JSON.stringify(importPrices(plans, groups, ["three"], {}))).not.toContain("Maria");
});

it("names the rows", () => {
  const places = (...numbers: number[]) => numbers.map((number) => ({ number, isHidden: number === 9 }));
  const all = [places(4), places(4, 5), places(1, 2, 3, 4, 5), places(1, 2, 3, 4, 5, 6, 7), places(9), places(4, 9)];
  expect(all.map(rowsText)).toEqual([
    "linha 4",
    "linhas 4 e 5",
    "linhas 1, 2, 3, 4 e 5",
    "linhas 1, 2, 3, 4, 5 e mais 2",
    "linha 9 (oculta)",
    "linhas 4 e 9 (oculta)",
  ]);
});
