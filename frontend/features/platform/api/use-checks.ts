import { keepPreviousData, useQuery } from "@tanstack/react-query";
import { api } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { useArea } from "../components/area-context";

export type CheckRow = components["schemas"]["CreciCheckRowDto"];
export type CreciCase = components["schemas"]["CreciCaseDto"];
export type CaseEvent = components["schemas"]["CreciCaseEventDto"];

export const checksKey = ["creci-checks"];
export const checksListKey = [...checksKey, "list"];

export function useChecks(list: "waiting" | "due", page: number) {
  const { ask } = useArea();
  return useQuery({
    queryKey: [...checksListKey, list, page],
    // Only for the counts: the rows of another list never show.
    placeholderData: keepPreviousData,
    queryFn: ({ signal }) => ask(() => api.GET("/api/platform/creci-checks", { params: { query: { list, page } }, signal })),
  });
}

// A search and an opened case count in a limit of the hour: neither is repeated only because the person came back to the tab.
const counted = { gcTime: 0, refetchOnWindowFocus: false, refetchOnReconnect: false } as const;

export type Search = { state: string; number: string };

export function useCheckSearch(asked: Search | undefined) {
  const { ask } = useArea();
  return useQuery({
    ...counted,
    queryKey: [...checksKey, "search", asked],
    enabled: asked !== undefined,
    queryFn: async ({ signal }) => {
      const query = asked ?? { state: "", number: "" };
      return (await ask(() => api.GET("/api/platform/creci-checks/search", { params: { query }, signal }))).data;
    },
  });
}

export function useCreciCase(userId: string) {
  const { ask } = useArea();
  return useQuery({
    ...counted,
    queryKey: [...checksKey, "case", userId],
    queryFn: async ({ signal }) =>
      (await ask(() => api.GET("/api/platform/creci-checks/{user_id}", { params: { path: { user_id: userId } }, signal }))).data,
  });
}
