import type { QueryClient, QueryKey } from "@tanstack/react-query";
import { dropLeftBehind } from "@/components/shared/drop-left-behind";
import { forgetRefusedData } from "@/components/shared/forget-refused-data";
import { refusalOf } from "@/components/shared/use-refused-record";
import { booksKey, type Book } from "./use-books";

export const isOfFinance = ([feature]: QueryKey) => feature === "finance";
export const dropFinanceLeftBehind = (queryClient: QueryClient) => dropLeftBehind(queryClient, ["finance"]);
export const readFinanceAgain = (queryClient: QueryClient) =>
  void queryClient.invalidateQueries({ queryKey: ["finance"] });

// The reconciliation is of two books, and has the second one further in its key. A transfer
// has its books only in what was read, and leaves too while nothing was.
export const dropBookLeftBehind = (queryClient: QueryClient, bookId: string) =>
  dropLeftBehind(
    queryClient,
    ["finance"],
    ({ queryKey, state }) =>
      queryKey.includes(bookId) || (queryKey[1] === "transfers" && (JSON.stringify(state.data)?.includes(bookId) ?? true)),
  );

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
      for (const id of known) if (!now.includes(id)) dropBookLeftBehind(queryClient, id);
      known = now;
    }
    if (action.type !== "error") return;
    const refusal = refusalOf(action.error);
    if (refusal === "gone" && known.includes(scope)) dropBookLeftBehind(queryClient, scope);
    if (refusal !== "forbidden") return;
    const books = queryClient.getQueryCache().find({ queryKey: booksKey });
    if (books) forgetRefusedData(books, action.error);
  });
}
