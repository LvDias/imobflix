import { describe, expect, it } from "vitest";
import type { Column } from "../api/use-deals";
import { findSpot, moveCard, toPlace } from "./moves";
import { column, deal } from "./test-support";

const columns: Column[] = [
  { ...column("novo", "new", [deal("a", "novo"), deal("b", "novo"), deal("c", "novo")]), total: 40 },
  column("visita", "open", [deal("d", "visita")]),
];
const ids = (all: Column[]) => all.map(({ deals }) => deals.map(({ id }) => id).join(""));

describe("moves", () => {
  it("goes to another column and moves the numbers with it", () => {
    const moved = moveCard(columns, "a", { stageId: "visita", index: 1 });
    expect(ids(moved)).toEqual(["bc", "da"]);
    expect(moved.map(({ total }) => total)).toEqual([39, 2]);
    expect(findSpot(moved, "a")).toEqual({ stageId: "visita", index: 1 });
    expect(moved[1]!.deals[1]!.stage_id).toBe("visita");
  });

  it("counts the position without the card itself", () => {
    const moved = moveCard(columns, "a", { stageId: "novo", index: 1 });
    expect(ids(moved)).toEqual(["bac", "d"]);
    expect(moved[0]!.total).toBe(40);
    expect(toPlace(columns, "a", { stageId: "novo", index: 1 })).toEqual({
      stage_id: "novo",
      place: "after",
      after_deal_id: "b",
    });
  });

  it("asks for the start of the stage when no card is above", () => {
    expect(toPlace(columns, "d", { stageId: "novo", index: 0 })).toEqual({ stage_id: "novo", place: "first" });
  });

  it("leaves the board alone when the card is gone", () => {
    expect(moveCard(columns, "x", { stageId: "novo", index: 0 })).toBe(columns);
  });
});
