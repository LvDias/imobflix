import { useQuery, type QueryClient, type QueryKey } from "@tanstack/react-query";
import { dropLeftBehind } from "@/components/shared/drop-left-behind";
import { keptForReturn } from "@/components/shared/kept-for-return";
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

export type CreditCard = { id: string; name: string; due_on: string };

// The key and the answer of the screen Cartões. Only what tells one credit card from another is used: the numbers of the
// panel come from its own reading.
export function useCreditCards(bookId: string | undefined) {
  return useQuery({
    queryKey: ["finance", bookId, "card-usage"],
    queryFn: () => answer(api.GET("/api/finance/books/{book_id}/cards", { params: { path: { book_id: bookId ?? "" } } })),
    select: (cards): CreditCard[] => cards.map(({ id, name, invoice }) => ({ id, name, due_on: invoice.due_on })),
    enabled: Boolean(bookId),
    gcTime: 0,
    refetchOnWindowFocus: false,
    // The ready panel waits for it, and opens without the credit card when it fails.
    networkMode: "always",
    retry: false,
  });
}

// Both with the key and the answer of the screens that own them.
export function useCategories(bookId: string | undefined) {
  return useQuery({
    ...keptForReturn,
    queryKey: ["finance", bookId, "catalog"],
    queryFn: () => answer(api.GET("/api/finance/books/{book_id}/catalog", { params: { path: { book_id: bookId ?? "" } } })),
    select: ({ categories }) => categories,
    enabled: Boolean(bookId),
  });
}

export function useStages(enabled: boolean) {
  return useQuery({ ...keptForReturn, queryKey: ["customers", "stages"], queryFn: () => answer(api.GET("/api/stages")), enabled });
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
