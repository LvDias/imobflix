import { useQuery, useQueryClient } from "@tanstack/react-query";
import { answer } from "@/features/customers/shared/api/answer";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { dropDoubt } from "@/components/shared/lasting-notice";
import { placeDeal, type DealPlace } from "@/features/customers/shared/api/place-deal";
import { confirmsLeaving, takesData } from "@/features/customers/shared/components/hold";
import { rememberOwnParticipants } from "@/features/customers/shared/api/use-lost-participants";
import { readAgain } from "@/components/shared/read-again";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type Deal = Schemas["DealDto"];
export type DealParty = Schemas["DealPartyDto"];
export type Lead = Schemas["LeadDto"];
export type DealChange = Omit<Schemas["UpdateDealBody"], "version">;
export type LeadChange = Omit<Schemas["UpdateLeadBody"], "version">;

export const dealKey = (id: string) => ["customers", "deal", id];

export function useDeal(id: string) {
  return useQuery({
    ...keptForReturn,
    queryKey: dealKey(id),
    queryFn: ({ signal }) => answer(api.GET("/api/deals/{id}", { params: { path: { id } }, signal })),
  });
}

export function useDealWrites(id: string) {
  const queryClient = useQueryClient();
  const queryKey = dealKey(id);

  async function saved<Data>(request: Promise<Data>) {
    const data = await request;
    // The deal is read again below, and the page shows what came of the try before.
    dropDoubt(id);
    void queryClient.invalidateQueries({ queryKey: ["customers"], predicate: ({ queryKey: [, area] }) => area !== "deal" });
    await queryClient.invalidateQueries({ queryKey });
    return data;
  }

  // The page of a deal that is gone is about to close: reading it again would only say so.
  function forget() {
    void queryClient.invalidateQueries({ queryKey, refetchType: "none" });
    void queryClient.invalidateQueries({
      queryKey: ["customers"],
      predicate: ({ queryKey }) => !JSON.stringify(queryKey).includes(id),
    });
  }

  return {
    update: (version: number, change: DealChange) =>
      saved(
        answer(api.PATCH("/api/deals/{id}", { params: { path: { id } }, body: { ...change, version } })).then((deal) => {
          if (change.parties) rememberOwnParticipants(id);
          return deal;
        }),
      ),
    updateLead: ({ id: leadId, version }: Lead, change: LeadChange) =>
      saved(answer(api.PATCH("/api/leads/{id}", { params: { path: { id: leadId } }, body: { ...change, version } }))),
    changeLabels: (change: { add: string[]; remove: string[] }) =>
      saved(answer(api.PATCH("/api/deals/{id}/labels", { params: { path: { id } }, body: change }))),
    place: (version: number, place: DealPlace) => saved(placeDeal({ id, version }, place)),
    async remove() {
      await answer(api.DELETE("/api/deals/{id}", { params: { path: { id } } }));
    },
    forget,
    async release({ version, hold }: Deal) {
      const body = { version, ...confirmsLeaving(hold) };
      const { error, response } = await api.POST("/api/deals/{id}/release", { params: { path: { id } }, body });
      if (!response.ok) throw new ApiError(response, error);
      dropDoubt(id);
      // The whole page is about to be replaced, with everything it read.
      if (takesData(hold)) return;
      if (hold?.deal_leaves) forget();
      else await saved(Promise.resolve());
    },
    async reload() {
      void queryClient.invalidateQueries({ queryKey: ["customers", "timeline"] });
      return readAgain<Deal>(queryClient, queryKey);
    },
  };
}

export const registerCustomer = (body: Pick<Schemas["RegisterContactBody"], "name" | "whatsapp" | "ownership">) =>
  answer(api.POST("/api/contacts", { body }));
