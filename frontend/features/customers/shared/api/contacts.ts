import { api, ApiError } from "@/lib/api/client";
import type { ContactQuery } from "../components/private-search";

const maxResults = 5;

export async function searchContacts(query: ContactQuery, signal: AbortSignal) {
  const { data, error, response } =
    "text" in query
      ? await api.GET("/api/contacts", { params: { query: { text: query.text, per_page: maxResults } }, signal })
      : await api.POST("/api/contacts/searches", {
          body:
            "document" in query
              ? { document: query.document, per_page: maxResults }
              : { document_or_whatsapp: query.documentOrWhatsapp, per_page: maxResults },
          signal,
        });
  if (!data) throw new ApiError(response, error);
  return data.data;
}

export async function findMatches({ name, whatsapp, email }: { name: string; whatsapp: string; email?: string }) {
  const { data, error, response } = await api.POST("/api/contacts/matches", {
    body: { name, whatsapp, email: email || null },
  });
  if (!data) throw new ApiError(response, error);
  return data.data;
}
