import type { components } from "@/lib/api/schema";
import type { Column, DealCard } from "../api/use-deals";

export const deal = (id: string, stage_id: string, more: Partial<DealCard> = {}): DealCard => ({
  id,
  version: 1,
  stage_id,
  customer: { contact_id: `contato-${id}`, name: `Cliente ${id}` },
  property_title: null,
  value_cents: null,
  labels: [],
  assignees: [],
  checklist: { done: 0, total: 0 },
  next_action: null,
  due_on: null,
  is_late: false,
  has_removed_floor_plan: false,
  possible_duplicate: false,
  stopped_days: null,
  updated_at: "2026-12-20T15:00:00Z",
  ...more,
});

export const column = (
  id: string,
  kind: components["schemas"]["StageKindDto"],
  deals: DealCard[] = [],
  name = id,
): Column => ({ stage: { id, kind, name }, deals, total: deals.length, pages: 1 });
