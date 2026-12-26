import { useQueryClient } from "@tanstack/react-query";
import { removedOrGone } from "@/components/shared/lost-write";
import { api, ApiError } from "@/lib/api/client";
import type { FollowUp, FollowUpSource } from "../components/follow-ups";
import { searchContacts } from "./contacts";
import { followUpsKey } from "./follow-ups-key";
import { readWhole, wholePage } from "./pages";
import { requirePlace } from "./require-place";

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

// All that are open in the same place, whoever is in charge. Of a customer that is only seen in the deal, those of the deal.
const openBeside = async ({ contact, deal }: FollowUp, signal: AbortSignal) => {
  const place = contact.access === "deal" && deal ? { deal_id: deal.id } : { contact_id: contact.id };
  const open = await readWhole(async (page) => {
    const { data, error, response } = await api.GET("/api/follow-ups", {
      params: { query: { ...place, page, per_page: wholePage } },
      signal,
    });
    if (!data) throw new ApiError(response, error);
    return data;
  });
  await requirePlace({ ...place, deal_id: deal?.id }, signal);
  return open;
};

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
    remove: async (followUp) => {
      const { id } = followUp;
      const request = api.DELETE("/api/follow-ups/{id}", { params: { path: { id } } }).then(({ response, error }) => {
        if (!response.ok) throw new ApiError(response, error);
      });
      await removedOrGone(request, id, (signal) => openBeside(followUp, signal));
      await reload();
    },
    reload,
  };
}
