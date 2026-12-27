import type { Development, FloorPlan } from "../api/use-developments";

// The deals of the development belong to customers: the route in app/ gives these pieces.
export type DevelopmentDealSlots = {
  Section: React.ComponentType<{ id: string; title: string; development: Development }>;
  Create: React.ComponentType<{ development: Development; plan?: FloorPlan }>;
};
// The list and the sending of files belong to customers too.
export type DevelopmentFilesSlot = React.ComponentType<{ id: string; title: string; development: Development }>;
