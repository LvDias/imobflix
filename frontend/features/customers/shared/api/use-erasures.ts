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
type OnProgress = Parameters<typeof sendWithProgress>[0];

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

// What waits for the reader: to contest, or to attach the document after a contest.
// shortcut: the API sends the newest first and Início shows the nearest terms, right up to 100 waiting; order by term in the API if one agency has more.
export function useErasuresToAnswer() {
  return useQuery({
    queryKey: [...erasuresKey, "to-answer"],
    enabled: useReadsInAgency(),
    queryFn: async ({ signal }) => {
      const { data, error, response } = await api.GET("/api/erasure-requests", {
        params: { query: { answerable: true, per_page: 100 } },
        signal,
      });
      if (!data) throw new ApiError(response, error);
      return data;
    },
  });
}

export function useAnonymizationPreview(id: string) {
  return useQuery({
    queryKey: ["customers", "anonymization-preview", id],
    queryFn: ({ signal }) => answer(api.GET("/api/contacts/{id}/anonymize", { params: { path: { id } }, signal })),
    gcTime: 0,
  });
}

function toForm(values: Record<string, string | File | undefined>) {
  const form = new FormData();
  for (const [name, value] of Object.entries(values)) if (value !== undefined) form.set(name, value);
  return form;
}

export function useErasureWrites() {
  const queryClient = useQueryClient();
  const readAgain = () => {
    // Its rows say whether a request is open.
    void queryClient.invalidateQueries({ queryKey: ["customers", "removed"] });
    return queryClient.invalidateQueries({ queryKey: erasuresKey });
  };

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
    // With `retained`, a closed deal or a rental that ended keeps the data and nothing was asked.
    async ask(
      contactId: string,
      { reason, password, target, file }: { reason: string; password: string; target?: ErasureTarget; file?: File },
      onProgress: OnProgress,
    ) {
      try {
        const { id, closed_on, allowed_on, of_rental } = await answer(
          api.POST("/api/contacts/{id}/erasure-requests", {
            params: { path: { id: contactId } },
            body: { reason, current_password: password },
            bodySerializer: () => toForm({ reason, current_password: password, ...target, file }),
            fetch: sendWithProgress(onProgress),
          }),
        );
        return closed_on && allowed_on ? { retained: { closed_on, allowed_on, of_rental } } : { id };
      } finally {
        await readAgain();
      }
    },
    // `is_attached`: whether the page that was read already showed the document.
    contest: (id: string, body: { reason: string; is_attached: boolean }) =>
      done(api.POST("/api/erasure-requests/{id}/contest", { params: { path: { id } }, body })),
    attach: (id: string, { file, password }: { file: File; password?: string }, onProgress: OnProgress) =>
      done(
        api.POST("/api/erasure-requests/{id}/attachment", {
          params: { path: { id } },
          body: { file: "" },
          bodySerializer: () => toForm({ file, current_password: password }),
          fetch: sendWithProgress(onProgress),
        }),
      ),
    // `closing_ids`: the ones the page showed. An answer is never for a deal that nobody read.
    answerClosing: (id: string, body: components["schemas"]["AnswerClosingBody"]) =>
      done(api.POST("/api/erasure-requests/{id}/closing-answer", { params: { path: { id } }, body })),
    cancel: (id: string) => done(api.POST("/api/erasure-requests/{id}/cancel", { params: { path: { id } } })),
  };
}

// Each opening goes to the audit, and the address works for two minutes.
export async function erasureDocumentAddress(id: string) {
  const { url } = await answer(api.POST("/api/erasure-requests/{id}/attachment/reveals", { params: { path: { id } } }));
  return url;
}
