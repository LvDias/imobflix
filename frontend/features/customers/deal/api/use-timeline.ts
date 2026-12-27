import { useInfiniteQuery, useQuery, useQueryClient } from "@tanstack/react-query";
import { isUnconfirmed } from "@/components/shared/form-sheet";
import { answer } from "@/features/customers/shared/api/answer";
import { keptForReturn } from "@/components/shared/kept-for-return";
import { removedOrGone } from "@/components/shared/lost-write";
import { joinPages, pages, readWhole, wholePage } from "@/features/customers/shared/api/pages";
import type { SaveActivity } from "@/features/customers/shared/components/activity-sheet";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

type Schemas = components["schemas"];
type Activity = Parameters<SaveActivity>[0];

export function useTimeline(dealId: string, type: "record" | "history" | undefined) {
  return useInfiniteQuery({
    ...keptForReturn,
    queryKey: ["customers", "timeline", "deal", dealId, type],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/deals/{id}/timeline", {
        params: { path: { id: dealId }, query: { page: pageParam, type } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    select: joinPages,
  });
}

const latestShown = 3;

// The last contacts registered by hand. Under the key of the timeline: whatever reads it again reads these too.
export function useLatestContacts(dealId: string) {
  return useInfiniteQuery({
    ...keptForReturn,
    queryKey: ["customers", "timeline", "deal", dealId, "latest"],
    queryFn: async ({ pageParam, signal }) => {
      const { data, error, response } = await api.GET("/api/deals/{id}/timeline", {
        params: { path: { id: dealId }, query: { page: pageParam, per_page: latestShown, type: "record" } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
    ...pages,
    // Never more than these: the rest is in the whole history.
    getNextPageParam: () => undefined,
    select: joinPages,
  });
}

// The ones with a state. Under the key of the timeline, for the same reason.
export function useProposals(dealId: string) {
  return useQuery({
    ...keptForReturn,
    queryKey: ["customers", "timeline", "deal", dealId, "proposals"],
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/deals/{id}/timeline", {
        params: { path: { id: dealId }, query: { per_page: wholePage, type: "proposal" } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      const rows = data.data.flatMap((entry) =>
        entry.type === "record" && entry.proposal ? [{ ...entry, proposal: entry.proposal }] : [],
      );
      return { rows, hasMore: data.meta.total > data.data.length };
    },
  });
}

export function useTimelineWrites(dealId: string) {
  const queryClient = useQueryClient();

  async function saved(request: Promise<unknown>) {
    const timelines = { queryKey: ["customers", "timeline"] };
    try {
      await request;
    } catch (error) {
      // It may have been saved: the timeline shows whether it was.
      if (error instanceof Error && isUnconfirmed(error)) void queryClient.invalidateQueries(timelines);
      throw error;
    }
    void queryClient.invalidateQueries({
      queryKey: ["customers"],
      predicate: ({ queryKey: [, area] }) => area !== "timeline",
    });
    await queryClient.invalidateQueries(timelines);
  }

  return {
    register: (body: Activity & { proposal?: Schemas["NewProposalBody"] }, action_id: string) =>
      saved(answer(api.POST("/api/activities", { body: { ...body, deal_id: dealId, action_id } }))),
    update: (id: string, body: Activity & { version: number; proposal?: Schemas["ProposalChangeBody"] }) =>
      saved(answer(api.PUT("/api/activities/{id}", { params: { path: { id } }, body }))),
    answerProposal: (id: string, body: Schemas["AnswerProposalBody"]) =>
      saved(answer(api.POST("/api/activities/{id}/answer", { params: { path: { id } }, body }))),
    remove: (id: string) =>
      saved(
        removedOrGone(answer(api.DELETE("/api/activities/{id}", { params: { path: { id } } })), id, (signal) =>
          readWhole(async (page) => {
            const { data, error, response } = await api.GET("/api/deals/{id}/timeline", {
              params: { path: { id: dealId }, query: { page, per_page: wholePage, type: "record" } },
              signal,
            });
            if (!data) throw new ApiError(response, error);
            return data;
          }),
        ),
      ),
  };
}
