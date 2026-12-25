import { useQuery } from "@tanstack/react-query";
import { answer } from "@/lib/api/answer";
import { api } from "@/lib/api/client";
import type { paths } from "@/lib/api/schema";

type Reading = paths["/api/dashboard-numbers"]["post"];
export type Asked = Reading["requestBody"]["content"]["application/json"]["cards"][number];
export type Numbers = Reading["responses"]["200"]["content"]["application/json"]["data"][number];

// The key and the answer of the list of Financeiro, so that both read it once and lose it together.
export function useBooks(enabled: boolean) {
  return useQuery({ queryKey: ["finance", "books"], queryFn: () => answer(api.GET("/api/finance/books")), enabled });
}

// Read when the page opens and when the person asks. Nothing outlives the page: what was allowed then may not be now.
export function useNumbers(cards: Asked[]) {
  return useQuery({
    queryKey: ["dashboards", "numbers", cards],
    queryFn: ({ signal }) => answer(api.POST("/api/dashboard-numbers", { body: { cards }, signal })),
    enabled: cards.length > 0,
    gcTime: 0,
    refetchOnWindowFocus: false,
  });
}
