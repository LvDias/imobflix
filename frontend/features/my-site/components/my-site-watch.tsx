"use client";

import type { QueryClient, QueryKey } from "@tanstack/react-query";
import { dropLeftBehind } from "@/components/shared/drop-left-behind";
import { deskKey } from "@/components/shared/listing-copy/use-desk";
import { useAccessWatch } from "@/components/shared/use-access-watch";
import { siteKey } from "../api/use-my-site";

const mySite = {
  // The sheet of the texts reads the catalogue too, whose own watch is only in its pages.
  isOfArea: ([area]: QueryKey) => area === siteKey[0] || area === deskKey[0],
  drop: (client: QueryClient) => {
    dropLeftBehind(client, siteKey);
    dropLeftBehind(client, deskKey);
  },
};

export function MySiteWatch() {
  useAccessWatch(mySite);
  return null;
}
