import { useQuery, useQueryClient } from "@tanstack/react-query";
import { findMatches } from "@/features/customers/shared/api/contacts";
import { dropDoubt } from "@/components/shared/lasting-notice";
import { api, ApiError } from "@/lib/api/client";
import type { DealParty } from "./use-deal";

// Without a WhatsApp the customer left the agency: there is no record to compare or merge.
export type ReachableParty = DealParty & { whatsapp: string };

export function useDuplicates({ contact_id, name, whatsapp }: ReachableParty) {
  return useQuery({
    queryKey: ["customers", "duplicates", contact_id, whatsapp],
    queryFn: async () => {
      const matches = await findMatches({ name, whatsapp });
      return matches.filter(({ id, reasons }) => id !== contact_id && reasons.includes("whatsapp"));
    },
  });
}

export function useDismissDuplicate(dealId: string) {
  const queryClient = useQueryClient();
  return async () => {
    const { error, response } = await api.DELETE("/api/deals/{id}/possible-duplicate", {
      params: { path: { id: dealId } },
    });
    if (!response.ok) throw new ApiError(response, error);
    dropDoubt(dealId);
    await queryClient.invalidateQueries({ queryKey: ["customers", "deal", dealId] });
    void queryClient.invalidateQueries({ queryKey: ["customers"] });
  };
}
