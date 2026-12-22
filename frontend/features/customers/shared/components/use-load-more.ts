import { useEffect, useRef } from "react";

export function useLoadMore(fetchNextPage: () => Promise<{ isError: boolean }>, rows: () => HTMLElement[]) {
  const shown = useRef<Set<HTMLElement>>(null);

  useEffect(() => {
    if (!shown.current) return;
    const added = rows().find((row) => !shown.current?.has(row));
    if (!added) return;
    shown.current = null;
    added.focus();
  });

  return async () => {
    shown.current = new Set(rows());
    const { isError } = await fetchNextPage();
    if (isError) shown.current = null;
  };
}
