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

describe("formatOf", () => {
  const card = { kind: "numbers", width: 1, height: 1 } as const;
  const panel: Card[] = [
    { ...card, id: "in", measures: ["income"] },
    { ...card, id: "out", measures: ["expense"] },
    { ...card, id: "won", measures: ["count"] },
    { ...card, id: "lost", measures: ["count"] },
    { ...card, id: "part", kind: "formula", format: "percent" },
    { ...card, id: "any", kind: "formula", format: "number" },
  ];
  it.each([
    ["={in}-{out}", "money"],
    ["={in}*10%", "money"],
    ["=2*{in}+100", "money"],
    ["={in}/{won}", "money"],
    ["={in}/12", "money"],
    ["={in}*{part}", "money"],
    ["=SOMA({in}; {out})", "money"],
    ['=SOMASE({out}.Categoria; "Marketing"; {out}.Gastos)', "money"],
    ["={in}/({in}+{out})", "percent"],
    ["=({in}-{out})/{in}", "percent"],
    ["=SE({in}=0; 0; ARRED({out}/{in}; 2))", "percent"],
    ["={won}/({won}+{lost})", "percent"],
    ["=1-{out}/{in}", "percent"],
    ["={won}+{lost}", "number"],
    ["={won}*10%", "number"],
    ["={out}/{in}*100", "number"],
    ["={won}/{in}", "number"],
    ["={in}*{out}", "number"],
    ["={in}+{won}", "number"],
    ["={any}*{in}", "number"],
    ["=1/{in}", "number"],
    ["=CONT.NÚM({in}; {out})", "number"],
    ["=2+2", "number"],
  ])("%s is %s", (saved, format) => {
    expect(formatOf(saved, panel)).toBe(format);
  });
});
