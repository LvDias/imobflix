import {
  add as added,
  compare,
  decimal,
  divide as divided,
  FormulaError,
  fromUnits,
  isLong,
  multiply as multiplied,
  negate,
  round,
  toUnits,
  whole,
  zero,
  type Fraction,
} from "./number";
import { plain, tokensOf, treeOf, withoutInvisible, type Comparison, type Node, type Reference, type Writing } from "./read";

export const MAX_ROWS = 1_000;
/** Of the whole panel. A row read is one step, and so is each number or sign of a formula. */
export const MAX_STEPS = 30_000;
// What an operation with a long number costs in time, next to a step.
const STEPS_OF_LONG = 300;
export const MAX_FORMULAS = 30;
const MAX_UNITS = BigInt("99999999999999");
// What a card that is not money hands to the others: more than it shows, and still a small number.
const PLACES_HANDED = 10;

export type Unit = "money" | "number" | "percent";
/**
 * Money is in cents, an integer. The others are an integer or a decimal with a point, up to 10 places, and "12.5" in
 * percent is 12.5%. Null is without a value, and never zero.
 */
export type SourceValue = number | string | null;
/** A column that says who a person is (customer, broker, tenant, owner) does not exist for a formula. */
export type Column = { name: string; unit: Unit | "text"; isPerson: boolean };

type Unread = { state: "loading" | "failed" | "denied" };
type Single = { state: "ready"; isPartial: boolean; unit: Unit; value: SourceValue };
/**
 * `value` is the total, also when the rows are not all here. The name of a column is one word. `main` is the column read
 * when a function gets only the card.
 */
type List = Single & { columns: Column[]; main: string; rows: SourceValue[][]; isWhole: boolean };
/** The state of the last reading. A card that lost its access or failed has no older number to use. */
export type Source = Unread | Single | List;

/** `formula` as it is saved: each card by its id, between braces. */
export type Card = { id: string; title: string } & ({ source: Source } | { formula: string; unit: Unit });

export type Result =
  | { state: "loading" }
  | { state: "denied" | "failed" | "error"; message: string }
  | {
      state: "ready";
      /** `units` are cents, or hundredths of the number or of the percentage: always an exact integer. */
      value: { unit: Unit; units: number } | { text: string };
      /** Some card does not cover everything. */
      isPartial: boolean;
      notes: string[];
    };

type Value = Fraction | string;
type Calculated = { result: Result; value?: Value };

const denied = "Você não tem mais acesso a estes dados.";
const mismatch = "Compare texto com texto e número com número.";

function freeName(base: string, taken: Set<string>) {
  let name = base;
  for (let number = 2; taken.has(plain(name)); number++) name = `${base} (${number})`;
  taken.add(plain(name));
  return name;
}

/** The name of each card in a formula: its title, with a number when another card has the same one. */
export function namesOf(cards: Pick<Card, "id" | "title">[]) {
  const taken = new Set<string>();
  return new Map(
    cards.map(({ id, title }) => [id, freeName(title.normalize("NFC").replace(/\[/g, "(").replace(/\]/g, ")").trim(), taken)]),
  );
}

function rewritten(text: string, from: Writing, write: (card: string) => string) {
  let done = 0;
  let result = "";
  for (const { type, value, start, end } of tokensOf(text, from)) {
    if (type !== "reference" && type !== "text") continue;
    // Straight quotes, whatever the phone typed: the server looks for the cards outside them.
    result += text.slice(done, start) + (type === "text" ? `"${value}"` : write(value));
    // The end of a card has its column too, and a text may have lost what nobody sees.
    done = type === "text" ? end : start + value.length + 2;
  }
  return result + text.slice(done);
}

/** What the person edits, from what is saved. A card that was removed becomes a name that no card has. */
export function toTyped(saved: string, cards: Card[]) {
  const names = namesOf(cards);
  const removed = freeName("cartão removido", new Set([...names.values()].map(plain)));
  return rewritten(saved, "saved", (id) => `[${names.get(id) ?? removed}]`);
}

/** What to save for the card `id`, or what is wrong with it. */
export function toSaved(typed: string, id: string, cards: Card[]): { saved: string } | { message: string } {
  try {
    const names = namesOf(cards);
    const ids = new Map([...names].map(([card, name]) => [plain(name), card]));
    const saved = rewritten(typed.normalize("NFC"), "typed", (name) => {
      const card = ids.get(plain(name.trim()));
      if (!card) throw new FormulaError(`Não há um cartão chamado "${name.trim()}" neste painel.`);
      return `{${card}}`;
    });
    refuseLoosePercent(treeOf(tokensOf(saved, "saved")), new Map(cards.map((card) => [card.id, card])), names);
    const loop = loopFrom(id, citedBy(cards).set(id, referencesIn(saved)), names);
    return loop ? { message: loop } : { saved };
  } catch (error) {
    return { message: messageOf(error) };
  }
}

function messageOf(error: unknown) {
  if (error instanceof FormulaError) return error.message;
  throw error;
}

function referencesIn(formula: string) {
  return [...new Set(tokensOf(formula, "saved").flatMap(({ type, value }) => (type === "reference" ? [value] : [])))];
}

/** The cards that each formula cites. One that cannot be read has its own message, and leads nowhere. */
function citedBy(cards: Card[]) {
  const cited = new Map<string, string[]>();
  for (const card of cards) {
    if (!("formula" in card)) continue;
    try {
      cited.set(card.id, referencesIn(card.formula));
    } catch (error) {
      messageOf(error);
    }
  }
  return cited;
}

/** The way from a card back to itself, in words. */
function loopFrom(id: string, cited: Map<string, string[]>, names: Map<string, string>) {
  const cameFrom = new Map<string, string>();
  const waiting = [id];
  for (let current = waiting.pop(); current !== undefined; current = waiting.pop()) {
    for (const next of cited.get(current) ?? []) {
      if (next === id) {
        const way = [id];
        for (let step: string | undefined = current; step !== undefined && step !== id; step = cameFrom.get(step)) way.unshift(step);
        return `Esta fórmula depende dela mesma: ${[id, ...way].map((one) => names.get(one)).join(" → ")}.`;
      }
      if (!cameFrom.has(next)) {
        cameFrom.set(next, current);
        waiting.push(next);
      }
    }
  }
  return undefined;
}

type ById = Map<string, Card>;

/** Money or how many: not a part of something, as a percentage or one card divided by another. */
function isAmount(node: Node, byId: ById): boolean {
  switch (node.type) {
    case "reference": {
      const card = byId.get(node.id);
      const read = card && "source" in card ? card.source : card;
      return !(read && "unit" in read && read.unit === "percent");
    }
    case "negate":
      return isAmount(node.of, byId);
    case "math":
      if (node.sign === "/") return isAmount(node.left, byId) && !isAmount(node.right, byId);
      return isAmount(node.left, byId) || isAmount(node.right, byId);
    case "call": {
      const from = node.name === "SE" ? 1 : node.name === "SOMASE" ? 2 : 0;
      return node.items.slice(from).some((item) => isAmount(item, byId));
    }
    default:
      return false;
  }
}

/** "[Receitas]-10%" takes ten cents, as in a spreadsheet, and who types it means a tenth. */
function refuseLoosePercent(node: Node, byId: ById, names: Map<string, string>): void {
  const check = (one: Node) => refuseLoosePercent(one, byId, names);
  if (node.type === "call") return node.items.forEach(check);
  if (node.type === "negate" || node.type === "percent") return check(node.of);
  if (node.type !== "math" && node.type !== "compare") return;
  check(node.left);
  check(node.right);
  if (node.sign !== "+" && node.sign !== "-") return;
  for (const [side, amount] of [[node.right, node.left], [node.left, node.right]]) {
    let [rate, sign]: [Node, string] = [side, node.sign];
    for (; rate.type === "negate"; rate = rate.of) sign = sign === "+" ? "-" : "+";
    if (rate.type !== "percent" || rate.of.type !== "number" || !isAmount(amount, byId)) continue;
    const { top, bottom } = rate.of.value;
    const percent = (Number(top) / Number(bottom)).toLocaleString("pt-BR", { useGrouping: false, maximumFractionDigits: 10 });
    const whose = amount.type === "reference" && !amount.column ? `[${names.get(amount.id)}]` : "(a conta)";
    throw new FormulaError(`Para ${sign === "-" ? "tirar" : "somar"} ${percent}%, escreva ${whose}*(1${sign}${percent}%).`);
  }
}

export const isList = (source: Source): source is List => "rows" in source;

function amountOf(value: number | string, unit: Unit, name: string): Fraction {
  const isExact = typeof value === "number" ? Number.isSafeInteger(value) : unit !== "money" && /^-?\d{1,20}(\.\d{1,10})?$/.test(value);
  // A card that breaks what it promises is a failure to read, and never a wrong number.
  if (!isExact) throw new FormulaError(`"${name}" não carregou.`);
  const text = String(value);
  const amount = text.startsWith("-") ? negate(decimal(text.slice(1), ".")) : decimal(text, ".");
  return unit === "number" ? amount : divided(amount, whole(100));
}

const sameText = (text: string) => withoutInvisible(text).normalize("NFC").trim().toLocaleLowerCase("pt-BR");

function holds(sign: Comparison, order: number) {
  if (sign === "=") return order === 0;
  if (sign === "<>") return order !== 0;
  if (sign === "<") return order < 0;
  if (sign === "<=") return order <= 0;
  return sign === ">" ? order > 0 : order >= 0;
}

function matches(sign: Comparison, left: Value, right: Value) {
  if (typeof left !== "string" && typeof right !== "string") return holds(sign, compare(left, right));
  if (typeof left !== "string" || typeof right !== "string") throw new FormulaError(mismatch);
  return holdsText(sign, sameText(left), sameText(right));
}

/** Of two texts that already went through `sameText`. */
function holdsText(sign: Comparison, left: string, right: string) {
  if (sign !== "=" && sign !== "<>") throw new FormulaError(mismatch);
  return holds(sign, Number(left !== right));
}

/** "40,000" is forty, and forty thousand for who writes thousands with a comma. Never "0,125", which is only a decimal. */
function noteThousands(typed: string, notes: Set<string>) {
  if (!/^[1-9]\d{0,2},\d{3}$/.test(typed)) return;
  const read = typed.replace(/,?0+$/, "");
  const how = read === typed ? "com três casas decimais" : `como ${read}`;
  notes.add(`Lemos ${typed} ${how}. Para ${typed.replace(",", ".")}, escreva ${typed.replace(",", "")}.`);
}

/** The criterion of SOMASE: a number, a text, or either after a sign, as ">100". */
function criterionOf(value: Value, isText: boolean, notes: Set<string>): { sign: Comparison; value: Value } {
  if (typeof value !== "string") return { sign: "=", value };
  if (/[*?]/.test(value)) throw new FormulaError("Escreva o texto inteiro, sem * nem ?.");
  const signs: Comparison[] = ["<=", ">=", "<>", "<", ">", "="];
  const sign = signs.find((one) => value.trim().startsWith(one));
  const rest = value.trim().slice(sign?.length ?? 0).trim();
  if (isText) return { sign: sign ?? "=", value: rest };
  const [, minus, digits, percent] = /^(-?)(\d{1,20}(?:,\d{1,10})?)(%?)$/.exec(rest) ?? [];
  if (!digits) throw new FormulaError(mismatch);
  if (!percent) noteThousands(digits, notes);
  const amount = divided(decimal(digits, ","), whole(percent ? 100 : 1));
  return { sign: sign ?? "=", value: minus ? negate(amount) : amount };
}

/** The result of every card with a formula, by its id. */
export function calculate(cards: Card[]): Map<string, Result> {
  const names = namesOf(cards);
  const byId = new Map(cards.map((card) => [card.id, card]));
  const done = new Map<string, Calculated>();
  const formulas = cards.filter((card) => "formula" in card);
  // The texts of a column, ready to compare: thirty formulas over the same list prepare them once.
  const texts = new Map<List, Map<number, string[]>>();
  let steps = 0;

  function spend(count: number) {
    steps += count;
    if (steps > MAX_STEPS) throw new FormulaError("Este painel tem contas demais. Tire uma fórmula ou use listas menores.");
  }

  const counted = (operation: typeof added) => (a: Fraction, b: Fraction) => {
    if (isLong(a) || isLong(b)) spend(STEPS_OF_LONG);
    return operation(a, b);
  };
  const [add, multiply, divide] = [added, multiplied, divided].map(counted);

  function calculated(id: string): Calculated {
    const before = done.get(id);
    if (before) return before;
    const card = byId.get(id);
    if (!card || !("formula" in card)) throw new Error(`not a formula: ${id}`);
    let found: Calculated;
    try {
      found = loops.has(id) ? { result: { state: "error", message: loops.get(id)! } } : ofFormula(card);
    } catch (error) {
      found = { result: { state: "error", message: messageOf(error) } };
    }
    done.set(id, found);
    return found;
  }

  /** Every cited card, also in the part of SE that is not used: what cannot be read is never told apart by the result. */
  function stopping(cited: string[]): Result | undefined {
    const states = cited.map((id): Result | Source => {
      const card = byId.get(id);
      if (!card) return { state: "error", message: "Um cartão usado aqui foi removido. Edite a fórmula." };
      return "formula" in card ? calculated(id).result : card.source;
    });
    if (states.some(({ state }) => state === "denied")) return { state: "denied", message: denied };
    const failed = states.findIndex(({ state }) => state === "failed");
    if (failed >= 0) {
      const state = states[failed];
      return { state: "failed", message: "message" in state ? state.message : `"${names.get(cited[failed])}" não carregou.` };
    }
    if (states.some(({ state }) => state === "loading")) return { state: "loading" };
    const wrong = states.findIndex(({ state }) => state === "error");
    if (wrong < 0) return undefined;
    const name = names.get(cited[wrong]);
    const removed = states[wrong] as { message: string };
    return { state: "error", message: name ? `Corrija antes a fórmula de "${name}".` : removed.message };
  }

  function ofFormula(card: Extract<Card, { formula: string }>): Calculated {
    const tokens = tokensOf(card.formula, "saved");
    const tree = treeOf(tokens);
    const cited = citations.get(card.id)!;
    const stopped = stopping(cited);
    if (stopped) return { result: stopped };
    refuseLoosePercent(tree, byId, names);
    const notes = new Set<string>();
    // Of the whole formula, also the part of SE that is not used now.
    tokens.forEach(({ type, value }, index) => {
      if (type === "number" && tokens[index + 1].value !== "%") noteThousands(value, notes);
    });
    const value = single(tree, notes);
    const isPartial = cited.some((id) => {
      const read = sourceOrResult(id);
      return "isPartial" in read && read.isPartial;
    });
    const ready = { state: "ready" as const, isPartial, notes: [...notes] };
    if (typeof value === "string") return { value, result: { ...ready, value: { text: value } } };
    const shown = card.unit === "percent" ? multiplied(value, whole(100)) : value;
    const units = toUnits(shown, 2);
    if (units > MAX_UNITS || units < -MAX_UNITS) throw new FormulaError("O resultado é grande demais para mostrar.");
    return {
      // Money hands over what it shows, so that adding the cards by hand gives the same.
      value: card.unit === "money" ? fromUnits(units, 2) : round(value, PLACES_HANDED),
      result: { ...ready, value: { unit: card.unit, units: Number(units) } },
    };
  }

  function sourceOrResult(id: string) {
    const card = byId.get(id)!;
    return "formula" in card ? calculated(id).result : card.source;
  }

  /** The list and the place of the column, or undefined when the card has a single value. */
  function columnOf({ id, column }: Reference) {
    const name = names.get(id)!;
    const card = byId.get(id)!;
    const source = "source" in card ? card.source : undefined;
    const list = source && isList(source) ? source : undefined;
    const index = list?.columns.findIndex((one) => !one.isPerson && plain(one.name) === plain(column ?? list.main)) ?? -1;
    if (index < 0 && (list || column)) throw new FormulaError(`O cartão "${name}" não tem a coluna "${column ?? list?.main}".`);
    if (!list) return undefined;
    if (!list.isWhole) throw new FormulaError(`"${name}" mostra só uma parte. Use um cartão com a lista inteira.`);
    if (list.rows.length > MAX_ROWS) throw new FormulaError(`"${name}" tem linhas demais para uma fórmula.`);
    return { list, index, unit: list.columns[index].unit, name };
  }

  function textsOf(list: List, index: number) {
    const ofList = texts.get(list) ?? new Map<number, string[]>();
    texts.set(list, ofList);
    const ready = ofList.get(index) ?? list.rows.map((row) => sameText(String(row[index])));
    ofList.set(index, ready);
    return ready;
  }

  function single(node: Node, notes: Set<string>): Value {
    spend(1);
    switch (node.type) {
      case "number":
      case "text":
        return node.value;
      case "reference": {
        if (node.column && columnOf(node))
          throw new FormulaError(`"${names.get(node.id)}" tem várias linhas. Use SOMA ou outra função.`);
        const card = byId.get(node.id)!;
        if ("formula" in card) return calculated(node.id).value!;
        const { unit, value } = card.source as Single;
        if (value === null) throw new FormulaError(`"${names.get(node.id)}" ainda não tem valor.`);
        return amountOf(value, unit, names.get(node.id)!);
      }
      case "negate":
        return negate(number(node.of, notes));
      case "percent":
        return divide(number(node.of, notes), whole(100));
      case "math": {
        const [left, right] = [number(node.left, notes), number(node.right, notes)];
        if (node.sign === "+") return add(left, right);
        if (node.sign === "-") return add(left, negate(right));
        return node.sign === "*" ? multiply(left, right) : divide(left, right);
      }
      case "compare":
        throw new Error("a comparison has no value");
      case "call":
        return call(node, notes);
    }
  }

  function number(node: Node, notes: Set<string>): Fraction {
    const value = single(node, notes);
    if (typeof value === "string") throw new FormulaError("Aqui precisa ser um número.");
    return value;
  }

  function numbers(items: Node[], notes: Set<string>) {
    return items.flatMap((item) => {
      const column = item.type === "reference" ? columnOf(item) : undefined;
      if (!column) return [number(item, notes)];
      const { list, index, unit, name } = column;
      if (unit === "text") throw new FormulaError("Aqui precisa ser um número.");
      spend(list.rows.length);
      return list.rows.flatMap((row) => (row[index] === null ? [] : [amountOf(row[index], unit, name)]));
    });
  }

  function call({ name, items }: Extract<Node, { type: "call" }>, notes: Set<string>): Value {
    if (name === "SE") {
      const [condition, then, otherwise] = items;
      if (condition.type !== "compare") throw new Error("the condition is a comparison");
      const isTrue = matches(condition.sign, single(condition.left, notes), single(condition.right, notes));
      return single(isTrue ? then : otherwise, notes);
    }
    if (name === "SOMASE") return sumIf(items, notes);
    if (name === "ARRED") {
      const places = number(items[1], notes);
      const found = [0, 1, 2, 3, 4].find((one) => compare(places, whole(one)) === 0);
      if (found === undefined) throw new FormulaError("ARRED aceita de 0 a 4 casas.");
      return round(number(items[0], notes), found);
    }
    const all = numbers(items, notes);
    if (name === "CONT.NÚM") return whole(all.length);
    if (name === "SOMA") return all.reduce(add, zero);
    if (all.length === 0) throw new FormulaError("Não há números para calcular.");
    if (name === "MÉDIA") return divide(all.reduce(add, zero), whole(all.length));
    const wanted = name === "MÍNIMO" ? -1 : 1;
    return all.reduce((best, one) => (compare(one, best) === wanted ? one : best));
  }

  function sumIf([where, criterion, what]: Node[], notes: Set<string>) {
    const [tested, summed] = [where, what].map((node) => (node.type === "reference" ? columnOf(node) : undefined));
    if (!tested || !summed || tested.list !== summed.list) throw new FormulaError("SOMASE precisa de duas colunas do mesmo cartão.");
    if (summed.unit === "text") throw new FormulaError("Aqui precisa ser um número.");
    const wanted = criterionOf(single(criterion, notes), tested.unit === "text", notes);
    spend(tested.list.rows.length);
    const labels = tested.unit === "text" ? textsOf(tested.list, tested.index) : undefined;
    const wantedText = typeof wanted.value === "string" ? sameText(wanted.value) : "";
    let total = zero;
    let hasText = false;
    for (const [place, row] of tested.list.rows.entries()) {
      const [cell, amount] = [row[tested.index], row[summed.index]];
      if (cell === null) continue;
      if (labels?.[place] === wantedText) hasText = true;
      const isMatch = labels
        ? holdsText(wanted.sign, labels[place], wantedText)
        : matches(wanted.sign, amountOf(cell, tested.unit as Unit, tested.name), wanted.value);
      if (!isMatch) continue;
      if (amount !== null) total = add(total, amountOf(amount, summed.unit, summed.name));
    }
    // Also when it asks for the others: a wrong name there would add everything.
    if (!hasText && (wanted.sign === "=" || wanted.sign === "<>") && typeof wanted.value === "string") notes.add(`Nenhuma linha é "${wanted.value}".`);
    return total;
  }

  const citations = citedBy(cards);
  const loops = new Map<string, string>();
  for (const { id } of formulas) {
    const loop = loopFrom(id, citations, names);
    if (loop) loops.set(id, loop);
  }
  return new Map(
    formulas.map(({ id }, index) => {
      if (index >= MAX_FORMULAS) return [id, { state: "error", message: "Um painel tem no máximo 30 fórmulas." }];
      return [id, calculated(id).result];
    }),
  );
}
