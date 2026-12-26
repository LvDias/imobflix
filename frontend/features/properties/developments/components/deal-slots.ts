import type { Development, FloorPlan } from "../api/use-developments";

// The deals of the development belong to customers: the route in app/ gives these pieces.
export type DevelopmentDealSlots = {
  Section: React.ComponentType<{ id: string; title: string; development: Development }>;
  Create: React.ComponentType<{ development: Development; plan?: FloorPlan }>;
};
