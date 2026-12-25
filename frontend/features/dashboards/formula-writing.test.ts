import { describe, expect, it } from "vitest";
import type { Card as EngineCard } from "@/lib/formula/panel";
import type { Card } from "./catalog";
import { formatOf, insertAt, suggestionsFor } from "./formula-writing";

const single = { state: "ready", isPartial: false, unit: "money", value: 100 } as const;
const cards: EngineCard[] = [
  { id: "a", title: "Receitas", source: single },
  {
    id: "b",
    title: "Gastos por categoria",
    source: {
      ...single,
      main: "Gastos",
      columns: [
        { name: "Categoria", unit: "text", isPerson: false },
        { name: "Cliente", unit: "text", isPerson: true },
        { name: "Gastos", unit: "money", isPerson: false },
      ],
      rows: [],
      isWhole: true,
    },
  },
];

describe("suggestionsFor", () => {
  it.each([
    ["=", []],
    ["=rec", ["Receitas"]],
    ["=s", ["SOMA", "SE", "SOMASE"]],
    ["=me", ["MÉDIA"]],
    ["=[", ["Receitas", "Gastos por categoria"]],
    ["=[cat", ["Gastos por categoria"]],
    ["=[Receitas]", []],
    ["=[gastos por categoria].", ["Categoria", "Gastos"]],
    ["=[Gastos por categoria].c", ["Categoria"]],
    ['=SE([Receitas]>0; "rec', []],
    ['=SE([Receitas]>0; "sim"; rec', ["Receitas"]],
  ])("after %s offers %j", (before, names) => {
    expect(suggestionsFor(before, cards).found.map(({ name }) => name)).toEqual(names);
  });
});

describe("insertAt", () => {
  const typed = (before: string, after: string, text: string, replaced?: number) => {
    const { text: all, caret } = insertAt(before + after, before.length, text, replaced);
    return `${all.slice(0, caret)}|${all.slice(caret)}`;
  };
  it("puts a card, a column or a function in the place of what was typed", () => {
    expect(typed("", "", "[Receitas]")).toBe("=[Receitas]|");
    expect(typed("=rec", "+1", "[Receitas]", 3)).toBe("=[Receitas]|+1");
    expect(typed("=[rec", "]+1", "[Receitas]", 4)).toBe("=[Receitas]|+1");
    expect(typed("=so", "", "SOMA()", 2)).toBe("=SOMA(|)");
    expect(typed("=so", "(1)", "SOMA()", 2)).toBe("=SOMA(|1)");
  });
});

it("guesses how to show the result", () => {
  const money: Card = { id: "a", kind: "numbers", width: 1, height: 1, measures: ["income"] };
  const count: Card = { ...money, id: "b", measures: ["count"] };
  expect(formatOf("={a}*10%", [money, count])).toBe("money");
  expect(formatOf("={a}/{b}", [money, count])).toBe("money");
  expect(formatOf("=({a}-1)/ {a}", [money, count])).toBe("percent");
  expect(formatOf("={b}+1", [money, count])).toBe("number");
});
