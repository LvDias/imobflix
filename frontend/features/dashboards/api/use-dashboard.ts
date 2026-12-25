import { useQuery, type QueryClient, type QueryKey } from "@tanstack/react-query";
import { dropLeftBehind } from "@/components/shared/drop-left-behind";
import { answer } from "@/lib/api/answer";
import { api } from "@/lib/api/client";
import type { paths } from "@/lib/api/schema";

type Reading = paths["/api/dashboard-numbers"]["post"];
export type Asked = Reading["requestBody"]["content"]["application/json"]["cards"][number];
export type Numbers = Reading["responses"]["200"]["content"]["application/json"]["data"][number];

const dashboardsKey = ["dashboards"] as const;
const numbersKey = [...dashboardsKey, "numbers"];
export const isOfDashboards = ([feature]: QueryKey) => feature === dashboardsKey[0];
export const dropDashboardsLeftBehind = (queryClient: QueryClient) => dropLeftBehind(queryClient, dashboardsKey);
// The numbers on the screen go at once, and not when the next answer comes: the role that read them may see less now.
export const readDashboardsAgain = (queryClient: QueryClient) => void queryClient.resetQueries({ queryKey: numbersKey });

// The key and the answer of the list of Financeiro, so that both read it once and lose it together.
export function useBooks(enabled: boolean) {
  return useQuery({ queryKey: ["finance", "books"], queryFn: () => answer(api.GET("/api/finance/books")), enabled });
}

// Read when the page opens and when the person asks. Nothing outlives the page: what was allowed then may not be now.
export function useNumbers(cards: Asked[]) {
  return useQuery({
    queryKey: [...numbersKey, cards],
    queryFn: ({ signal }) => answer(api.POST("/api/dashboard-numbers", { body: { cards }, signal })),
    enabled: cards.length > 0,
    gcTime: 0,
    refetchOnWindowFocus: false,
    // Without network it fails, and the older numbers leave: waiting, "Atualizar" would do nothing and say nothing.
    networkMode: "always",
  });
}
