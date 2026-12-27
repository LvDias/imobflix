"use client";

import { useQueryClient, type QueryClient, type QueryKey } from "@tanstack/react-query";
import { useEffect } from "react";
import { dropLeftBehind } from "@/components/shared/drop-left-behind";
import { useAccessWatch } from "@/components/shared/use-access-watch";
import { refusalOf } from "@/components/shared/use-refused-record";
import { catalogueKey, participationKey } from "@/lib/catalogue-keys";
import { currentUserKey, useCurrentUser } from "@/lib/session";

const area = {
  isOfArea: ([name]: QueryKey) => name === catalogueKey[0],
  drop: (client: QueryClient) => dropLeftBehind(client, catalogueKey),
};

// In every page: in the ones of the catalogue alone, leaving them would drop the list, and each page of it counts in the day.
export function CatalogueWatch() {
  return useCurrentUser().data?.catalogue_enabled === true && <Watch />;
}

function Watch() {
  const queryClient = useQueryClient();
  useAccessWatch(area);

  // The 404 never says why. What was read before it goes at once, and the account asks what became of itself: first
  // whether it still takes part, and then whether it still has the catalogue.
  useEffect(
    () =>
      queryClient.getQueryCache().subscribe((event) => {
        if (event.type !== "updated" || event.action.type !== "error" || !area.isOfArea(event.query.queryKey)) return;
        if (refusalOf(event.action.error) !== "gone") return;
        const { query } = event;
        // The draft is of a property of the account itself, and the form over it has what the person typed.
        const isDraft = query.queryKey.includes("draft");
        if (query.state.data !== undefined && !isDraft) query.setState({ data: undefined, dataUpdatedAt: 0 });
        const isOwn = query.queryKey[1] === participationKey[1];
        void queryClient.invalidateQueries({ queryKey: isOwn ? currentUserKey : participationKey });
      }),
    [queryClient],
  );
  return null;
}
