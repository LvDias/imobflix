import type { components } from "@/lib/api/schema";
import type { SiteAddress } from "./base";

type Resolution = components["schemas"]["SiteResolutionResponse"];

export type SiteAnswer =
  | { status: 200 | 404 }
  | { status: 301; path: string }
  | { status: 429 | 503; retryAfter: string };

const unavailable: SiteAnswer = { status: 503, retryAfter: "60" };

export async function resolveSite({ address, path }: SiteAddress, visitor: Headers): Promise<SiteAnswer> {
  const api = process.env.API_INTERNAL_URL;
  if (!api) return { status: 404 };
  const forwarded = visitor.get("x-forwarded-for");
  try {
    const answer = await fetch(`${api}/api/public/sites/${address}/resolution?${new URLSearchParams({ path })}`, {
      headers: forwarded ? { "X-Forwarded-For": forwarded } : undefined,
      cache: "no-store",
      signal: AbortSignal.timeout(5_000),
    });
    if (answer.status === 404) return { status: 404 };
    if (answer.status === 429) return { status: 429, retryAfter: answer.headers.get("Retry-After") ?? "60" };
    if (!answer.ok) return unavailable;
    const { data }: Resolution = await answer.json();
    if (data.outcome === "found") return { status: 200 };
    if (data.outcome === "not_found") return { status: 404 };
    return data.path ? { status: 301, path: data.path } : unavailable;
  } catch {
    return unavailable;
  }
}
