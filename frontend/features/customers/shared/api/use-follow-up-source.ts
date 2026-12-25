import { useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { FollowUpSource } from "../components/follow-ups";
import { searchContacts } from "./contacts";
import { followUpsKey } from "./follow-ups-key";

const dealsPerPage = 100;

async function openDeals(contactId: string, signal: AbortSignal) {
  const [deals, stages] = await Promise.all([
    api.GET("/api/deals", { params: { query: { contact_id: contactId, per_page: dealsPerPage } }, signal }),
    api.GET("/api/stages", { signal }),
  ]);
  if (!deals.data) throw new ApiError(deals.response, deals.error);
  if (!stages.data) throw new ApiError(stages.response, stages.error);
  const ended = new Set(stages.data.data.filter(({ kind }) => kind === "closed" || kind === "lost").map(({ id }) => id));
  return deals.data.data.filter(({ stage_id }) => !ended.has(stage_id));
}

export function useFollowUpSource(): FollowUpSource {
  const queryClient = useQueryClient();

  function reload() {
    void queryClient.invalidateQueries({
      queryKey: ["customers"],
      predicate: ({ queryKey }) => queryKey[1] !== followUpsKey[1],
    });
    return queryClient.invalidateQueries({ queryKey: followUpsKey });
  }

  async function settle(request: Promise<{ response: Response; error?: ConstructorParameters<typeof ApiError>[1] }>) {
    const { response, error } = await request;
    if (!response.ok) throw new ApiError(response, error);
    await reload();
  }

  return {
    searchContacts,
    openDeals,
    create: (values, action_id) => settle(api.POST("/api/follow-ups", { body: { ...values, action_id } })),
    update: (id, values, seen) =>
      settle(api.PUT("/api/follow-ups/{id}", { params: { path: { id } }, body: { ...values, seen } })),
    complete: (id, result) =>
      settle(api.POST("/api/follow-ups/{id}/complete", { params: { path: { id } }, body: result ?? {} })),
    remove: (id) => settle(api.DELETE("/api/follow-ups/{id}", { params: { path: { id } } })),
    reload,
  };
}
