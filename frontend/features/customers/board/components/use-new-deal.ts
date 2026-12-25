import { useRef } from "react";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { ApiError } from "@/lib/api/client";
import { createDeal, type NewDeal } from "../api/use-deals";

// A try whose answer was lost goes again exactly as it was, with the same code, and the API answers the deal that it made.
// Without looking for the person: the search would find the one that the first try registered, and choosing them is another deal.
export function useNewDeal() {
  // Only the last one: a refused try saved nothing, and the names and numbers already sent do not pile up while the form is open.
  const lost = useRef<{ typed: string; body: NewDeal }>(null);

  return {
    lostTry: (typed: unknown) => (lost.current?.typed === JSON.stringify(typed) ? lost.current.body : undefined),
    create: async (typed: unknown, body: NewDeal) => {
      // Only of the deal: the API keeps a hash of the name and the number with it, and the codes of other records are readable.
      const sent = { ...body, action_id: body.action_id ?? crypto.randomUUID() };
      try {
        const deal = await createDeal(sent);
        lost.current = null;
        return deal;
      } catch (error) {
        if (error instanceof Error && isUnconfirmed(error)) lost.current = { typed: JSON.stringify(typed), body: sent };
        // The deal of that code was removed meanwhile, and the code would find nothing for ever.
        else if (error instanceof ApiError && error.status === 404) lost.current = null;
        throw error;
      }
    },
  };
}
