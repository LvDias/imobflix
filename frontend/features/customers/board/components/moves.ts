import type { DealPlace } from "@/features/customers/shared/api/place-deal";
import type { Column } from "../api/use-deals";

export type Spot = { stageId: string; index: number };

export const sameSpot = (a: Spot, b: Spot) => a.stageId === b.stageId && a.index === b.index;

export function findSpot(columns: Column[], dealId: string): Spot | undefined {
  for (const { stage, deals } of columns) {
    const index = deals.findIndex(({ id }) => id === dealId);
    if (index >= 0) return { stageId: stage.id, index };
  }
}

export function othersIn(columns: Column[], stageId: string, dealId: string) {
  return columns.find(({ stage }) => stage.id === stageId)?.deals.filter(({ id }) => id !== dealId) ?? [];
}

export function toPlace(columns: Column[], dealId: string, { stageId, index }: Spot): DealPlace {
  const above = othersIn(columns, stageId, dealId).slice(0, index).at(-1);
  return above
    ? { stage_id: stageId, place: "after", after_deal_id: above.id }
    : { stage_id: stageId, place: "first" };
}

export function moveCard(columns: Column[], dealId: string, { stageId, index }: Spot): Column[] {
  const from = findSpot(columns, dealId);
  const deal = columns.flatMap(({ deals }) => deals).find(({ id }) => id === dealId);
  if (!from || !deal) return columns;
  return columns.map((column) => {
    if (column.stage.id !== stageId && column.stage.id !== from.stageId) return column;
    const deals = column.deals.filter(({ id }) => id !== dealId);
    if (column.stage.id !== stageId) return { ...column, deals, total: column.total - 1 };
    deals.splice(index, 0, { ...deal, stage_id: stageId });
    return { ...column, deals, total: from.stageId === stageId ? column.total : column.total + 1 };
  });
}
