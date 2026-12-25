import { isList, namesOf, toSaved, type Card as EngineCard, type Unit } from "@/lib/formula/panel";
import { plain } from "@/lib/formula/read";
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

/** What may come at the end of `before`, which is what was typed until the cursor, and how much of it is replaced. */
export function suggestionsFor(before: string, cards: EngineCard[]): { found: Suggestion[]; typed: number } {
  const names = namesOf(cards);
  const card = (id: string): Suggestion => ({ name: names.get(id)!, about: "cartão", text: `[${names.get(id)}]` });
  const ids = [...names.keys()];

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

/** Until the person says how to show it: money divided by money is a part, and what only counts has no "R$". */
export function formatOf(saved: string, cards: Card[]): Unit {
  const isMoney = ({ kind, format, measures }: Card) => (kind === "formula" ? format === "money" : measures?.[0] !== "count");
  const cited = cards.filter(({ id }) => saved.includes(`{${id}}`));
  if (!cited.some(isMoney)) return "number";
  return cited.some((card) => isMoney(card) && new RegExp(`/\\s*\\{${card.id}\\}`).test(saved)) ? "percent" : "money";
}
