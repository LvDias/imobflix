import { isList, namesOf, toSaved, type Card as EngineCard, type Unit } from "@/lib/formula/panel";
import { plain, tokensOf, treeOf, type Node } from "@/lib/formula/read";
import type { Card } from "./catalog";

export const functionNames = [
  ["SOMA", "Soma cartões ou uma coluna."],
  ["MÉDIA", "Faz a média."],
  ["MÍNIMO", "Mostra o menor número."],
  ["MÁXIMO", "Mostra o maior número."],
  ["CONT.NÚM", "Conta quantos números há."],
  ["SE", "Escolhe entre dois: SE(condição; então; senão)."],
  ["ARRED", "Arredonda: ARRED(número; casas)."],
  ["SOMASE", "Soma só as linhas iguais ao que você pedir."],
] as const;

const examples: { title: string; text: string; format: Unit }[] = [
  { title: "Resultado depois da reserva", text: "=[Resultado]-[Receitas]*10%", format: "money" },
  { title: "Quanto sobra de cada receita", text: "=SE([Receitas]=0; 0; [Resultado]/[Receitas])", format: "percent" },
  { title: "Meta do mês", text: '=SE([Receitas]>=40000; "Meta batida"; "Ainda falta")', format: "number" },
  { title: "Gasto com marketing", text: '=SOMASE([Gastos por categoria].Categoria; "Marketing"; [Gastos por categoria].Gastos)', format: "money" },
];

/** Only the ones whose cards are on this panel, by these names. */
export const examplesFor = (id: string, cards: EngineCard[]) => examples.filter(({ text }) => "saved" in toSaved(text, id, cards));

export type Suggestion = { name: string; about: string; text: string };

/**
 * What may come at the end of `before`, which is what was typed until the cursor, and how much of it is replaced. The
 * formula `own` is not offered to itself.
 */
export function suggestionsFor(before: string, cards: EngineCard[], own?: string): { found: Suggestion[]; typed: number } {
  const names = namesOf(cards);
  const card = (id: string): Suggestion => ({ name: names.get(id)!, about: "cartão", text: `[${names.get(id)}]` });
  const ids = [...names.keys()].filter((id) => id !== own);

  const column = /\[([^[\]]+)\]\.([\p{L}]*)$/u.exec(before);
  if (column) {
    const [, title, start] = column;
    const cited = cards.find(({ id }) => plain(names.get(id)!) === plain(title.trim()));
    const source = cited && "source" in cited && isList(cited.source) ? cited.source : undefined;
    const columns = source?.columns.filter(({ name, isPerson }) => !isPerson && plain(name).startsWith(plain(start))) ?? [];
    return { found: columns.map(({ name }) => ({ name, about: "coluna", text: name })), typed: start.length };
  }
  const open = /\[([^[\]]*)$/.exec(before);
  if (open) return { found: ids.filter((id) => plain(names.get(id)!).includes(plain(open[1]))).map(card), typed: open[0].length };

  const isInText = (before.match(/["“”]/g)?.length ?? 0) % 2 === 1;
  const word = /(?:^|[^\p{L}\p{N}.\]])(\p{L}[\p{L}.]*)$/u.exec(before)?.[1];
  if (!word || isInText) return { found: [], typed: 0 };
  const starts = (name: string) => plain(name).startsWith(plain(word));
  return {
    found: [
      ...ids.filter((id) => starts(names.get(id)!)).map(card),
      ...functionNames.filter(([name]) => starts(name)).map(([name, about]) => ({ name, about, text: `${name}()` })),
    ],
    typed: word.length,
  };
}

/** Puts `text` in the place of the last `typed` characters before the cursor. A function gets the cursor inside it. */
export function insertAt(formula: string, caret: number, text: string, typed = 0) {
  const before = formula.slice(0, caret - typed) || "=";
  const after = formula.slice(caret);
  // What closes it may already be there.
  const put = (text.endsWith("()") && after.startsWith("(")) || (text.endsWith("]") && after.startsWith("]")) ? text.slice(0, text.endsWith("]") ? -1 : -2) : text;
  const end = before.length + put.length;
  return { text: before + put + after, caret: put.endsWith("()") ? end - 1 : put === text ? end : end + 1 };
}

/** What a part of a formula is of. "plain" is a number typed, which takes the kind of what is beside it. */
type Kind = "money" | "count" | "ratio" | "plain" | "unknown";

const together = (kinds: Kind[]) =>
  kinds.reduce((one, other) => (one === other || other === "plain" ? one : one === "plain" ? other : "unknown"), "plain");

function kindOf(node: Node, cards: Card[]): Kind {
  const of = (each: Node) => kindOf(each, cards);
  switch (node.type) {
    case "reference": {
      const { kind, format, measures } = cards.find(({ id }) => id === node.id) ?? {};
      if (kind === "formula") return format === "money" ? "money" : format === "percent" ? "ratio" : "unknown";
      return measures?.[0] === "count" ? "count" : "money";
    }
    case "negate":
      return of(node.of);
    case "math": {
      const [left, right] = [of(node.left), of(node.right)];
      if (node.sign === "+" || node.sign === "-") return together([left, right]);
      if (left === "unknown" || right === "unknown") return "unknown";
      if (node.sign === "/") {
        if (left === right) return left === "plain" ? "plain" : "ratio";
        if (right === "plain") return left;
        return left === "money" || right === "ratio" ? left : "unknown";
      }
      // By a number typed, a part is no longer one: it is perhaps already the 83 of 83%.
      if (left === "ratio" && right === "ratio") return "ratio";
      const [other, amount] = left === "plain" || left === "ratio" ? [left, right] : [right, left];
      if (amount === "plain" || amount === "ratio") return amount === other ? "plain" : "unknown";
      return other === "plain" || other === "ratio" ? amount : amount === other ? "unknown" : "money";
    }
    case "call": {
      const [first, second, third] = node.items;
      if (node.name === "CONT.NÚM") return "count";
      if (node.name === "SE") return together([of(second), of(third)]);
      if (node.name === "ARRED") return of(first);
      return node.name === "SOMASE" ? of(third) : together(node.items.map(of));
    }
    default:
      return "plain";
  }
}

/**
 * How to show the result until the person says it: like divided by like is a percentage. What cannot be told is a number,
 * and never money.
 */
export function formatOf(saved: string, cards: Card[]): Unit {
  const kind = kindOf(treeOf(tokensOf(saved, "saved")), cards);
  return kind === "money" ? "money" : kind === "ratio" ? "percent" : "number";
}
