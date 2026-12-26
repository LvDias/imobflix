import type { QueryClient } from "@tanstack/react-query";
import { dealGone, forgetDelivered } from "@/features/customers/shared/api/erasure";
import { ApiError } from "@/lib/api/client";
import { dealKey, type Deal } from "./use-deal";

const noLongerHeld = {
  warning: "Este negócio não está mais retido. Os dados que saíram não aparecem mais aqui.",
};

const watched = new WeakMap<QueryClient, Map<string, () => void>>();

// After a release that nobody can say whether it was done: the first reading that shows the deal gone, or no longer held,
// takes away what the pages and the other tabs keep of who left. That reading may be much later, or of another page.
export function watchRelease(queryClient: QueryClient, { id }: Deal, hold: NonNullable<Deal["hold"]>) {
  const watching = watched.get(queryClient) ?? new Map<string, () => void>();
  watched.set(queryClient, watching);
  watching.get(id)?.();
  let isOver = false;
  const key = JSON.stringify(dealKey(id));
  const stop = queryClient.getQueryCache().subscribe((event) => {
    if (isOver || event.type !== "updated" || JSON.stringify(event.query.queryKey) !== key) return;
    const { action } = event;
    const isGone = action.type === "error" && action.error instanceof ApiError && action.error.status === 404;
    if (!isGone && !(action.type === "success" && !(action.data as Deal).hold)) return;
    isOver = true;
    stop();
    watching.delete(id);
    const page = `/negocios/${id}`;
    const path = isGone ? "/negocios" : page;
    forgetDelivered(id, hold, isGone ? dealGone : noLongerHeld, window.location.pathname === page ? path : undefined);
  });
  watching.set(id, stop);
  return { isOver: () => isOver };
}
