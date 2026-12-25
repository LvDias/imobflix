"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { useIsFetching, useQueryClient } from "@tanstack/react-query";
import { dropLeftBehind } from "@/components/shared/drop-left-behind";
import { SheetPage } from "@/components/shared/form-sheet";
import { booksKey, financeKey, type Book } from "../api/use-books";
import { ReportLostBook } from "./finance-block";
import { useFinanceAddress } from "./use-finance-address";
import { useLostText } from "./use-lost-text";

export function useOpenBook(books: Book[] | undefined) {
  const client = useQueryClient();
  const { livro } = useFinanceAddress();
  const [lostId, setLostId] = useState<string>();
  const listed = livro === null ? books?.[0] : books?.find(({ id }) => id === livro);
  const leave = () => {
    if (lostId) client.removeQueries({ queryKey: financeKey(lostId) });
    setLostId(undefined);
  };
  const book = listed?.id === lostId ? undefined : listed;
  const bookId = book?.id;
  useLostText(bookId, Boolean(bookId));
  useForgottenBooks(bookId);
  return { book, onLost: setLostId, leave };
}

// What the page on the screen read of its book, or of every one when it is forbidden, goes once the page stops showing it.
export function useForgottenBooks(shown: string | undefined) {
  const client = useQueryClient();
  const last = useRef(shown);
  useEffect(() => {
    if (!shown && last.current) {
      const isRefused = client.getQueryState(booksKey)?.status === "error";
      if (isRefused) dropLeftBehind(client, ["finance"]);
      else for (const id of last.current.split(" ")) dropLeftBehind(client, financeKey(id));
    }
    last.current = shown;
  }, [client, shown]);
}

// `bookId` is of both books in a page of two.
export function BookContent({
  bookId,
  onLost,
  children,
}: {
  bookId: string;
  onLost: (bookId: string) => void;
  children: React.ReactNode;
}) {
  const report = useCallback(() => onLost(bookId), [onLost, bookId]);
  return (
    <ReportLostBook value={report}>
      <SheetPage value={bookId}>{children}</SheetPage>
    </ReportLostBook>
  );
}

export function Showing({ text, bookId }: { text: string; bookId: string }) {
  const ref = useRef<HTMLParagraphElement>(null);
  const shown = useRef(text);
  const client = useQueryClient();
  const queryKey = financeKey(bookId);
  const fetching = useIsFetching({ queryKey });

  useEffect(() => {
    if (!ref.current || shown.current === text) return;
    const queries = client.getQueryCache().findAll({ queryKey: financeKey(bookId), type: "active" });
    if (queries.some(({ state }) => state.fetchStatus === "fetching")) return;
    if (queries.length > 0 && queries.every(({ state }) => state.status === "error")) return;
    shown.current = text;
    ref.current.textContent = text;
  }, [text, bookId, fetching, client]);

  return <p ref={ref} role="status" className="sr-only" />;
}
