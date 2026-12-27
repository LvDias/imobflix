import createClient from "openapi-fetch";
import type { components, paths } from "@/lib/api/schema";

export type LeadBody = components["schemas"]["SendSiteLeadBody"];

export type LeadAnswer = "received" | "invalid" | "busy" | "closed" | "failed" | "unknown";

// Not the client of the app: the visitor has no session to refresh, and no cookie of theirs goes.
export async function sendLead(address: string, body: LeadBody): Promise<{ answer: LeadAnswer; field?: string }> {
  const api = createClient<paths>({ baseUrl: window.location.origin, credentials: "omit" });
  try {
    const { response, error } = await api.POST("/api/public/sites/{address}/leads", {
      params: { path: { address } },
      body,
      signal: AbortSignal.timeout(30_000),
    });
    if (response.ok) return { answer: "received" };
    if (response.status === 422) return { answer: "invalid", field: error?.error.field ?? undefined };
    if (response.status === 429) return { answer: "busy" };
    return { answer: response.status === 404 ? "closed" : "failed" };
  } catch {
    // It may have arrived: the same submission_id goes again, and it does not count twice.
    return { answer: "unknown" };
  }
}
