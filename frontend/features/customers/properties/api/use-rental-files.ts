import { useQuery, useQueryClient } from "@tanstack/react-query";
import { removedOrGone } from "@/components/shared/lost-write";
import { rereadAfter, thenReread, whileOnline } from "@/components/shared/read-again";
import { answer } from "@/features/customers/shared/api/answer";
import { previewFile } from "@/features/customers/shared/api/use-files";
import type { UploadDocument } from "@/features/customers/shared/components/document-upload";
import { api, ApiError } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { sendWithProgress } from "@/lib/api/send";
import { rentalsKey } from "./use-rentals";

export type RentalFileKind = components["schemas"]["PropertyRentalFileKindDto"];

export function useRentalFiles(id: string, rental_id: string, enabled = true) {
  const queryClient = useQueryClient();
  const queryKey = ["customers", "property-rental-files", id, rental_id];
  const path = { id, rental_id };
  const read = async (signal: AbortSignal) => {
    const { data, error, response } = await api.GET("/api/properties/{id}/rentals/{rental_id}/files", {
      params: { path },
      signal,
    });
    if (!data) throw new ApiError(response, error);
    return data;
  };
  const query = useQuery({ queryKey, enabled, queryFn: ({ signal }) => read(signal) });
  const reload = () => queryClient.invalidateQueries({ queryKey });

  const upload: UploadDocument<RentalFileKind> = async ({ file, kind }, { onProgress, signal }) => {
    try {
      await answer(
        api.POST("/api/properties/{id}/rentals/{rental_id}/files", {
          params: { path, query: { kind }, header: { "X-File-Name": encodeURIComponent(file.name) } },
          body: "",
          bodySerializer: () => file,
          headers: { "Content-Type": "application/octet-stream" },
          fetch: sendWithProgress(onProgress),
          signal,
        }),
      );
    } catch (error) {
      // The property was removed, or somebody was anonymized, after the page was read.
      if (error instanceof ApiError && error.status === 409) {
        for (const queryKey of [["properties"], rentalsKey]) void queryClient.invalidateQueries({ queryKey });
      }
      // The rental itself: without it on the page, whoever sends says it in a notice.
      if (error instanceof ApiError && error.status === 404) {
        await whileOnline(
          Promise.all([["properties"], rentalsKey].map((queryKey) => queryClient.invalidateQueries({ queryKey }))),
        );
        // What was read is drawn a moment later, as in the library.
        await new Promise((drawn) => setTimeout(drawn));
      }
      await rereadAfter(reload, error);
      throw error;
    }
    await rereadAfter(reload);
  };

  return {
    query,
    upload,
    // Also when the file is gone: the whole rental may be.
    gone: () => Promise.all([reload(), queryClient.invalidateQueries({ queryKey: rentalsKey })]),
    remove(file_id: string) {
      const request = api
        .DELETE("/api/properties/{id}/rentals/{rental_id}/files/{file_id}", { params: { path: { ...path, file_id } } })
        .then(({ error, response }) => {
          if (!response.ok) throw new ApiError(response, error);
        });
      return thenReread(removedOrGone(request, file_id, async (signal) => (await read(signal)).data), reload);
    },
    async addressOf(file_id: string) {
      const { url } = await answer(
        api.POST("/api/properties/{id}/rentals/{rental_id}/files/{file_id}/reveals", {
          params: { path: { ...path, file_id } },
        }),
      );
      return url;
    },
    previewOf: (file_id: string, signal: AbortSignal) =>
      previewFile(
        api.POST("/api/properties/{id}/rentals/{rental_id}/files/{file_id}/previews", {
          params: { path: { ...path, file_id } },
          parseAs: "blob",
          signal,
        }),
      ),
  };
}
