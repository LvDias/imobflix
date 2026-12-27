"use client";

import { usePathname, useSearchParams } from "next/navigation";
import { createContext, useContext } from "react";

type Place = { pathname: string; search: string; go: (href: string) => void };

// Of a preview that has no address of its own, because what it shows is still being made. Null: the one of the browser.
export const SitePlace = createContext<Place | null>(null);

export function useSitePathname() {
  const place = useContext(SitePlace);
  const pathname = usePathname();
  return place?.pathname ?? pathname;
}

export function useSiteSearch() {
  const place = useContext(SitePlace);
  const search = useSearchParams();
  return place ? new URLSearchParams(place.search) : new URLSearchParams(search);
}
