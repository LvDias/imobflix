import type { Property } from "../../shared/api/use-properties";

// The deals of the property belong to customers: the route in app/ gives these pieces.
export type DealSlots = {
  Create: React.ComponentType<{ property: Property }>;
  // All zero while they load, when they fail, and for who does not see deals.
  Counts: React.ComponentType<{
    propertyId: string;
    children: (deals: { open: number; closed: number; total: number }) => React.ReactNode;
  }>;
};
