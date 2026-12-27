"use client";

import { useQueryClient, type QueryClient, type QueryKey } from "@tanstack/react-query";
import { useEffect } from "react";
import { dropLeftBehind } from "@/components/shared/drop-left-behind";
import { useAccessWatch } from "@/components/shared/use-access-watch";
import { refusalOf } from "@/components/shared/use-refused-record";
import { currentUserKey } from "@/lib/session";
import { catalogueKey, participationKey } from "../api/use-catalogue";

const area = {
  isOfArea: ([name]: QueryKey) => name === catalogueKey[0],
  drop: (client: QueryClient) => dropLeftBehind(client, catalogueKey),
};

export function CatalogueWatch() {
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
        if (query.state.data !== undefined) query.setState({ data: undefined, dataUpdatedAt: 0 });
        const isOwn = query.queryKey[1] === participationKey[1];
        void queryClient.invalidateQueries({ queryKey: isOwn ? currentUserKey : participationKey });
      }),
    [queryClient],
  );
  return null;
}
