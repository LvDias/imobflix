import { cache } from "react";
import type { Metadata } from "next";
import { cookies, headers } from "next/headers";
import { notFound } from "next/navigation";
import { brandName } from "@/lib/brand";
import { accessCookie, isOfTheTeam } from "@/lib/team-area";

// The proxy asks the same before. This is for a request that gets past it: nothing of the area is drawn for an outsider.
export const isInTheTeam = cache(async () =>
  isOfTheTeam((await cookies()).get(accessCookie)?.value, (await headers()).get("x-forwarded-for")),
);

/** In the layout and in each page: Next may draw a page without its layout. */
export async function onlyTheTeam() {
  if (!(await isInTheTeam())) notFound();
}

export const teamMetadata = (title: string) => async (): Promise<Metadata> => ({
  title: { absolute: (await isInTheTeam()) ? `${title} · Área da equipe` : `Página não encontrada · ${brandName}` },
});
