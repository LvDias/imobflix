import { useRef } from "react";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { useActionId } from "@/components/shared/use-action-id";
import { ApiError } from "@/lib/api/client";
import { createDeal, type NewDeal } from "../api/use-deals";

// A try whose answer was lost goes again exactly as it was, with the same code, and the API answers the deal that it made.
// Without looking for the person: the search would find the one that the first try registered, and choosing them is another deal.
export function useNewDeal() {
  // Only of the deal: the API keeps a hash of the name and the number with it, and the codes of other records are readable.
  const actionId = useActionId();
  const settled = useRef(0);
  const lost = useRef<{ typed: string; body: NewDeal }>(null);

  function settle() {
    settled.current += 1;
    lost.current = null;
  }

  return {
    lostTry: (typed: unknown) => (lost.current?.typed === JSON.stringify(typed) ? lost.current.body : undefined),
    create: async (typed: unknown, body: NewDeal) => {
      const sent = { ...body, action_id: body.action_id ?? actionId({ body, settled: settled.current }) };
      try {
        const deal = await createDeal(sent);
        settle();
        return deal;
      } catch (error) {
        if (error instanceof Error && isUnconfirmed(error)) lost.current = { typed: JSON.stringify(typed), body: sent };
        // The deal of that code was removed meanwhile, and the code would find nothing for ever.
        else if (error instanceof ApiError && error.status === 404) settle();
        throw error;
      }
    },
  };
}
