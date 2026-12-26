"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { useIsFetching, useQueryClient } from "@tanstack/react-query";
import { useScope } from "@/components/shared/area-watch";
import { financeKey, type Book } from "../api/use-books";
import { ReportLostBook } from "./finance-block";
import { useFinanceAddress } from "./use-finance-address";

export function useOpenBook(books: Book[] | undefined) {
  const client = useQueryClient();
  const { livro } = useFinanceAddress();
  const [lostId, setLostId] = useState<string>();
  const listed = livro === null ? books?.[0] : books?.find(({ id }) => id === livro);
  useScope(listed?.id);
  const leave = () => {
    if (lostId) client.removeQueries({ queryKey: financeKey(lostId) });
    setLostId(undefined);
  };
  return { book: listed?.id === lostId ? undefined : listed, onLost: setLostId, leave };
}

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
  return <ReportLostBook value={report}>{children}</ReportLostBook>;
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
