import { useState } from "react";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { ApiError } from "@/lib/api/client";
import { createDeal, type NewDeal } from "../api/use-deals";

// The code only repeats the same content. After a lost answer, nothing else tells who changed it that this is a second deal.
export const earlierDeal = (button: string) =>
  `O negócio de antes pode já ter sido criado. Confira em Negócios antes de ${button} este.`;

// A try whose answer was lost goes again exactly as it was, with the same code, and the API answers the deal that it made.
// Without looking for the person: the search would find the one that the first try registered, and choosing them is another deal.
export function useNewDeal() {
  // Only the last one: a refused try saved nothing, and the names and numbers already sent do not pile up while the form is open.
  const [lost, setLost] = useState<{ typed: string; body: NewDeal }>();
  const isLost = (typed: unknown) => lost?.typed === JSON.stringify(typed);

  return {
    lostTry: (typed: unknown) => (isLost(typed) ? lost?.body : undefined),
    // `typed` as the schema of the form gives it, and undefined while it has an error.
    isAnother: (typed: unknown) => Boolean(lost) && !isLost(typed),
    create: async (typed: unknown, body: NewDeal) => {
      // Only of the deal: the API keeps a hash of the name and the number with it, and the codes of other records are readable.
      const sent = { ...body, action_id: body.action_id ?? crypto.randomUUID() };
      try {
        const deal = await createDeal(sent);
        setLost(undefined);
        return deal;
      } catch (error) {
        if (error instanceof Error && isUnconfirmed(error)) setLost({ typed: JSON.stringify(typed), body: sent });
        // The deal of that code was removed meanwhile, and the code would find nothing for ever.
        else if (error instanceof ApiError && error.status === 404 && isLost(typed)) setLost(undefined);
        throw error;
      }
    },
  };
}
