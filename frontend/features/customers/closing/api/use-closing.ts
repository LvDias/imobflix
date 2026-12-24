import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { answer } from "@/features/customers/shared/api/answer";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];

export type Deal = Schemas["DealDto"];
export type Missing = Schemas["MissingToCloseDto"];
export type Contact = Schemas["ContactDto"];
export type Parties = Schemas["DealPartyBody"][];
export type ContactChange = Omit<Schemas["UpdateContactBody"], "version">;

const dealKey = (id: string) => ["customers", "deal", id];
const contactKey = (id: string) => ["customers", "contact", id];

const readDeal = (id: string, signal?: AbortSignal) =>
  answer(api.GET("/api/deals/{id}", { params: { path: { id } }, signal }));
const readContact = (id: string, signal?: AbortSignal) =>
  answer(api.GET("/api/contacts/{id}", { params: { path: { id } }, signal }));

function useSinceOpening<Data>(queryKey: string[], read: (signal: AbortSignal) => Promise<Data>, enabled = true) {
  const [openedAt] = useState(() => Date.now());
  const { data, dataUpdatedAt, isError, isFetching, refetch } = useQuery({
    queryKey,
    queryFn: ({ signal }) => read(signal),
    refetchOnMount: "always",
    enabled,
  });
  return { data: dataUpdatedAt >= openedAt ? data : undefined, isError, isFetching, refetch };
}

export const useDealToEnd = (id: string, enabled?: boolean) =>
  useSinceOpening(dealKey(id), (signal) => readDeal(id, signal), enabled);
export const useBuyer = (id: string) => useSinceOpening(contactKey(id), (signal) => readContact(id, signal));

export async function findByDocument(document: string) {
  const [contact] = await answer(api.POST("/api/contacts/searches", { body: { document, per_page: 1 } }));
  return contact;
}

async function closeDeal(id: string, body: Schemas["CloseDealBody"]): Promise<{ missing?: Missing }> {
  const { data, error, response } = await api.POST("/api/deals/{id}/close", { params: { path: { id } }, body });
  if (data) return {};
  if (error && "missing" in error.error && error.error.missing) return { missing: error.error.missing };
  throw new ApiError(response, error);
}

export function useClosingWrites(dealId: string) {
  const queryClient = useQueryClient();
  const queryKey = dealKey(dealId);
  const path = { id: dealId };

  // With `hasLeft` the deal is not of the agency any more: its page closes, and does not read it again.
  async function refresh(hasLeft = false) {
    const awaited = ["board", "deals", "deal"];
    void queryClient.invalidateQueries({
      queryKey: ["customers"],
      predicate: ({ queryKey: [, area] }) => area !== "contact" && !awaited.includes(String(area)),
    });
    await Promise.all(
      awaited.map((area) =>
        queryClient.invalidateQueries({
          queryKey: ["customers", area],
          refetchType: hasLeft && area === "deal" ? "none" : "active",
        }),
      ),
    );
  }

  // The records of who was just delivered are not kept in this browser.
  function forgetCustomers({ confirms_customer_leaves }: Pick<Schemas["CloseDealBody"], "confirms_customer_leaves">) {
    if (!confirms_customer_leaves) return;
    queryClient.removeQueries({ queryKey: ["customers", "contact"], type: "inactive" });
    void queryClient.invalidateQueries({ queryKey: ["customers", "contact"], refetchType: "none" });
  }

  return {
    refresh,
    async close(body: Schemas["CloseDealBody"]) {
      const result = await closeDeal(dealId, body);
      if (!result.missing) forgetCustomers(body);
      return result;
    },
    async lose(body: Schemas["LoseDealBody"]) {
      const result = await answer(api.POST("/api/deals/{id}/lose", { params: { path }, body }));
      forgetCustomers(body);
      return result;
    },
    reopen: (body: Schemas["ReopenDealBody"]) => answer(api.POST("/api/deals/{id}/reopen", { params: { path }, body })),
    changeParties: (version: number, parties: Parties) =>
      answer(api.PATCH("/api/deals/{id}", { params: { path }, body: { version, parties } })),
    reload: () => queryClient.fetchQuery({ queryKey, queryFn: ({ signal }) => readDeal(dealId, signal), staleTime: 0 }),
    missing: () => queryClient.getQueryData<Deal>(queryKey)?.missing,
    keepMissing: (missing: Missing) =>
      queryClient.setQueryData<Deal>(queryKey, (deal) => deal && { ...deal, missing }),
    async updateContact({ id, version }: Contact, change: ContactChange) {
      const body = { ...change, version };
      const saved = await answer(api.PATCH("/api/contacts/{id}", { params: { path: { id } }, body }));
      queryClient.setQueryData(contactKey(id), saved);
      await refresh();
    },
  };
}
