// What customers need of properties. The route in app/ gives the pieces, since a feature never imports another.
export type FoundProperty = {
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
    onPick: (property: FoundProperty) => void;
    error?: string;
    ref?: React.Ref<HTMLInputElement>;
  }>;
  // Its title of today, with a link, the code and the situation.
  Linked: React.ComponentType<{ id: string; code: string }>;
};
