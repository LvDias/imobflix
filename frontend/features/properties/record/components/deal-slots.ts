import type { Property, PropertyOverview } from "../../shared/api/use-properties";

// The deals of the property belong to customers: the route in app/ gives these pieces.
export type DealSlots = {
  Create: React.ComponentType<{ property: Property }>;
  // For who reads only what the team of an agency reads, and may still sell the property.
  CreateOfTeam: React.ComponentType<{ property: PropertyOverview }>;
  OfTeam: React.ComponentType<{ id: string; title: string; property: PropertyOverview }>;
  // All zero while they load, when they fail, and for who does not see deals.
  Counts: React.ComponentType<{
    propertyId: string;
    children: (deals: { open: number; closed: number; total: number }) => React.ReactNode;
  }>;
};
