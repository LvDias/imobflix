import { describe, expect, it } from "vitest";
import { columns, fitted, leastOf, nearest, pack } from "./arrange";
import { catalog, cardOf, chartsOf, monthsUntil, withChart } from "./catalog";

const small = { width: 3, height: 4 };
const chart = { width: 6, height: 8 };

describe("the places of the cards", () => {
  it("puts the ready panel in three lines", () => {
    expect(pack([small, small, small, small, chart, chart])).toEqual([
      { column: 0, step: 0 },
      { column: 3, step: 0 },
      { column: 6, step: 0 },
      { column: 9, step: 0 },
      { column: 0, step: 4 },
      { column: 6, step: 4 },
    ]);
  });

  it("never lays a card over another one, nor out of the line, nor before the one that comes first", () => {
    // Always the same numbers, that only look like chance.
    let seed = 7;
    const next = (least: number) => least + ((seed = (seed * 48271) % 2147483647) % (columns - least + 1));
    for (let turn = 0; turn < 200; turn++) {
      const sizes = Array.from({ length: 24 }, () => ({ width: next(3), height: next(3) }));
      const places = pack(sizes);
      places.forEach((a, index) => {
        expect(a.column + sizes[index].width).toBeLessThanOrEqual(columns);
        for (let before = 0; before < index; before++) {
          const b = places[before];
          const apart =
            a.column >= b.column + sizes[before].width ||
            b.column >= a.column + sizes[index].width ||
            a.step >= b.step + sizes[before].height ||
            b.step >= a.step + sizes[index].height;
          expect(apart).toBe(true);
          expect(a.step > b.step || (a.step === b.step && a.column > b.column)).toBe(true);
        }
      });
    }
  });

  it("finds the place nearest to the hand, and keeps the one it has for a small difference", () => {
    const others = [small, small, small];
    const unit = { x: 90, y: 40 };
    expect(nearest(others, small, { x: 800, y: 5 }, unit, 0)).toBe(3);
    expect(nearest(others, small, { x: 140, y: 0 }, unit, 0)).toBe(0);
    expect(nearest(others, small, { x: 160, y: 0 }, unit, 0)).toBe(1);
  });

  it("takes half or the whole line on a tablet, and the whole one on a phone", () => {
    expect([3, 6, 7, 12].map((width) => fitted(width, "halves"))).toEqual([6, 6, 12, 12]);
    expect(fitted(3, "one")).toBe(12);
    expect(fitted(5, "free")).toBe(5);
  });
});

it("makes every card, drawn in any way, no smaller than what is not cut", () => {
  for (const entry of catalog)
    for (const drawn of chartsOf(entry)) {
      const card = withChart(cardOf(entry, "a"), entry, drawn);
      const least = leastOf(card);
      expect(card.width).toBeGreaterThanOrEqual(least.width);
      expect(card.height).toBeGreaterThanOrEqual(least.height);
      expect(Math.max(card.width, card.height)).toBeLessThanOrEqual(12);
    }
});

it("offers the months until the one of today, across the years, whatever the day", () => {
  const months = monthsUntil("2026-03-31");
  expect(months.slice(0, 4)).toEqual(["2026-03", "2026-02", "2026-01", "2025-12"]);
  expect(months[12]).toBe("2025-03");
  expect(months).toHaveLength(36);
});
