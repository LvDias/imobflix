import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { sendWithProgress } from "@/lib/api/send";
import { answer } from "./answer";
import { useReadsInAgency, type DataBlock } from "./use-ownership";

type Schemas = components["schemas"];

export type ErasureRequest = Schemas["ErasureDto"];
export type ErasureStatus = Schemas["ErasureStatusDto"];
// Without a target, the whole customer.
export type ErasureTarget = { block: DataBlock } | { document_id: string };
type Refusal = ConstructorParameters<typeof ApiError>[1];
type Sending = { onProgress: Parameters<typeof sendWithProgress>[0]; signal: AbortSignal };

export const erasuresPerPage = 20;
const erasuresKey = ["customers", "erasure-requests"];

export function useErasures(filters: { status?: ErasureStatus; contact_id?: string }, page = 1) {
  return useQuery({
    queryKey: [...erasuresKey, filters, page],
    enabled: useReadsInAgency(),
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/erasure-requests", {
        params: { query: { ...filters, page, per_page: erasuresPerPage } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
  });
}

export function useErasureWrites() {
  const queryClient = useQueryClient();
  const readAgain = () => queryClient.invalidateQueries({ queryKey: erasuresKey });

  // Also after a refusal: it often means that the request changed meanwhile.
  async function done(request: Promise<{ error?: Refusal; response: Response }>) {
    try {
      const { error, response } = await request;
      if (!response.ok) throw new ApiError(response, error);
    } finally {
      await readAgain();
    }
  }

  return {
    readAgain,
    // With `retained`, a closed deal keeps the data and nothing was asked.
    async ask(
      contactId: string,
      { reason, password, target, file }: { reason: string; password: string; target?: ErasureTarget; file?: File },
      { onProgress, signal }: Sending,
    ) {
      const form = new FormData();
      for (const [name, value] of Object.entries({ reason, current_password: password, ...target })) {
        form.set(name, value);
      }
      if (file) form.set("file", file);
      try {
        const { closed_on, allowed_on } = await answer(
          api.POST("/api/contacts/{id}/erasure-requests", {
            params: { path: { id: contactId } },
            body: { reason, current_password: password },
            bodySerializer: () => form,
            fetch: sendWithProgress(onProgress),
            signal,
          }),
        );
        return closed_on && allowed_on ? { retained: { closed_on, allowed_on } } : {};
      } finally {
        await readAgain();
      }
    },
    contest: (id: string, reason: string) =>
      done(api.POST("/api/erasure-requests/{id}/contest", { params: { path: { id } }, body: { reason } })),
    attach: (id: string, file: File, { onProgress, signal }: Sending) =>
      done(
        api.POST("/api/erasure-requests/{id}/attachment", {
          params: { path: { id } },
          body: "",
          bodySerializer: () => file,
          headers: { "Content-Type": "application/octet-stream" },
          fetch: sendWithProgress(onProgress),
          signal,
        }),
      ),
    cancel: (id: string) => done(api.POST("/api/erasure-requests/{id}/cancel", { params: { path: { id } } })),
  };
}

// Each opening goes to the audit, and the address works for two minutes.
export async function erasureDocumentAddress(id: string) {
  const { url } = await answer(api.POST("/api/erasure-requests/{id}/attachment/reveals", { params: { path: { id } } }));
  return url;
}
