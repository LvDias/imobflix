import { decimal, FormulaError, type Fraction } from "./number";

export const LIMITS = { characters: 1_000, depth: 20, references: 30, items: 30 };
// Each card counts as one character, here and in the server: neither a title nor an id changes what fits. This one is only
// against a huge paste.
const MAX_PASTED = 10_000;

export type Comparison = "=" | "<>" | "<" | "<=" | ">" | ">=";
export type FunctionName = keyof typeof functions;
export type Reference = { type: "reference"; id: string; column?: string };
export type Node =
  | { type: "number"; value: Fraction }
  | { type: "text"; value: string }
  | Reference
  | { type: "negate" | "percent"; of: Node }
  | { type: "math"; sign: "+" | "-" | "*" | "/"; left: Node; right: Node }
  | { type: "compare"; sign: Comparison; left: Node; right: Node }
  | { type: "call"; name: FunctionName; items: Node[] };

const functions = {
  SOMA: { min: 1, max: LIMITS.items, needs: "1 a 30 itens" },
  MÉDIA: { min: 1, max: LIMITS.items, needs: "1 a 30 itens" },
  MÍNIMO: { min: 1, max: LIMITS.items, needs: "1 a 30 itens" },
  MÁXIMO: { min: 1, max: LIMITS.items, needs: "1 a 30 itens" },
  "CONT.NÚM": { min: 1, max: LIMITS.items, needs: "1 a 30 itens" },
  SE: { min: 3, max: 3, needs: "três itens: condição; então; senão" },
  ARRED: { min: 2, max: 2, needs: "dois itens: número; casas" },
  SOMASE: { min: 3, max: 3, needs: "três itens: coluna; critério; coluna a somar" },
};

const inEnglish: Record<string, FunctionName> = {
  SUM: "SOMA",
  AVERAGE: "MÉDIA",
  MIN: "MÍNIMO",
  MAX: "MÁXIMO",
  COUNT: "CONT.NÚM",
  IF: "SE",
  ROUND: "ARRED",
  SUMIF: "SOMASE",
};

/** Without accents and case, to find a name as the person typed it. */
export const plain = (text: string) =>
  text
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toUpperCase();

/** The three that come with a pasted text and that nobody sees. */
export const withoutInvisible = (text: string) => text.replace(/[\u200b\u2060\ufeff]/g, "");

const byPlainName = new Map(Object.keys(functions).map((name) => [plain(name), name as FunctionName]));

type Token = {
  type: "number" | "text" | "reference" | "name" | "sign" | "end";
  /** The number, the text without quotes, the card without brackets, the name or the sign. */
  value: string;
  column?: string;
  start: number;
  end: number;
};

/** How a card is written: by its name for the person, by its id in what is saved. */
export type Writing = "typed" | "saved";
const brackets = { typed: ["[", "]"], saved: ["{", "}"] } as const;

const isDigit = (char = "") => char >= "0" && char <= "9";
const isLetter = (char = "") => char.toLowerCase() !== char.toUpperCase();
const isOfName = (char = "") => isLetter(char) || isDigit(char) || char === "_";
// The phone types curly quotes by itself.
const isQuote = (char = "") => char !== "" && '"“”'.includes(char);
const signs = ["<=", ">=", "<>", "<", ">", "=", "+", "-", "*", "/", "%", "(", ")", ";"];

function unclear(text: string): never {
  const start = text.length > 20 ? `${text.slice(0, 20)}…` : text;
  throw new FormulaError(`Não entendemos a fórmula perto de "${start}".`);
}

export function tokensOf(text: string, writing: Writing): Token[] {
  if (text.length > MAX_PASTED) tooLong();
  const [opens, closes] = brackets[writing];
  const tokens: Token[] = [];
  let at = 0;
  const skipSpaces = () => {
    while (at < text.length && !text[at].trim()) at++;
  };
  const readWhile = (belongs: (char?: string) => boolean) => {
    const start = at;
    while (at < text.length && belongs(text[at])) at++;
    return text.slice(start, at);
  };
  skipSpaces();
  if (text[at] === "=") at++;
  for (skipSpaces(); at < text.length; skipSpaces()) {
    const start = at;
    const char = text[at];
    // Braces are how a card is saved, so nobody types them.
    if (writing === "typed" && "{}".includes(char)) unclear(text.slice(at));
    const push = (type: Token["type"], value: string, column?: string) => tokens.push({ type, value, column, start, end: at });
    if (isDigit(char)) {
      let number = readWhile(isDigit);
      if (text[at] === "," && isDigit(text[at + 1])) {
        at++;
        number += `,${readWhile(isDigit)}`;
      }
      if (text[at] === ".") throw new FormulaError("Escreva o número sem ponto e com vírgula nos centavos: 1234,56.");
      push("number", number);
    } else if (isQuote(char)) {
      at++;
      const value = readWhile((next) => !isQuote(next));
      if (at === text.length) throw new FormulaError("Falta fechar as aspas.");
      at++;
      if (/[{}]/.test(value)) unclear(value.slice(value.search(/[{}]/)));
      push("text", withoutInvisible(value));
    } else if (char === opens) {
      at++;
      const name = readWhile((next) => next !== closes);
      if (at === text.length) throw new FormulaError("Falta fechar o colchete do nome do cartão.");
      at++;
      let column: string | undefined;
      if (text[at] === ".") {
        at++;
        column = readWhile(isOfName);
        if (!column) unclear(text.slice(start));
      }
      push("reference", name, column);
    } else if (isLetter(char)) {
      push("name", readWhile((next) => isOfName(next) || next === "."));
    } else if (char === ",") {
      throw new FormulaError("Separe os itens com ponto e vírgula.");
    } else {
      const sign = signs.find((one) => text.startsWith(one, at));
      if (!sign) unclear(text.slice(at));
      at += sign.length;
      push("sign", sign);
    }
  }
  const references = tokens.filter(({ type }) => type === "reference");
  const inNames = references.reduce((sum, { value }) => sum + value.length + 1, 0);
  if (text.length - inNames > LIMITS.characters) tooLong();
  if (references.length > LIMITS.references) throw new FormulaError("Fórmula com partes demais. Divida em dois cartões.");
  tokens.push({ type: "end", value: "", start: at, end: at });
  return tokens;
}

function tooLong(): never {
  throw new FormulaError("Fórmula longa demais: o máximo é 1.000 caracteres.");
}

const comparisons: readonly string[] = ["=", "<>", "<", "<=", ">", ">="] satisfies Comparison[];

export function treeOf(tokens: Token[]): Node {
  let at = 0;
  let depth = 0;
  const next = () => tokens[at];
  const isSign = (...values: string[]) => next().type === "sign" && values.includes(next().value);
  const take = () => tokens[at++];

  function unexpected(): never {
    if (next().type !== "end") unclear(next().value);
    throw new FormulaError("A fórmula está incompleta.");
  }

  /** A comparison is only the condition of SE. */
  function amount(node: Node) {
    if (node.type === "compare") throw new FormulaError("Use a comparação dentro de SE.");
    return node;
  }

  function comparison(): Node {
    const left = sum();
    if (!isSign(...comparisons)) return left;
    const sign = take().value as Comparison;
    return { type: "compare", sign, left: amount(left), right: amount(sum()) };
  }

  function sum(): Node {
    let left = product();
    while (isSign("+", "-")) left = { type: "math", sign: take().value as "+" | "-", left: amount(left), right: amount(product()) };
    return left;
  }

  function product(): Node {
    let left = signed();
    while (isSign("*", "/")) left = { type: "math", sign: take().value as "*" | "/", left: amount(left), right: amount(signed()) };
    return left;
  }

  function signed(): Node {
    let isNegative = false;
    let hasSign = false;
    for (; isSign("+", "-"); hasSign = true) if (take().value === "-") isNegative = !isNegative;
    let node = single();
    for (; isSign("%"); take()) node = { type: "percent", of: amount(node) };
    if (hasSign) amount(node);
    return isNegative ? { type: "negate", of: node } : node;
  }

  function inside<Read>(read: () => Read) {
    if (++depth > LIMITS.depth) throw new FormulaError("Fórmula com partes demais. Divida em dois cartões.");
    const found = read();
    if (!isSign(")")) {
      if (next().type === "end") throw new FormulaError("Falta fechar um parêntese.");
      unexpected();
    }
    take();
    depth--;
    return found;
  }

  function single(): Node {
    const token = next();
    if (token.type === "number") return { type: "number", value: decimal(take().value, ",") };
    if (token.type === "text") return { type: "text", value: take().value };
    if (token.type === "reference") {
      const { value, column } = take();
      return { type: "reference", id: value, column };
    }
    if (token.type === "name") return call(take().value);
    if (!isSign("(")) unexpected();
    take();
    return inside(comparison);
  }

  function call(typed: string): Node {
    if (!isSign("(")) throw new FormulaError(`Se "${typed}" é um cartão, escreva o nome inteiro entre colchetes: [${typed}].`);
    const name = byPlainName.get(plain(typed));
    if (!name) {
      const ours = inEnglish[plain(typed)];
      if (ours) throw new FormulaError(`Use ${ours} em vez de ${typed.toUpperCase()}.`);
      throw new FormulaError(`Não conhecemos a função ${typed.toUpperCase()}. Veja a lista de funções.`);
    }
    take();
    const items = inside(() => {
      if (isSign(")")) return [];
      const found = [comparison()];
      while (isSign(";")) {
        take();
        found.push(comparison());
      }
      return found;
    });
    const { min, max, needs } = functions[name];
    if (items.length < min || items.length > max) throw new FormulaError(`${name} precisa de ${needs}.`);
    const [condition, ...rest] = items;
    if (name !== "SE") amount(condition);
    else if (condition.type !== "compare") throw new FormulaError("A condição de SE precisa de uma comparação, como [Receitas]>0.");
    rest.forEach(amount);
    return { type: "call", name, items };
  }

  if (next().type === "end") throw new FormulaError("Escreva uma fórmula, como =[Receitas]-[Gastos].");
  const tree = amount(comparison());
  if (next().type !== "end") unexpected();
  return tree;
}
