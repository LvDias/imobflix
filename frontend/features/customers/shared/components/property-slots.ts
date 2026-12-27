import type { SeenProperty } from "../api/use-linked-owners";

// What customers need of properties. The route in app/ gives the pieces, since a feature never imports another.
export type FoundProperty = SeenProperty & {
  id: string;
  code: string;
  title: string;
  // Null for lots, land and rural properties: a deal only knows the other two.
  use: "residential" | "commercial" | null;
  type: string;
  sale_price_cents: number | null;
};

export type PropertySlots = {
  Search: React.ComponentType<{
    initialText?: string;
    onPick: (property: FoundProperty) => void;
    error?: string;
    ref?: React.Ref<HTMLInputElement>;
    // A visit may be to a property that is only for rent. A deal is only of a sale.
    takesRent?: boolean;
  }>;
  // Its title of today, with a link, the code and the situation.
  Linked: React.ComponentType<{ id: string; code: string }>;
};

export type FoundDevelopment = { id: string; name: string; developer_name: string };

export type ChosenPlan = {
  // Null when the person does not know it yet.
  plan: { id: string; name: string } | null;
  use: FoundProperty["use"];
  type: string;
  price: PlanPrice | null;
  is_unavailable: boolean;
};

// `expired_on` is the last day of a price list that already ended.
export type PlanPrice = { price_cents: number; expired_on: string | null };

// The deal, as its unit needs it.
export type DealOfUnit = {
  id: string;
  version: number;
  // Neither closed nor lost.
  is_open: boolean;
  is_closed: boolean;
  development_id: string;
  floor_plan_id: string;
  unit_id: string | null;
};

export type DevelopmentSlots = {
  // Only with the units turned on.
  Unit: React.ComponentType<{
    deal: DealOfUnit;
    onChoose: (version: number, unitId: string | null) => Promise<unknown>;
    // Undefined when the deal has no floor plan any more.
    onReload: () => Promise<DealOfUnit | undefined>;
    headingRef: React.RefObject<HTMLElement | null>;
  }>;
  Search: React.ComponentType<{
    onPick: (development: FoundDevelopment) => void;
    error?: string;
    ref?: React.Ref<HTMLInputElement>;
  }>;
  Plans: React.ComponentType<{
    developmentId: string;
    value: ChosenPlan | null;
    onChange: (choice: ChosenPlan) => void;
    error?: string;
    ref?: React.Ref<{ focus: () => void }>;
  }>;
};
