"use client";

import type { QueryClient, QueryKey } from "@tanstack/react-query";
import { dropLeftBehind } from "@/components/shared/drop-left-behind";
import { useAccessWatch } from "@/components/shared/use-access-watch";
import { siteKey } from "../api/use-my-site";

const mySite = {
  isOfArea: ([area]: QueryKey) => area === siteKey[0],
  drop: (client: QueryClient) => dropLeftBehind(client, siteKey),
};

export function MySiteWatch() {
  useAccessWatch(mySite);
  return null;
}
