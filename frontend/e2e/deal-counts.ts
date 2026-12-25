import type { components } from "@/lib/api/schema";

type Counted = { id: string } & Partial<Pick<components["schemas"]["DealCardDto"], "closed_on" | "loss_reason">>;

// What the list of deals counts in all its pages: the lost ones are the rest.
export const dealCounts = (deals: Counted[]) => ({
  open: deals.filter(({ closed_on, loss_reason }) => !closed_on && !loss_reason).length,
  closed: deals.filter(({ closed_on }) => closed_on).length,
});
