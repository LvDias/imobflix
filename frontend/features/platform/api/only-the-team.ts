import { cache } from "react";
import type { Metadata } from "next";
import { cookies, headers } from "next/headers";
import { notFound } from "next/navigation";
import { brandName } from "@/lib/brand";

const accessCookie = "__Host-access";

// Asked by the server of the pages, before anything is drawn: whoever is not of the team receives nothing of the area.
export const isInTheTeam = cache(async () => {
  const api = process.env.API_INTERNAL_URL;
  const access = (await cookies()).get(accessCookie)?.value;
  if (!api || !access) return false;
  const forwarded = (await headers()).get("x-forwarded-for");
  try {
    const { status } = await fetch(`${api}/api/platform/entry`, {
      headers: { Cookie: `${accessCookie}=${access}`, ...(forwarded && { "X-Forwarded-For": forwarded }) },
      cache: "no-store",
      signal: AbortSignal.timeout(5_000),
    });
    // 403: of the team, with new terms to accept. To anybody else the API only answers 404.
    return status === 200 || status === 403;
  } catch {
    return false;
  }
});

/** In the layout and in each page: Next may draw a page without its layout. */
export async function onlyTheTeam() {
  if (!(await isInTheTeam())) notFound();
}

export const teamMetadata = (title: string) => async (): Promise<Metadata> => ({
  title: { absolute: (await isInTheTeam()) ? `${title} · Área da equipe` : `Página não encontrada · ${brandName}` },
});
