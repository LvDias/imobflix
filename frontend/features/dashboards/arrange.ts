import type { Card } from "./catalog";

export const columns = 12;
export const tallest = 12;
/** A step of height is 2.5rem, with the gap: the grid in `panel-card.tsx` says the same in CSS. */
export const stepRem = 2.5;

/** Below this something would be cut. What needs more, as a long list of parts, is made taller by the page itself. */
export function leastOf({ kind, chart, group_by, source, measures }: Pick<Card, "kind" | "chart" | "group_by" | "source" | "measures">) {
  if (kind !== "numbers") return { width: 3, height: 3 };
  if (source === "credit_card") return { width: measures?.[0] === "to_pay" ? 4 : 3, height: 5 };
  if (chart === "number") return { width: 3, height: 4 };
  return { width: 4, height: group_by === "month" && chart !== "table" ? 7 : 5 };
}

/** One column on the phone; half or the whole line on a tablet; what was chosen on a computer. */
export type Layout = "one" | "halves" | "free";
export const fitted = (width: number, layout: Layout) => (layout === "free" ? width : layout === "one" || width > 6 ? columns : 6);

export type Size = { width: number; height: number };

/**
 * Where each card goes, in columns and steps, as the grid of the browser does it: after the one before, in the same line or
 * below, and never back to fill a hole. What is seen is in the order in which it is heard.
 */
export function pack(sizes: Size[]) {
  const bottoms = new Array<number>(columns).fill(0);
  let column = 0;
  let step = 0;
  return sizes.map(({ width, height }) => {
    while (column + width > columns || bottoms.slice(column, column + width).some((bottom) => bottom > step)) {
      column++;
      if (column + width > columns) {
        column = 0;
        step++;
      }
    }
    const place = { column, step };
    bottoms.fill(step + height, column, column + width);
    column += width;
    return place;
  });
}

/** The place in the order that is nearest to the hand. It only leaves the one it has for a clearly nearer one. */
export function nearest(others: Size[], card: Size, hand: { x: number; y: number }, unit: { x: number; y: number }, current: number) {
  const distance = (index: number) => {
    const { column, step } = pack([...others.slice(0, index), card, ...others.slice(index)])[index];
    return Math.hypot(column * unit.x - hand.x, step * unit.y - hand.y);
  };
  let best = current;
  let shortest = distance(current) - 12;
  for (let index = 0; index <= others.length; index++) {
    const now = distance(index);
    if (now < shortest) [best, shortest] = [index, now];
  }
  return best;
}
