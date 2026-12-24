import { useInfiniteQuery, useQueryClient } from "@tanstack/react-query";
import { answer } from "@/features/customers/shared/api/answer";
import { keptForReturn } from "@/features/customers/shared/api/kept-for-return";
import { joinPages, pages } from "@/features/customers/shared/api/pages";
import type { SaveActivity } from "@/features/customers/shared/components/activity-sheet";
import { api, ApiError } from "@/lib/api/client";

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

export function useTimelineWrites(dealId: string) {
  const queryClient = useQueryClient();

  async function saved(request: Promise<unknown>) {
    await request;
    void queryClient.invalidateQueries({
      queryKey: ["customers"],
      predicate: ({ queryKey: [, area] }) => area !== "timeline",
    });
    await queryClient.invalidateQueries({ queryKey: ["customers", "timeline"] });
  }

  return {
    register: (body: Activity) => saved(answer(api.POST("/api/activities", { body: { ...body, deal_id: dealId } }))),
    update: (id: string, body: Activity & { version: number }) =>
      saved(answer(api.PUT("/api/activities/{id}", { params: { path: { id } }, body }))),
    remove: (id: string) => saved(answer(api.DELETE("/api/activities/{id}", { params: { path: { id } } }))),
  };
}
