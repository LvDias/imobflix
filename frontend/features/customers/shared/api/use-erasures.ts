import { useQuery, useQueryClient } from "@tanstack/react-query";
import { listsReadBefore, thenReread } from "@/components/shared/read-again";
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
// Of who left, in Quem saiu.
export const erasuresToConfirmKey = ["customers", "departure-record", "members", "erasures-to-confirm"];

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

// What the sheet shows before asking. For the whole customer, what leaves of the properties comes from the reading that
// the API compares with the request.
export function useErasurePreview(id: string, isWhole: boolean) {
  return useQuery({
    queryKey: ["customers", "erasure-preview", id, isWhole],
    queryFn: async ({ signal }) => {
      const options = { params: { path: { id } }, signal };
      const [preview, items] = await Promise.all([
        answer(api.GET("/api/contacts/{id}/anonymize", options)),
        isWhole ? answer(api.GET("/api/contacts/{id}/erasure-items", options)) : undefined,
      ]);
      return { ...preview, ...items };
    },
    gcTime: 0,
  });
}

// What leaves of the properties today, for the whole customer.
export function useErasureItems(id: string, enabled = true) {
  return useQuery({
    enabled,
    queryKey: ["customers", "erasure-items", id],
    queryFn: ({ signal }) => answer(api.GET("/api/contacts/{id}/erasure-items", { params: { path: { id } }, signal })),
    gcTime: 0,
  });
}

type Shown = Pick<Schemas["AnonymizationPreviewDto"], "properties" | "erased_property_authorizations" | "erased_rental_files" | "leaving_units">;

// The API refuses to erase what is not in these lists. `shown` is what is on the screen.
export const erasedIds = (shown: Shown) => ({
  erased_property_ids: shown.properties.filter(({ has_other_owners }) => !has_other_owners).map(({ id }) => id),
  erased_authorization_ids: shown.erased_property_authorizations.flatMap(({ ids }) => ids),
  erased_rental_file_ids: shown.erased_rental_files.map(({ id }) => id),
  leaving_unit_ids: shown.leaving_units.map(({ id }) => id),
  leaving_reservation_ids: shown.leaving_units.flatMap(({ reservation_ids }) => reservation_ids),
});

// A list is its field repeated, once for each id.
function toForm(values: Record<string, string | File | string[] | undefined>) {
  const form = new FormData();
  for (const [name, value] of Object.entries(values)) {
    for (const one of Array.isArray(value) ? value : [value]) if (one !== undefined) form.append(name, one);
  }
  return form;
}

export function useErasureWrites() {
  const queryClient = useQueryClient();
  const readAgain = () => {
    // Its rows say whether a request is open.
    void queryClient.invalidateQueries({ queryKey: ["customers", "removed"] });
    // They count what waits in Quem saiu.
    void queryClient.invalidateQueries({ queryKey: ["customers", "owner-notices"] });
    return Promise.all([erasuresKey, erasuresToConfirmKey].map((queryKey) => queryClient.invalidateQueries({ queryKey })));
  };

  // Also after a refusal: it often means that the request changed meanwhile.
  const done = (request: Promise<{ error?: Refusal; response: Response }>) =>
    thenReread(
      request.then(({ error, response }) => {
        if (!response.ok) throw new ApiError(response, error);
      }),
      readAgain,
    );

  return {
    readAgain,
    // For a sheet that says what an answer does to the request as it is now.
    readBefore: () => listsReadBefore(queryClient, erasuresKey),
    // `shown` only for the whole customer. With `retained`, a closed deal or a rental that ended keeps the data and nothing was asked.
    async ask(
      contactId: string,
      { reason, password, target, shown, file }: { reason: string; password: string; target?: ErasureTarget; shown?: Shown; file?: File },
      onProgress: OnProgress,
    ) {
      const request = answer(
        api.POST("/api/contacts/{id}/erasure-requests", {
          params: { path: { id: contactId } },
          body: { reason, current_password: password },
          bodySerializer: () => toForm({ reason, current_password: password, ...target, ...(shown && erasedIds(shown)), file }),
          fetch: sendWithProgress(onProgress),
        }),
      );
      const { id, closed_on, allowed_on, of_rental } = await thenReread(request, readAgain);
      return closed_on && allowed_on ? { retained: { closed_on, allowed_on, of_rental } } : { id };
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
    // In place of what was confirmed when it was asked. `shown` is what is on the screen.
    confirmItems: (contactId: string, password: string, shown: Shown) =>
      done(
        api.POST("/api/contacts/{id}/erasure-items", {
          params: { path: { id: contactId } },
          body: { current_password: password, ...erasedIds(shown) },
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
