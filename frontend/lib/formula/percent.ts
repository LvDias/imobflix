import type { Card, Unit } from "./panel";
import { compare, decimal, FormulaError, negate, whole, zero, type Fraction } from "./number";
import { plain, type Node } from "./read";

// 10% is 0.1, as in a spreadsheet: "[Receitas]-10%" takes ten cents, and "[Margem]>30" is never true. Who types them
// means something else, and the number would come wrong without a word. Here is what is refused before calculating.

type Cards = Map<string, Card>;
/**
 * What a part of a formula is. "money" and "count" come from a card; "typed" is a number above 1; "ratio" is
 * money divided by money, which may be a margin or how many times; "plain" is what cannot be told. Neither is refused.
 */
type Kind = "money" | "count" | "typed" | "percent" | "ratio" | "plain";

const isAbove = (value: Fraction, limit: number) => compare(compare(value, zero) < 0 ? negate(value) : value, whole(limit)) > 0;
const isAmount = (kind: Kind) => kind === "money" || kind === "count";
const strongest = (kinds: Kind[]) => (["money", "count", "typed", "percent", "ratio"] as const).find((kind) => kinds.includes(kind)) ?? "plain";

/** Undefined while the card was not read. */
function unitOf({ id, column }: { id: string; column?: string }, cards: Cards): Unit | "text" | undefined {
  const card = cards.get(id);
  if (!card) return undefined;
  if ("formula" in card) return card.unit;
  const { source } = card;
  if (!("unit" in source)) return undefined;
  if (!column || !("columns" in source)) return source.unit;
  return source.columns.find(({ name }) => plain(name) === plain(column))?.unit;
}

type KindOf = (node: Node) => Kind;

/** Asks each part once: a long sum asks for the same ones at every sign, and the time would grow with its square. */
function kindsOf(cards: Cards): KindOf {
  const known = new Map<Node, Kind>();
  return function of(node) {
    const kind = known.get(node) ?? kindOf(node, cards, of);
    known.set(node, kind);
    return kind;
  };
}

function kindOf(node: Node, cards: Cards, of: KindOf): Kind {
  switch (node.type) {
    case "number":
      return isAbove(node.value, 1) ? "typed" : "plain";
    case "reference": {
      const unit = unitOf(node, cards);
      return unit === "number" ? "count" : unit === "percent" || unit === "money" ? unit : "plain";
    }
    case "percent":
      return "percent";
    case "negate":
      return of(node.of);
    case "math": {
      const [left, right] = [of(node.left), of(node.right)];
      if (node.sign === "+" || node.sign === "-") return strongest([left, right]);
      if (node.sign === "/") {
        // Money by deal is still money.
        if (isAmount(left)) return left !== right ? left : left === "money" ? "ratio" : "plain";
        return left === "percent" && !isAmount(right) ? "percent" : "plain";
      }
      if (isAmount(left) || isAmount(right)) return strongest([left, right]);
      if (left === "typed" && right === "typed") return "typed";
      // [Margem]*100 is already the 40 of 40%.
      const times = [node.left, node.right].find((side) => side.type === "number");
      if (times && isAbove(times.value, 99)) return "plain";
      return left === "percent" || right === "percent" ? "percent" : "plain";
    }
    case "call": {
      const [first, second, third] = node.items;
      if (node.name === "CONT.NÚM") return "count";
      if (node.name === "ARRED") return of(first);
      if (node.name === "SOMASE") return of(third);
      return strongest((node.name === "SE" ? [second, third] : node.items).map(of));
    }
    default:
      return "plain";
  }
}

const digitsOf = ({ top, bottom }: Fraction) =>
  (Number(top) / Number(bottom)).toLocaleString("pt-BR", { useGrouping: false, maximumFractionDigits: 10 });

/** The number typed, with its sign. Undefined when it is calculated. */
function numberOf(node: Node): Fraction | undefined {
  if (node.type === "number") return node.value;
  const inside = node.type === "negate" ? numberOf(node.of) : undefined;
  return inside && negate(inside);
}

function refuseSum(sign: string, rate: Node, amount: Node | undefined, names: Map<string, string>): never {
  for (; rate.type === "negate"; rate = rate.of) sign = sign === "+" ? "-" : "+";
  const nameOf = (node?: Node) => (node?.type === "reference" && !node.column ? `[${names.get(node.id)}]` : undefined);
  const typed = rate.type === "percent" ? numberOf(rate.of) : undefined;
  const number = amount && numberOf(amount);
  // "[Margem]+5" is of who wants five points more, and not a part of five.
  if (!typed && number && !isAbove(number, 99)) throw new FormulaError(`Para usar ${digitsOf(number)}%, escreva ${digitsOf(number)}%.`);
  const what = typed ? `${digitsOf(typed)}%` : nameOf(rate);
  const whose = number ? digitsOf(number) : (nameOf(amount) ?? "(a conta)");
  throw new FormulaError(
    `Para ${sign === "-" ? "tirar" : "somar"} ${what ?? "uma porcentagem"}, escreva ${whose}*(1${sign}${what ?? "(a porcentagem)"}).`,
  );
}

function refuseComparison(percent: Node, other: Node, of: KindOf, names: Map<string, string>, notes: Set<string>) {
  if (other.type === "reference" && isAmount(of(other)) && of(percent) === "percent") {
    throw new FormulaError(`Para comparar uma porcentagem com [${names.get(other.id)}], esse cartão precisa mostrar uma porcentagem, como 30%.`);
  }
  const criterion = other.type === "text" ? /^(?:<=|>=|<>|<|>|=)?\s*-?(\d{1,20}(?:,\d{1,10})?)$/.exec(other.value.trim())?.[1] : undefined;
  const number = criterion ? decimal(criterion, ",") : numberOf(other);
  if (!number || !isAbove(number, 1)) return;
  const typed = digitsOf(number);
  if (of(percent) === "percent") throw new FormulaError(`Para comparar com ${typed}%, escreva ${typed}%.`);
  // It may be right: the income can be more than twice the expenses.
  if (of(percent) === "ratio") notes.add(`Se ${typed} é uma porcentagem, escreva ${typed}%.`);
}

/** Says how to write it, with the names and the numbers of the person. What may be right goes to `notes`. */
export function refuseLoosePercent(
  node: Node,
  cards: Cards,
  names: Map<string, string>,
  notes = new Set<string>(),
  of = kindsOf(cards),
): void {
  const check = (each: Node) => refuseLoosePercent(each, cards, names, notes, of);
  const isPercent = (each: Node) => of(each) === "percent";
  const isBig = (each: Node) => isAmount(of(each)) || of(each) === "typed";
  switch (node.type) {
    case "negate":
    case "percent":
      return check(node.of);
    case "compare":
    case "math": {
      const { left, right, sign } = node;
      check(left);
      check(right);
      if (node.type === "compare") {
        refuseComparison(left, right, of, names, notes);
        refuseComparison(right, left, of, names, notes);
      } else if (sign === "+" || sign === "-") {
        if (isPercent(right) && isBig(left)) refuseSum(sign, right, left, names);
        if (isPercent(left) && isBig(right)) refuseSum(sign, left, right, names);
      }
      return;
    }
    case "call": {
      node.items.forEach(check);
      if (node.name === "SOMASE") refuseComparison(node.items[0], node.items[1], of, names, notes);
      if (node.name !== "SOMA") return;
      const rate = node.items.find(isPercent);
      const amounts = node.items.filter(isBig);
      if (rate && amounts.length) refuseSum("+", rate, node.items.length === 2 ? amounts[0] : undefined, names);
    }
  }
}
