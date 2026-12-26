// Exact numbers: a fraction of integers, so money never goes through floating point. BigInt(10) and not 10n, which the
// target of the tsconfig refuses.
export type Fraction = { top: bigint; bottom: bigint };

/** What is wrong, in the words the person reads. */
export class FormulaError extends Error {}

const ZERO = BigInt(0);
const TEN = BigInt(10);
/** Of each part of a fraction. Money and rates use a third of it. */
export const MAX_DIGITS = 60;
const TOO_BIG = TEN ** BigInt(MAX_DIGITS);
const LONG = TEN ** BigInt(MAX_DIGITS / 2 - 1);

const abs = (value: bigint) => (value < ZERO ? -value : value);
const exceeds = (limit: bigint, { top, bottom }: Fraction) => abs(top) >= limit || bottom >= limit;

function simplified({ top, bottom }: Fraction): Fraction {
  let [common, rest] = [abs(top), bottom];
  while (rest) [common, rest] = [rest, common % rest];
  return { top: top / common, bottom: bottom / common };
}

// Simplifying is the only slow step, so it waits until the number no longer fits.
function kept(value: Fraction): Fraction {
  if (!exceeds(TOO_BIG, value)) return value;
  const simple = simplified(value);
  if (exceeds(TOO_BIG, simple)) throw new FormulaError("O resultado é grande demais para mostrar.");
  return simple;
}

/** Only two numbers of which one is long can give a result that has to be simplified. */
export const isLong = (value: Fraction) => exceeds(LONG, value);

export const zero: Fraction = { top: ZERO, bottom: BigInt(1) };
export const whole = (value: number): Fraction => ({ top: BigInt(value), bottom: BigInt(1) });

/** `units` counted in tenths, hundredths and so on: 12345 with 2 places is 123.45. */
export const fromUnits = (units: bigint, places: number): Fraction => kept({ top: units, bottom: TEN ** BigInt(places) });

/** Cents with cents, and any two decimals, are added as integers. */
export function add(a: Fraction, b: Fraction): Fraction {
  if (a.bottom < b.bottom) return add(b, a);
  if (a.bottom % b.bottom === ZERO) return kept({ top: a.top + b.top * (a.bottom / b.bottom), bottom: a.bottom });
  return kept({ top: a.top * b.bottom + b.top * a.bottom, bottom: a.bottom * b.bottom });
}
export const negate = ({ top, bottom }: Fraction): Fraction => ({ top: -top, bottom });
export const multiply = (a: Fraction, b: Fraction) => kept({ top: a.top * b.top, bottom: a.bottom * b.bottom });

export function divide(a: Fraction, b: Fraction) {
  if (!b.top) throw new FormulaError("Não dá para dividir por zero. Use SE para tratar esse caso.");
  const sign = BigInt(b.top < ZERO ? -1 : 1);
  return kept({ top: a.top * b.bottom * sign, bottom: a.bottom * abs(b.top) });
}

/** Negative, zero or positive, as in a sort. */
export function compare(a: Fraction, b: Fraction) {
  const difference = a.top * b.bottom - b.top * a.bottom;
  return difference < ZERO ? -1 : Number(difference > ZERO);
}

/** Half away from zero, as the server rounds money. */
export function toUnits({ top, bottom }: Fraction, places: number) {
  const two = BigInt(2);
  const units = (abs(top) * TEN ** BigInt(places) * two + bottom) / (bottom * two);
  return top < ZERO ? -units : units;
}

export const round = (value: Fraction, places: number) => fromUnits(toUnits(value, places), places);

/** Digits with at most one `separator`, already checked by who reads them. */
export function decimal(text: string, separator: "," | "."): Fraction {
  const [integer, decimals = ""] = text.split(separator);
  if (text.length > MAX_DIGITS) throw new FormulaError("Este número é grande demais para uma fórmula.");
  return fromUnits(BigInt(integer + decimals), decimals.length);
}
