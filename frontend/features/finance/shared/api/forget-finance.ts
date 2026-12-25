import type { QueryClient, QueryKey } from "@tanstack/react-query";
import { dropLeftBehind } from "@/components/shared/drop-left-behind";
import { refusalOf } from "@/components/shared/use-refused-record";
import { booksKey, financeKey, type Book } from "./use-books";

export const isOfFinance = ([feature]: QueryKey) => feature === "finance";
export const dropFinanceLeftBehind = (queryClient: QueryClient) => dropLeftBehind(queryClient, ["finance"]);

// A book that the person lost leaves the memory when one of its readings is not found, and when the list comes without it.
// A forbidden reading takes the list of the books too, and with it the page on the screen.
export function forgetLostBooks(queryClient: QueryClient) {
  const listed = () => queryClient.getQueryData<Book[]>(booksKey)?.map(({ id }) => id) ?? [];
  let known = listed();
  return queryClient.getQueryCache().subscribe((event) => {
    if (event.type !== "updated" || !isOfFinance(event.query.queryKey)) return;
    const { action, query } = event;
    const scope = String(query.queryKey[1]);
    if (action.type === "success" && scope === booksKey[1]) {
      const now = listed();
      for (const id of known) if (!now.includes(id)) dropLeftBehind(queryClient, financeKey(id));
      known = now;
    }
    if (action.type !== "error") return;
    const refusal = refusalOf(action.error);
    if (refusal === "gone" && known.includes(scope)) dropLeftBehind(queryClient, financeKey(scope));
    if (refusal !== "forbidden") return;
    const books = queryClient.getQueryCache().find({ queryKey: booksKey });
    if (books?.state.data === undefined) return;
    books.setState({
      data: undefined,
      dataUpdatedAt: 0,
      error: action.error,
      errorUpdatedAt: Date.now(),
      status: "error",
      fetchStatus: "idle",
    });
  });
}
