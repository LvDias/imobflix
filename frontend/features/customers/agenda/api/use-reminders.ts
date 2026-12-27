import { useQuery } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import { followUpsKey } from "@/features/customers/shared/api/follow-ups-key";
import { wholePage } from "@/features/customers/shared/api/pages";

const readEvery = 5 * 60_000;

// Of today and of the reader. The API gives the ones with an hour first, so one page is enough.
export function useFollowUpsToRemind() {
  return useQuery({
    queryKey: [...followUpsKey, "reminders"],
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/follow-ups", {
        params: { query: { when: "today", assignee: "me", per_page: wholePage } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data.data.filter(({ due_time }) => due_time);
    },
    refetchInterval: readEvery,
    refetchIntervalInBackground: true,
    // Without network it fails at once, and what was read before is what there is to tell.
    networkMode: "always",
  });
}
