import { useQueryClient, type QueryClient, type QueryKey } from "@tanstack/react-query";
import { useEffect, useRef } from "react";
import { useCurrentUser } from "@/lib/session";
import { dropNoticesWithData } from "./lasting-notice";
import { refusalOf } from "./use-refused-record";

// `drop` takes away what the pages left behind read of the area, and `readAgain`, only after a change of access, asks again
// for what is on the screen. All of a module, not of a component.
type Area = {
  isOfArea: (queryKey: QueryKey) => boolean;
  drop: (queryClient: QueryClient) => void;
  readAgain?: (queryClient: QueryClient) => void;
};

// The readings of an area outlive the 5 minutes of the cache, but not the access of the person who read them.
export function useAccessWatch({ isOfArea, drop, readAgain }: Area) {
  const queryClient = useQueryClient();
  const workspace = useCurrentUser().data?.workspace;
  const known = useRef(workspace);

  // Any reading of the area that the API forbids: the pages left behind are not listening, and lose all of them.
  useEffect(
    () =>
      queryClient.getQueryCache().subscribe((event) => {
        if (event.type !== "updated" || event.action.type !== "error" || !isOfArea(event.query.queryKey)) return;
        if (refusalOf(event.action.error) === "forbidden") drop(queryClient);
      }),
    [drop, isOfArea, queryClient],
  );
  // It leaves with every page when the account is gone, and could not compare the access if the account came back. After
  // the pages stop listening, which happens only when all of them left.
  useEffect(() => () => void setTimeout(() => drop(queryClient)), [drop, queryClient]);
  useEffect(() => {
    const before = known.current;
    if (!workspace) return;
    known.current = workspace;
    // Another account opens another document.
    if (before?.id !== workspace.id) return;
    const hasLost = before.permissions.some((permission) => !workspace.permissions.includes(permission));
    if (!hasLost && before.role === workspace.role) return;
    dropNoticesWithData();
    drop(queryClient);
    readAgain?.(queryClient);
  }, [drop, queryClient, readAgain, workspace]);
}
