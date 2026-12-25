import { useEffect, useRef } from "react";

export function useLoadMore(
  { isFetchingNextPage, fetchNextPage }: {
    isFetchingNextPage: boolean;
    fetchNextPage: () => Promise<{ isError: boolean }>;
  },
  rows: () => HTMLElement[],
  moveOn: (row: HTMLElement) => void,
) {
  const shown = useRef<Set<HTMLElement>>(null);
  const wasFetching = useRef(false);

  useEffect(() => {
    const finished = wasFetching.current && !isFetchingNextPage;
    wasFetching.current = isFetchingNextPage;
    if (!shown.current) return;
    const added = rows().find((row) => !shown.current?.has(row));
    if (added || finished) shown.current = null;
    if (added) moveOn(added);
  });

  return async () => {
    shown.current = new Set(rows());
    const { isError } = await fetchNextPage();
    if (isError) shown.current = null;
  };
}
